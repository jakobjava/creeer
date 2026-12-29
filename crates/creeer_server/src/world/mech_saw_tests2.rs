//! The powered saw on a crowned stem, and tooth pitch as spec data (GS-13;
//! split from `mech_saw_tests` for the 400-line rule).

use super::building_cut_tests::total_volume;
use super::mech_saw_tests::{
    dust_mass, mount_blade, mount_blade_head, rod_world, set_velocity, solids_mass,
};
use super::trees_tests::{axehand, stand, strike_until, tree_is_down, wait};
use super::{DT, ServerWorld};
use creeer_math::glam::DVec3;
use creeer_net::message::{MechCommand, MechSpec};
use creeer_sim::mech_world::SawHit;

#[test]
fn the_powered_saw_cuts_a_crowned_stem_by_contact_energy() {
    // GS-13 (ADR-0071 D2f): the blade is an ordinary toothed contact on any
    // matter -- a stem still carrying its crown is cut by the same handler
    // and the same energy sizing as any other member, nothing refused or
    // promoted because of its branches (the pre-fix tree refuses it whole).
    let (mut w, ada, t, tree, east) = axehand();
    stand(&mut w, ada, &t, east, tree.radius(0.7) + 0.6);
    let is_down = |w: &super::ServerWorld| tree_is_down(w, t.id);
    strike_until(&mut w, ada, &t, 600, is_down);
    wait(&mut w, ada, 60);
    // Staging only: locate the freshly down crowned stem (a stem still
    // carrying bonded branches; the GS-13 saw asks no branch question).
    let id = *w
        .solids
        .stems
        .keys()
        .find(|&&id| w.solids.bonds.iter().any(|b| b.stem == id))
        .expect("the freshly down trunk still carries its crown");
    assert!(
        w.solids.bodies.contains_key(&id),
        "premise: the crowned stem stands as a born solid (nothing to promote)"
    );
    let branches: Vec<_> = w
        .solids
        .bonds
        .iter()
        .filter(|b| b.stem == id)
        .map(|b| b.branch)
        .collect();
    assert!(!branches.is_empty(), "premise: the stem carries branches");
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let up = pos.normalize();
    let (_, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let laid = |w: &ServerWorld| {
        w.items
            .laid
            .values()
            .map(|(item, ..)| item.mass())
            .sum::<f64>()
    };
    let before = solids_mass(&w) + laid(&w);
    // Blade at the trunk (disc plane containing the feed `up`), presented
    // as a fed sawbench presents it: material carried into the disc at
    // 0.05 m/s, shaft power 300 W a hit.
    let (saw_id, _) = mount_blade_head(&mut w, pos, north, 0.3, 0.004, 0.008, "steel_hardened");
    let hit = |w: &mut ServerWorld| {
        let Some(i) = w.index(id) else { return };
        w.world.bodies[i].structure.velocity[0] = -up * 0.05;
        w.apply_saw_hits(&[SawHit {
            saw_id,
            entity: id.0,
            power_w: 300.0,
        }]);
    };
    for _ in 0..40 {
        hit(&mut w);
    }
    let laid_after = laid(&w);
    assert!(
        laid_after > 0.0,
        "the powered blade removed matter from the crowned stem (dust laid)"
    );
    for branch in &branches {
        assert!(
            w.solids.bodies.contains_key(branch),
            "branch piece {branch:?} still stands whole after the sawing"
        );
    }
    let after = solids_mass(&w) + laid_after;
    // Tolerance 2e-3 rel, as on the fed-rod bench: when the groove severs
    // the stem piece, the shared compound commit rebuilds its fragment
    // cells and their cached volumes gain ~0.09% once (measured here:
    // +0.526 kg on 615.7 kg; the pre-existing "Commit cell-volume drift"
    // in future-improvements, owned by the solids commit line -- not
    // this path's ledger, whose dust is the exact removed volume).
    assert!(
        (after - before).abs() < 2e-3 * before,
        "dust+pieces ledger: {before:.4} kg before = {after:.4} kg after \
         (solids + laid), nothing refused, promoted or lost"
    );
}

#[test]
fn saw_pitch_changes_the_kerf_it_can_plan() {
    // GS-13: tooth pitch is spec data, and the sizing reads it. Two blade
    // rows identical but for pitch -- a very fine 2 mm tooth against a
    // coarse 32 mm rim pitch (a 24-tooth Ø254 mm rip blade) -- fed the
    // same contact energy take different kerf depths: the coarse teeth
    // carry bigger chips per tooth, so a joule plans more removed volume
    // (research L2's named expectation -- `a_coarser_pitch_removes_more_
    // per_stroke_at_the_same_energy`: removed volume scales with
    // (pitch/ref)^0.5, i.e. u_saw by its inverse; see the ADR-0071 GS-13
    // pitch-direction decision). The head material
    // is spec data too: a copper head's pack law resolves and cuts wood,
    // an id no pack carries cuts nothing -- no head constant in server code.
    fn run(pitch: f64, head_material: &str) -> f64 {
        let (mut w, id, centre, up, north, _) = rod_world(0.9);
        let (saw_id, _) =
            mount_blade_head(&mut w, centre, north, 0.18, 0.004, pitch, head_material);
        for _ in 0..25 {
            set_velocity(&mut w, id, -up * 0.05);
            w.apply_saw_hits(&[SawHit {
                saw_id,
                entity: id.0,
                power_w: 300.0,
            }]);
            if w.index(id).is_none() {
                // Severed pieces went their own way; the dust is laid.
                break;
            }
        }
        dust_mass(&w, "spruce_green").0
    }
    let fine = run(0.002, "steel_hardened");
    let coarse = run(0.032, "steel_hardened");
    println!("pitch rows: fine 2mm dust {fine:.4} kg, coarse 32mm dust {coarse:.4} kg");
    assert!(
        coarse > fine * 1.25,
        "coarse pitch plans the deeper kerf at the same energy: \
         fine {fine:.4} kg dust vs coarse {coarse:.4} kg"
    );
    let copper = run(0.008, "copper_c11000");
    assert!(
        copper > 0.0,
        "a copper head row from pack data cuts wood with no code change: {copper:.4} kg"
    );
    let unknown = run(0.008, "gs13_no_such_head_material");
    assert_eq!(
        unknown, 0.0,
        "an unknown head id resolves no law and presents no contact"
    );
}

/// Blade radius (m) and kerf (m) of the powered-on-built fixture.
const BLADE_R: f64 = 0.18;
const KERF: f64 = 0.004;

#[test]
fn a_powered_blow_on_a_built_member_works_the_same_matter() {
    // GS-5: a powered saw blade meeting a built FEA board resolves the
    // board's part solid through the one handler (no hand pre-emption, no
    // anchored refusal), notches it by contact energy, and severs it at
    // the spent ligament -- every cubic metre removed lies as dust in the
    // one heap at the blade, ledger to 1e-9 kg.
    let (mut w, ada, id) = super::building_cut_tests::board();
    let virgin_vol = total_volume(&w, id);
    let up = w.spawn.normalize();
    let (axis, nodes0) = {
        let s = &w.world.bodies[w.index(id).unwrap()].structure;
        let e = (0..s.element_count())
            .find_map(|e| s.member(e))
            .expect("a member");
        (
            (s.position[e.1] - s.position[e.0]).normalize(),
            s.position.clone(),
        )
    };
    let centre = nodes0.iter().sum::<DVec3>() / nodes0.len() as f64;
    // The board stands beside the blade (its centre 0.30 m to the side, clear of the disc) in a
    // bench's guide: it goes sideways whole, and no other way (on its narrow edge it would topple
    // into the blade by itself). It is pushed into the disc with a hand's force, not carried
    // through at a set speed: 5 cm/s took kilowatts of a crank that gives 60 W (ADR-0126).
    let side = up.cross(axis).normalize();
    let (saw_id, crank) = mount_blade(&mut w, centre + side * 0.30, axis, BLADE_R, KERF);
    w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
        .unwrap();
    // The guide: how far the board has come and how fast it goes, pushed with `force` (N).
    let guide = |w: &mut ServerWorld, force: f64| {
        let i = w.index(id).unwrap();
        let body = &mut w.world.bodies[i];
        let s = &mut body.structure;
        let n = nodes0.len() as f64;
        let come = (s.position.iter().zip(&nodes0))
            .map(|(p, p0)| (*p - *p0).dot(side))
            .sum::<f64>()
            / n;
        let speed = s.velocity.iter().map(|v| v.dot(side)).sum::<f64>() / n;
        let speed = speed + force / s.total_mass() * DT;
        for (p, p0) in s.position.iter_mut().zip(&nodes0) {
            *p = *p0 + side * come;
        }
        s.velocity.fill(side * speed);
        s.angular_velocity.fill(DVec3::ZERO);
        body.solver.reset_history(&body.structure);
        come
    };
    // (Whoever cranks it stands by: a player who is told nothing falls down limp, and fell on the
    // board, pushing it 6 cm into the blade.)
    let step = |w: &mut ServerWorld| super::building_tests::wait(w, ada, 1);
    for _ in 0..90 {
        guide(&mut w, 0.0);
        step(&mut w);
    }
    let speed = w
        .mech_view()
        .parts
        .iter()
        .find(|p| p.id == saw_id)
        .unwrap()
        .speed;
    assert!(speed.abs() > 8.0, "blade at cutting speed: {speed} rad/s");
    assert!(
        (total_volume(&w, id) - virgin_vol).abs() < 1e-12,
        "a stationary workpiece loses nothing to a spinning blade"
    );
    let mut severed = false;
    let mut ticks = 0u32;
    let mut come = 0.0;
    for _ in 0..12_000 {
        ticks += 1;
        come = guide(&mut w, 60.0);
        step(&mut w);
        // Severed when the saw has laid dust and the board has parted:
        // its record split, or a piece has come apart under a new id
        // carrying its part solid (the apart step can consume the
        // board's record within the severing tick itself).
        if dust_mass(&w, "spruce_green").0 > 0.0
            && (w
                .building
                .part_solids
                .get(&id)
                .is_none_or(|ps| ps.len() >= 2)
                || w.building
                    .built
                    .keys()
                    .any(|b| *b != id && w.building.part_solids.contains_key(b)))
        {
            severed = true;
            break;
        }
    }
    assert!(
        severed,
        "the powered blade severed the built board in {ticks} feed ticks ({come} m on)"
    );
    wait(&mut w, ada, 90);
    let pieces: Vec<_> = w
        .building
        .built
        .keys()
        .copied()
        .filter(|b| *b == id || w.building.part_solids.contains_key(b))
        .collect();
    assert!(
        pieces.len() >= 2,
        "the sawn board is pieces now: {pieces:?}"
    );
    let solid_vol: f64 = pieces.iter().map(|b| total_volume(&w, *b)).sum();
    let (dust, heaps) = dust_mass(&w, "spruce_green");
    let residual = ((virgin_vol - solid_vol) * 800.0 - dust).abs();
    println!(
        "powered-on-built: severed in {ticks} feed ticks, dust {dust:.6} kg in {heaps} \
         heap(s), ledger residual {residual:.3e} kg"
    );
    assert!(dust > 0.0, "the blade laid its dust");
    assert_eq!(heaps, 1, "all the kerf dust lies in one heap at the blade");
    assert!(
        residual <= 1e-9,
        "dust ledger residual {residual} kg (virgin {virgin_vol} m3, solids {solid_vol} m3)"
    );
}

#[test]
fn a_winch_hooked_at_node_zero_keeps_its_joint_probe() {
    // GS-5 round 1 (REVIEW blocker): the node-0 probe rides the body's
    // centroid for multi-node bodies so a saw at mid-span is presented
    // the hit -- but a winch rope tied at joint 0 must keep answering
    // for joint 0 (the BodyProbe contract, types.rs:288): tension and
    // reaction at the centroid would be wrong rope geometry and torque.
    // Unhooked, the same body keeps the GS-5 centroid probe.
    let (mut w, _ada, id) = super::building_cut_tests::board();
    let up = w.spawn.normalize();
    let (axis, v0) = {
        let i = w.index(id).unwrap();
        let s = &mut w.world.bodies[i].structure;
        let e = (0..s.element_count())
            .find_map(|e| s.member(e))
            .expect("a member");
        let axis = (s.position[e.1] - s.position[e.0]).normalize();
        // A distinct node-0 velocity, so the probe's velocity answers too.
        let v0 = up * 0.3 + axis * 0.1;
        s.velocity[0] = v0;
        (axis, v0)
    };
    let node0 = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    // Drum above the board's first-node end: its nearest joint is 0.
    w.apply_mech(
        &MechCommand::MountAxle {
            host: None,
            at: node0 + up * 1.2,
            axis,
            radius: 0.05,
            length: 0.9,
        },
        None,
    )
    .unwrap();
    let axle = w.mech_view().parts.iter().map(|p| p.id).max().unwrap();
    w.apply_mech(
        &MechCommand::Attach {
            axle,
            spec: MechSpec::Winch {
                radius: 0.12,
                max_rope: 8.0,
            },
            along: 0.0,
        },
        None,
    )
    .unwrap();
    let winch = w
        .mech_view()
        .parts
        .iter()
        .find(|p| matches!(p.spec, MechSpec::Winch { .. }))
        .expect("the winch")
        .id;
    let probe0 = |w: &ServerWorld| {
        w.mech_body_probes()
            .into_iter()
            .find(|p| p.entity == id.0 && p.node == 0)
            .expect("a node-0 probe")
    };
    // Unhooked: the GS-5 centroid probe (preserved behaviour).
    {
        let s = &w.world.bodies[w.index(id).unwrap()].structure;
        let count = s.position.len() as f64;
        let cen = s.position.iter().sum::<DVec3>() / count;
        let cenv = s.velocity.iter().sum::<DVec3>() / count;
        assert!(
            (cen - s.position[0]).length() > 0.5,
            "premise: centroid stands off node 0 by {} m",
            (cen - s.position[0]).length()
        );
        let p = probe0(&w);
        assert!(
            (p.position - cen).length() < 1e-12,
            "unhooked node-0 probe rides the centroid: {:?} vs {cen:?}",
            p.position
        );
        assert!(
            (p.velocity - cenv).length() < 1e-12,
            "unhooked node-0 probe velocity is the centroid's: {:?} vs {cenv:?}",
            p.velocity
        );
    }
    assert_eq!(
        w.mech_hook_target(winch, w.index(id).unwrap()).0,
        0,
        "premise: the drum's nearest joint is node 0"
    );
    w.apply_mech(
        &MechCommand::HookWinch {
            winch,
            target: Some(id),
        },
        None,
    )
    .unwrap();
    let p = probe0(&w);
    assert!(
        (p.position - node0).length() < 1e-12,
        "winch-hooked node-0 probe reports its joint, not the centroid: {:?} vs {node0:?}",
        p.position
    );
    assert!(
        (p.velocity - v0).length() < 1e-12,
        "winch-hooked node-0 probe velocity is the joint's: {:?} vs {v0:?}",
        p.velocity
    );
}
