//! Round-1 measured-gear server tests: parked relink, mount placement and
//! reach, kit-gear link guard, steel fit band. Helpers live in
//! `measured_gear_tests`.

use super::ServerWorld;
use super::measured_gear_tests::{
    authored_gear, gear_part, mount_axle, staged_solid, staged_solid_at,
};
use super::tests::world;
use super::trees_tests::put;
use creeer_math::glam::DVec3;
use creeer_net::message::{MechCommand, MechSpec};

fn run_regions(w: &mut ServerWorld, ticks: u32, centre: DVec3) {
    for _ in 0..ticks {
        for id in w.avatars() {
            w.steer(id, &creeer_net::message::AvatarInput::default());
        }
        w.regions(&[centre]);
        w.step();
    }
}

#[test]
fn parked_mounted_gear_relinks_after_save_load_and_unpark() {
    let mut w = world();
    w.creative = true;
    let ada = w.avatar_of("ada");
    let ada_pos = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    // Gear + shaft 4 km east: parked matter at save time.
    let centre = super::tests::above(&w, 4_000.0, 1.2);
    let (gear_id, _) = staged_solid_at(&mut w, authored_gear(0.031, false), centre);
    let axle = mount_axle(&mut w, centre, 0.030);
    w.apply_mech(
        &MechCommand::MountMeasuredGear {
            axle,
            solid: gear_id,
            along: 0.0,
        },
        None,
    )
    .expect("mounts at the far shaft");
    assert_eq!(gear_part(&w).unwrap().measured_solid, Some(gear_id));
    // Rest and park (the gear body is asleep, shapeless, far from Ada).
    let mut ticks = 0;
    while !w.is_parked(gear_id) {
        run_regions(&mut w, 10, ada_pos);
        ticks += 10;
        assert!(ticks < 6000, "the far gear never parked");
    }
    // Save/load round-trip through the real save bytes.
    let bytes = w.to_save().to_bytes();
    let terrain = super::tests::terrain();
    terrain.set_edits(w.terrain.edits().clone());
    let mut loaded = ServerWorld::from_save(
        creeer_data::Data::base(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("save decodes"),
        terrain,
    );
    assert!(loaded.is_parked(gear_id), "still parked after load");
    let view = gear_part(&loaded).expect("gear part survives the load");
    assert_eq!(view.measured_solid, Some(gear_id), "parked gear re-links");
    let link = loaded
        .mech
        .world
        .measured_link(view.id)
        .expect("measured link re-discovered");
    assert!(
        (link.inertia - w.mech.world.measured_link(view.id).unwrap().inertia).abs() < 1e-12,
        "same measured values after load"
    );
    // Unpark: the body comes back still shaped by its shaft, not frozen.
    while loaded.is_parked(gear_id) {
        run_regions(&mut loaded, 10, centre);
    }
    let i = loaded.index(gear_id).expect("unparked into the world");
    assert!(
        loaded.world.bodies[i].shapes.is_empty(),
        "mounted shape state survives park/save/unpark"
    );
    let part = loaded.mech.world.part(view.id).unwrap().clone();
    let s = &loaded.world.bodies[i].structure;
    assert!(
        (s.position[0] + s.orientation[0] * link.bore_centre - part.world_pos).length() < 1e-6,
        "bore back on its shaft after unpark"
    );
}

#[test]
fn loose_matching_solid_cannot_steal_a_kit_gears_link_on_load() {
    let mut w = world();
    w.creative = true;
    let (loose_id, centre) = staged_solid(&mut w, authored_gear(0.031, false));
    // A kit gear spawned from numbers at the very centre the loose solid's
    // bore sits on (the hijack geometry: pitch/teeth/bore all match).
    let axle = mount_axle(&mut w, centre, 0.030);
    w.apply_mech(
        &MechCommand::Attach {
            axle,
            spec: MechSpec::Gear {
                radius: 0.120,
                teeth: 12,
            },
            along: 0.0,
        },
        None,
    )
    .unwrap();
    let bytes = w.to_save().to_bytes();
    let terrain = super::tests::terrain();
    terrain.set_edits(w.terrain.edits().clone());
    let loaded = ServerWorld::from_save(
        creeer_data::Data::base(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("save decodes"),
        terrain,
    );
    let view = loaded
        .mech_view()
        .parts
        .into_iter()
        .find(|p| matches!(p.spec, MechSpec::Gear { .. }))
        .expect("kit gear survives");
    assert_eq!(
        view.measured_solid, None,
        "a loose solid with shapes must not hijack a kit gear's link"
    );
    assert!(
        loaded
            .mech
            .world
            .measured_link_of_entity(loose_id.0)
            .is_none(),
        "the loose gear stays unmounted"
    );
}

#[test]
fn bore_off_the_shaft_point_is_refused_without_teleporting() {
    let mut w = world();
    w.creative = true;
    let (gear_id, centre) = staged_solid(&mut w, authored_gear(0.031, false));
    // Shaft point 60 mm away from the bore centre (along the shaft axis
    // direction is `along`; this offset is radial, so no `along` fits it).
    let up = w.spawn.normalize();
    let shaft_at = centre + up * 0.06;
    let axle = mount_axle(&mut w, shaft_at, 0.030);
    let before = w.world.bodies[w.index(gear_id).unwrap()].structure.position[0];
    let err = w
        .apply_mech(
            &MechCommand::MountMeasuredGear {
                axle,
                solid: gear_id,
                along: 0.0,
            },
            None,
        )
        .unwrap_err();
    assert!(
        err.contains("bore") || err.contains("shaft"),
        "refusal names the bore placement: {err}"
    );
    assert!(gear_part(&w).is_none(), "nothing mounted");
    let after = w.world.bodies[w.index(gear_id).unwrap()].structure.position[0];
    assert!(
        (after - before).length() < 1e-12,
        "the solid was not teleported onto the shaft"
    );
    assert!(
        !w.world.bodies[w.index(gear_id).unwrap()].shapes.is_empty(),
        "still loose matter with its shapes"
    );
}

#[test]
fn out_of_reach_mount_is_refused_reachable_mount_applies() {
    let mut w = world();
    w.creative = true;
    let (gear_id, centre) = staged_solid(&mut w, authored_gear(0.031, false));
    let axle = mount_axle(&mut w, centre, 0.030);
    let ada = w.avatar_of("ada");
    // Ada stays at spawn, metres from the staged shaft's `along` point
    // geometry: put her well out of reach first.
    let far = super::tests::above(&w, 30.0, 1.2);
    put(&mut w, ada, far);
    let err = w
        .apply_mech(
            &MechCommand::MountMeasuredGear {
                axle,
                solid: gear_id,
                along: 0.0,
            },
            Some(ada),
        )
        .unwrap_err();
    assert!(err.contains("reach"), "refusal names reach: {err}");
    assert!(gear_part(&w).is_none(), "nothing mounted from out of reach");
    // Within reach of the shaft point, the same mount applies.
    put(&mut w, ada, centre);
    w.apply_mech(
        &MechCommand::MountMeasuredGear {
            axle,
            solid: gear_id,
            along: 0.0,
        },
        Some(ada),
    )
    .expect("reachable mount applies");
    assert!(gear_part(&w).is_some());
}

#[test]
fn steel_gear_loose_beyond_its_band_is_refused() {
    let mut w = world();
    w.creative = true;
    // Bore 31.9 mm on a 30 mm shaft: 1.9 mm loose. Wood takes that on a
    // wedge; a steel gear on a steel-confined bore does not fit at 1.9 mm.
    let mut steel = authored_gear(0.0319, false);
    steel.material = "steel_hardened".into();
    steel.density = 7850.0;
    let (gear_id, centre) = staged_solid(&mut w, steel);
    let axle = mount_axle(&mut w, centre, 0.030);
    let err = w
        .apply_mech(
            &MechCommand::MountMeasuredGear {
                axle,
                solid: gear_id,
                along: 0.0,
            },
            None,
        )
        .unwrap_err();
    assert!(
        err.contains("loose"),
        "steel refusal is a fit refusal: {err}"
    );
    assert!(gear_part(&w).is_none(), "the steel gear stays loose");
}
