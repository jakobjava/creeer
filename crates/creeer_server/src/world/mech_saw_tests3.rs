//! Full-step powered saw presentation on non-wood and anchored solids (GS-13;
//! split from `mech_saw_tests2` for the 400-line rule).

use super::mech_cam_tests::stone_world;
use super::mech_saw_tests::{dust_mass, let_down, mount_blade_head, set_velocity, solids_mass};
use creeer_math::glam::DVec3;
use creeer_net::message::MechCommand;

#[test]
fn the_powered_saw_presents_and_works_non_wood_solids() {
    // GS-13: no timber/grain gate stands in front of the powered saw probe.
    // A grainless granite lump fed into a spinning hardened-steel blade in
    // full `w.step()` ticks is presented (`workable: true`), chipped by the
    // one handler, and conserves its grit + solid ledger.
    let (mut w, id, centre, up, north, mass0) = stone_world("granite");
    assert!(
        w.is_workable_solid(id),
        "premise: grainless granite solid is workable matter"
    );
    let (saw_id, crank) =
        mount_blade_head(&mut w, centre, north, 0.25, 0.004, 0.008, "steel_hardened");
    assert!(
        w.mech_body_probes()
            .iter()
            .any(|p| p.entity == id.0 && p.workable),
        "the saw probe presents non-wood solids to the drivetrain"
    );
    let ada = w.avatar_of("ada");
    w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
        .unwrap();
    let base = centre + up * 0.52;
    let set_centre = |w: &mut super::ServerWorld, at: DVec3| {
        let i = w.index(id).unwrap();
        w.world.bodies[i].structure.position[0] = at;
    };
    for _ in 0..90 {
        set_centre(&mut w, base);
        set_velocity(&mut w, id, DVec3::ZERO);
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
    // Let down on it by 60 N of its weight.
    let turn = w.world.bodies[w.index(id).unwrap()].structure.orientation[0];
    for _ in 0..1800 {
        let_down(&mut w, id, (base, up), turn, 60.0);
        w.step();
        if dust_mass(&w, "granite").0 > 0.0 {
            break;
        }
    }
    let (grit, heaps) = dust_mass(&w, "granite");
    assert!(
        grit > 0.0,
        "full-step spinning steel blade chips granite through the one handler"
    );
    assert_eq!(heaps, 1, "granite grit merges into the blade heap");
    let after = solids_mass(&w) + grit;
    assert!(
        (after - mass0).abs() < 2e-3 * mass0,
        "granite ledger conserved: {mass0:.4} kg = solids + grit {after:.4} kg"
    );

    // Same granite fed into a soft copper blade (below the 0.25x hardness
    // gate): still presented by the probe, refused by the material law.
    let (mut w2, id2, centre2, up2, north2, mass2) = stone_world("granite");
    {
        let d = w2.items.densities.as_ref().expect("pack data");
        let copper_h = d.law("copper_c11000").expect("copper law").hardness;
        let granite_h = d.law("granite").expect("granite law").hardness;
        assert!(
            copper_h < 0.25 * granite_h,
            "premise: copper {copper_h:.3e} Pa < 0.25 x granite {granite_h:.3e} Pa"
        );
    }
    let body_mass2 = w2.world.bodies[w2.index(id2).unwrap()]
        .structure
        .total_mass();
    let (_saw2, crank2) = mount_blade_head(
        &mut w2,
        centre2,
        north2,
        0.25,
        0.004,
        0.008,
        "copper_c11000",
    );
    assert!(
        w2.mech_body_probes()
            .iter()
            .any(|p| p.entity == id2.0 && p.workable),
        "even a soft blade is presented with the granite; hardness refuses it"
    );
    let ada2 = w2.avatar_of("ada");
    w2.apply_mech(
        &MechCommand::Crank {
            crank: crank2,
            dir: 1,
        },
        Some(ada2),
    )
    .unwrap();
    let base2 = centre2 + up2 * 0.52;
    let set_centre2 = |w: &mut super::ServerWorld, at: DVec3| {
        let i = w.index(id2).unwrap();
        w.world.bodies[i].structure.position[0] = at;
    };
    for _ in 0..90 {
        set_centre2(&mut w2, base2);
        set_velocity(&mut w2, id2, DVec3::ZERO);
        w2.step();
    }
    let turn2 = w2.world.bodies[w2.index(id2).unwrap()]
        .structure
        .orientation[0];
    for _ in 0..1800 {
        let_down(&mut w2, id2, (base2, up2), turn2, 60.0);
        w2.step();
    }
    let gone = base2 - w2.world.bodies[w2.index(id2).unwrap()].structure.position[0];
    assert!(
        gone.dot(up2) > 0.02 && gone.dot(up2) < 0.5,
        "premise: it lay on the soft blade, which held it: down {} m",
        gone.dot(up2)
    );
    assert_eq!(
        dust_mass(&w2, "granite").0,
        0.0,
        "soft copper blade chips no granite"
    );
    assert!(
        w2.solids.bodies.is_empty(),
        "soft copper blade commits no cut on granite"
    );
    let body_mass2_after = w2.world.bodies[w2.index(id2).unwrap()]
        .structure
        .total_mass();
    assert!(
        (body_mass2_after - body_mass2).abs() < 1e-9,
        "granite mass unchanged under soft blade: {body_mass2} -> {body_mass2_after}"
    );
    let _ = mass2;
}

#[test]
fn an_anchored_built_member_is_presented_to_the_powered_saw() {
    // GS-5/GS-13: no `!is_anchored` gate blocks an anchored structure
    // carrying part solids from being presented to the powered saw probe.
    let (mut w, _ada, id) = super::building_cut_tests::board();
    let i = w.index(id).unwrap();
    let at = w.world.bodies[i].structure.position[0];
    w.world.bodies[i]
        .structure
        .set_support(0, creeer_physics::structure::Support::Clamped);
    assert!(
        w.world.bodies[i].structure.is_anchored(),
        "premise: board is anchored"
    );
    mount_blade_head(&mut w, at, DVec3::X, 0.25, 0.004, 0.008, "steel_hardened");
    assert!(
        w.mech_body_probes()
            .iter()
            .any(|p| p.entity == id.0 && p.workable),
        "anchored built member carrying part solids is presented to the saw"
    );
}
