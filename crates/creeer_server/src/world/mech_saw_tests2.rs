//! The powered saw refuses a stem still joined to its branches (split from
//! `mech_saw_tests` for the 400-line rule).

use super::DT;
use super::building_cut_tests::total_volume;
use super::mech_saw_tests::{dust_mass, mount_blade};
use super::trees_tests::{axehand, stand, strike_until, tree_is_down, wait};
use creeer_math::glam::DVec3;
use creeer_net::message::{MechCommand, MechSpec};
use creeer_sim::mech_world::SawHit;

#[test]
fn power_saw_refuses_a_stem_still_joined_to_its_branches() {
    let (mut w, ada, t, tree, east) = axehand();
    stand(&mut w, ada, &t, east, tree.radius(0.7) + 0.6);
    let is_down = |w: &super::ServerWorld| tree_is_down(w, t.id);
    strike_until(&mut w, ada, &t, 600, is_down);
    wait(&mut w, ada, 60);
    let id = *w
        .solids
        .stems
        .keys()
        .find(|&&id| w.has_kept_branches(id))
        .expect("the freshly down trunk still carries its crown");
    assert!(
        !w.is_sawable_timber(id),
        "a crowned part is not sawable timber"
    );
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let mass_before = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    let laid_before: f64 = w.items.laid.values().map(|(item, ..)| item.mass()).sum();
    // Mount a spinning-sized blade right at the trunk and strike it repeatedly, as a fed
    // sawbench would present it.
    w.apply_mech(
        &MechCommand::MountAxle {
            host: None,
            at: pos,
            axis: DVec3::X,
            radius: 0.05,
            length: 0.8,
        },
        None,
    )
    .unwrap();
    w.apply_mech(
        &MechCommand::Attach {
            axle: 1,
            spec: MechSpec::Saw {
                radius: 0.3,
                kerf: 0.004,
            },
            along: 0.0,
        },
        None,
    )
    .unwrap();
    for _ in 0..10 {
        w.apply_saw_hits(&[SawHit {
            saw_id: 2,
            entity: id.0,
            power_w: 1.0,
        }]);
    }
    assert!(
        w.solids.bodies.contains_key(&id),
        "the stem is a born solid (the saw neither promoted nor replaced it)"
    );
    assert!(
        w.has_kept_branches(id),
        "the crown is still joined after the refused sawing"
    );
    let mass_after = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    let laid_after: f64 = w.items.laid.values().map(|(item, ..)| item.mass()).sum();
    assert!(
        (mass_after - mass_before).abs() < 1e-9 && (laid_after - laid_before).abs() < 1e-9,
        "crown mass kept: body {mass_before} -> {mass_after} kg, laid dust unchanged"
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
    // The board rests on the ground beside the blade (its centre 0.30 m
    // to the side, clear of the disc); the bench carries it sideways
    // into the disc by translating its nodes whole (ground-supported,
    // so the translation is strain-free), at the feed speed.
    let side = up.cross(axis).normalize();
    let (saw_id, crank) = mount_blade(&mut w, centre + side * 0.30, axis, BLADE_R, KERF);
    w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
        .unwrap();
    for _ in 0..90 {
        w.step();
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
    let mut fed = 0.0;
    for _ in 0..600 {
        ticks += 1;
        fed += 0.05 * DT;
        {
            let i = w.index(id).unwrap();
            let body = &mut w.world.bodies[i];
            for (p, p0) in body.structure.position.iter_mut().zip(&nodes0) {
                *p = *p0 + side * fed;
            }
            for v in &mut body.structure.velocity {
                *v = side * 0.05;
            }
            body.solver.reset_history(&body.structure);
        }
        w.step();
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
        "the powered blade severed the built board in {ticks} feed ticks"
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
