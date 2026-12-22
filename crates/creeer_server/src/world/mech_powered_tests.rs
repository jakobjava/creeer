//! The powered disc's energy budget (W3-6 T3) and its near miss: a geared
//! blade at about 60 rad/s removes only what each tick's shaft power pays
//! for, however hard the work is pressed on it (ADR-0126).

use super::mech_saw_tests::{dust_mass, let_down, mount_blade, rod_world, set_velocity};
use super::trees_tests::{axehand, put, stand, strike_until, tree_is_down, wait};
use super::{DT, ServerWorld};
use creeer_math::glam::DVec3;
use creeer_net::message::{MechCommand, MechSpec};

/// Blade radius (m) and kerf (m) of the T3 fixture, and the rod's radius.
const BLADE_R: f64 = 0.18;
const KERF: f64 = 0.004;
const ROD_R: f64 = 0.12;

/// Gears a crank shaft up 6:1 onto the blade shaft at `centre` (crank gear
/// 24T meshing the blade shaft's 4T gear — the mesh ratio is the teeth
/// ratio — centres 0.28 m apart along `up`): `(saw_id, crank_id)`.
fn mount_geared_saw(w: &mut ServerWorld, centre: DVec3, axis: DVec3, up: DVec3) -> (u32, u32) {
    for (at, gear_r, gear_teeth, spec_along) in [
        (
            centre,
            0.04,
            4,
            MechSpec::Saw {
                radius: BLADE_R,
                kerf: KERF,
                pitch: 0.008,
                head_material: "steel_hardened".into(),
            },
        ),
        (
            centre + up * 0.28,
            0.24,
            24,
            MechSpec::Crank { arm_radius: 0.30 },
        ),
    ] {
        w.apply_mech(
            &MechCommand::MountAxle {
                host: None,
                at,
                axis,
                radius: 0.04,
                length: 0.6,
            },
            None,
        )
        .unwrap();
        let axle = w.mech_view().parts.iter().map(|p| p.id).max().unwrap();
        w.apply_mech(
            &MechCommand::Attach {
                axle,
                spec: MechSpec::Gear {
                    radius: gear_r,
                    teeth: gear_teeth,
                },
                along: 0.0,
            },
            None,
        )
        .unwrap();
        w.apply_mech(
            &MechCommand::Attach {
                axle,
                spec: spec_along,
                along: 0.25,
            },
            None,
        )
        .unwrap();
    }
    let view = w.mech_view();
    let saw = view
        .parts
        .iter()
        .find(|p| matches!(p.spec, MechSpec::Saw { .. }))
        .unwrap()
        .id;
    let crank = view
        .parts
        .iter()
        .find(|p| matches!(p.spec, MechSpec::Crank { .. }))
        .unwrap()
        .id;
    (saw, crank)
}

fn blade_speed(w: &ServerWorld, saw_id: u32) -> f64 {
    w.mech_view()
        .parts
        .iter()
        .find(|p| p.id == saw_id)
        .unwrap()
        .speed
}

#[test]
fn disc_removes_only_what_its_power_pays_for() {
    // One geared run: the blade spun up under the rod held clear of it, then the rod let down
    // on it with `press` (N) for at most `ticks`. Returns (severed, the work the hand put in
    // (J), the work the kerf's volume takes at the law's specific energy (J), the blade's
    // speed at the end).
    fn run(press: f64, ticks: usize) -> (bool, f64, f64, f64) {
        let (mut w, id, centre, up, north, _) = rod_world(0.9);
        let d = w.items.densities.as_ref().expect("packs");
        let rho = d.of("spruce_green").expect("density");
        let u_law = d.law("spruce_green").expect("spruce law").u_saw;
        let (saw_id, crank) = mount_geared_saw(&mut w, centre, north, up);
        let ada = w.avatar_of("ada");
        w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
            .unwrap();
        let base = centre + up * (BLADE_R + ROD_R + 0.01);
        let turn = w.world.bodies[w.index(id).unwrap()].structure.orientation[0];
        let hand = |w: &ServerWorld| {
            let speed = blade_speed(w, crank).abs();
            creeer_sim::mech_world::crank_torque(0.30, speed, 1.0) * speed * DT
        };
        let mut energy = 0.0;
        for _ in 0..360 {
            // Held on the feed line (the bench's rollers), carried at rest.
            let i = w.index(id).unwrap();
            w.world.bodies[i].structure.position[0] = base;
            set_velocity(&mut w, id, DVec3::ZERO);
            w.step();
            energy += hand(&w);
        }
        let omega = blade_speed(&w, saw_id).abs();
        assert!(omega > 25.0, "geared blade spins past 25 rad/s: {omega}");
        let mut severed = false;
        for _ in 0..ticks {
            let_down(&mut w, id, (base, up), turn, press);
            // (The hand's torque falls with speed: the greater of its work at the speeds
            // before and after bounds the tick's within the speed's change.)
            let before = hand(&w);
            w.step();
            energy += before.max(hand(&w));
            if w.solids.bodies.len() >= 2 {
                severed = true;
                break;
            }
        }
        let removed = dust_mass(&w, "spruce_green").0 / rho;
        (
            severed,
            energy,
            removed * u_law,
            blade_speed(&w, saw_id).abs(),
        )
    }

    // Pressed as the train can bear, the rod severs, and the kerf's every joule was the hand's.
    let (severed, energy, spent, _) = run(60.0, 12_000);
    println!("60 N: {energy:.0} J in, {spent:.0} J of kerf");
    assert!(severed, "the rod severs");
    assert!(spent <= energy, "no free kerf: {spent} J out of {energy} J");
    assert!(
        spent > 0.4 * energy,
        "most of the hand's work is in the kerf: {spent} J of {energy} J"
    );
    // The whole section went, a kerf wide.
    let section = std::f64::consts::PI * ROD_R * ROD_R * KERF * 60.0e6;
    assert!(
        (0.8..1.2).contains(&(spent / section)),
        "{spent} J of {section}"
    );

    // Pressed far beyond it, the blade stops and takes hardly more than it was turning with.
    let (severed, energy, spent, speed) = run(2000.0, 600);
    println!("2 kN: {energy:.0} J in, {spent:.0} J of kerf, {speed:.2} rad/s");
    assert!(!severed && speed < 0.5, "jammed, at {speed} rad/s");
    assert!(spent <= energy, "no free kerf: {spent} J out of {energy} J");
}

#[test]
fn disc_beside_the_timber_removes_nothing() {
    // The sim's engagement test is generous (any timber within its bounding
    // reach of the disc centre); the server's disc raycast is the gate. A
    // rod half a metre east of the disc edge, fed down through the blade's
    // height band, is never met by the feed line in the disc plane.
    let (mut w, id, centre, up, north, _) = rod_world(0.9);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let (saw_id, crank) = mount_blade_at(&mut w, centre, north);
    let ada = w.avatar_of("ada");
    w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
        .unwrap();
    {
        let i = w.index(id).unwrap();
        w.world.bodies[i].structure.position[0] = centre + east * 0.5;
        w.world.bodies[i].structure.velocity[0] = DVec3::ZERO;
    }
    let mass0 = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    for _ in 0..60 {
        set_velocity(&mut w, id, -up * 0.05);
        w.step();
    }
    let speed = blade_speed(&w, saw_id);
    assert!(speed.abs() > 8.0, "blade at cutting speed: {speed}");
    assert!(
        w.solids.bodies.is_empty(),
        "beside the disc, nothing is promoted"
    );
    assert_eq!(
        dust_mass(&w, "spruce_green").0,
        0.0,
        "beside the disc, no dust falls"
    );
    let mass1 = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    assert!(
        (mass1 - mass0).abs() < 1e-9,
        "rod mass kept beside the disc: {mass0} -> {mass1} kg"
    );
}

fn mount_blade_at(w: &mut ServerWorld, at: DVec3, axis: DVec3) -> (u32, u32) {
    super::mech_saw_tests::mount_blade(w, at, axis, BLADE_R, KERF)
}

#[test]
fn a_spinning_disc_cuts_a_part_still_carrying_its_crown() {
    // GS-13: the refusal this test used to pin is gone end to end -- the
    // sim engagement probe no longer turns crowned timber away and the
    // server presents the fed stem to the one handler like any member.
    // The direct-hit twin (same measured commit-drift band) is
    // `the_powered_saw_cuts_a_crowned_stem_by_contact_energy`.
    let (mut w, ada, t, tree, east) = axehand();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    // Notch, then back cut (a one-sided notch can hang in the neighbours now that the
    // crown collides; the fall itself is not this test's subject).
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &super::ServerWorld| {
        w.solids
            .bodies
            .get(&w.rooted_of(t.id).expect("rooted"))
            .and_then(|s| s.slice_section(DVec3::new(0.0, 0.0, 0.7), DVec3::Z))
            .is_some_and(|sec| sec.area <= 0.46 * whole)
    };
    strike_until(&mut w, ada, &t, 400, half);
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let is_down = |w: &super::ServerWorld| tree_is_down(w, t.id);
    strike_until(&mut w, ada, &t, 400, is_down);
    wait(&mut w, ada, 60);
    let id = *w
        .solids
        .stems
        .keys()
        .find(|&&id| w.solids.bonds.iter().any(|b| b.stem == id))
        .expect("the freshly felled trunk still carries its crown");
    let branches: Vec<_> = w
        .solids
        .bonds
        .iter()
        .filter(|b| b.stem == id)
        .map(|b| b.branch)
        .collect();
    assert!(!branches.is_empty(), "premise: the stem carries branches");
    assert!(
        w.is_workable_solid(id),
        "premise: crowned grain matter passes the engagement gate (GS-13)"
    );
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let up = pos.normalize();
    let laid = |w: &ServerWorld| {
        w.items
            .laid
            .values()
            .map(|(item, ..)| item.mass())
            .sum::<f64>()
    };
    // The matter apart from the standing trees (GS-9: neighbours materialise
    // paced into the solids as she stands there; they are not this crown).
    let apart = |w: &ServerWorld| {
        (w.solids.bodies.iter())
            .filter(|(pid, _)| !w.is_rooted_root(w.compound_root_of(**pid)))
            .map(|(_, s)| s.mass_properties().0)
            .sum::<f64>()
    };
    // A cranked blade at the trunk, spun up, then the trunk fed down
    // on it on the bench's guides.
    let (_, crank) = mount_blade(&mut w, pos, DVec3::X, 0.3, 0.004);
    // Hands on the crank (mech #7): the felled trunk came to rest beyond
    // reach of where she stood to fell it, and a crank engagement by a
    // player metres away is refused. Stand her at the blade first.
    let crank_pos = w
        .mech_view()
        .parts
        .iter()
        .find(|p| p.id == crank)
        .expect("the crank is mounted")
        .pos;
    put(&mut w, ada, crank_pos);
    w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
        .unwrap();
    let clear = pos + up * 0.60;
    let turn = {
        let i = w.index(id).unwrap();
        w.world.bodies[i].structure.position[0] = clear;
        w.world.bodies[i].structure.orientation[0]
    };
    for _ in 0..60 {
        let i = w.index(id).unwrap();
        w.world.bodies[i].structure.position[0] = clear;
        set_velocity(&mut w, id, DVec3::ZERO);
        w.step();
    }
    let before = apart(&w) + laid(&w);
    let lying = laid(&w);
    for _ in 0..3600 {
        let_down(&mut w, id, (clear, up), turn, 60.0);
        w.step();
        if w.index(id).is_none() || laid(&w) > lying + 0.01 {
            break;
        }
    }
    let laid_after = laid(&w);
    assert!(
        laid_after > lying,
        "the spinning disc removed matter fed from the crowned stem"
    );
    for branch in &branches {
        assert!(
            w.solids.bodies.contains_key(branch),
            "branch piece {branch:?} still stands whole after the sawing"
        );
    }
    let after = apart(&w) + laid_after;
    // Tolerance 2e-3 rel, as on the fed-rod bench: the shared commit
    // rebuild re-derives fragment cells at the first splits (~0.1% once,
    // measured +0.526 kg on 615.7 kg in the direct-hit twin).
    assert!(
        (after - before).abs() < 2e-3 * before,
        "crown mass conserved: {before:.4} kg = solids + laid {after:.4} kg"
    );
}
