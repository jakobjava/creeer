//! Trip-hammer powered contacts (W3-6 T4/T5): the cam drops its hammer
//! by its real drop energy onto rock (chips, grit conserved) and timber
//! (push only, bruised).

use super::ServerWorld;
use super::mech_saw_tests::{dust_mass, rod_world, set_velocity, solids_mass};
use creeer_math::glam::DVec3;
use creeer_net::message::{MechCommand, MechSpec};

/// Rod radius (m) of the timber fixture under the hammer.
const ROD_R: f64 = 0.12;

/// A dynamic lump of `material` (0.5 m cube) resting east of spawn:
/// `(world, stone, centre, up, north, mass_kg)`.
pub(super) fn stone_world(
    material: &str,
) -> (
    ServerWorld,
    creeer_net::entity::EntityId,
    DVec3,
    DVec3,
    DVec3,
    f64,
) {
    use creeer_sim::items::{Form, Item, Piece};
    let mut w = super::tests::world();
    w.creative = true;
    let up = w.spawn.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let centre = w.ground_under(w.spawn + east * 3.0) + up * 0.25;
    let rho = w
        .items
        .densities
        .as_ref()
        .and_then(|d| d.of(material))
        .unwrap_or(2700.0);
    let lump = Item::Piece(
        Piece::solid(
            material,
            rho,
            Form::Lump {
                size: DVec3::splat(0.5),
            },
        ),
        Vec::new(),
    );
    let id = w.add_item(lump, centre, true);
    // The ledger is the solid's own promoted mass: the lump recipe's volume
    // is not the piece hull's box volume.
    let mass = w
        .ensure_solid(id)
        .expect("the lump promotes")
        .0
        .mass_properties()
        .0;
    (w, id, centre, up, north, mass)
}

/// The showcase trip hammer (lift 0.34 m, 15 kg head, 0.72 m arm) on a
/// world axle at `at`, with a hand crank on the same shaft.
fn mount_cam(w: &mut ServerWorld, at: DVec3, axis: DVec3) -> (u32, u32) {
    w.apply_mech(
        &MechCommand::MountAxle {
            host: None,
            at,
            axis,
            radius: 0.05,
            length: 1.0,
        },
        None,
    )
    .unwrap();
    let axle = w.mech_view().parts.iter().map(|p| p.id).max().unwrap();
    w.apply_mech(
        &MechCommand::Attach {
            axle,
            spec: MechSpec::Cam {
                lift: 0.34,
                hammer_mass: 15.0,
                arm_len: 0.72,
                // GS-13: the hammer head's material is spec data; staging
                // names the catalogue hardened steel the bands were paid
                // on (ADR-0049 numbers unchanged).
                head_material: "steel_hardened".into(),
            },
            along: 0.0,
        },
        None,
    )
    .unwrap();
    w.apply_mech(
        &MechCommand::Attach {
            axle,
            spec: MechSpec::Crank { arm_radius: 0.32 },
            along: 0.3,
        },
        None,
    )
    .unwrap();
    let view = w.mech_view();
    let cam = view
        .parts
        .iter()
        .find(|p| matches!(p.spec, MechSpec::Cam { .. }))
        .unwrap()
        .id;
    let crank = view
        .parts
        .iter()
        .find(|p| matches!(p.spec, MechSpec::Crank { .. }))
        .unwrap()
        .id;
    (cam, crank)
}

#[test]
fn trip_hammer_chips_rock_by_its_drop_energy() {
    let (mut w, id, centre, up, north, mass0) = stone_world("granite");
    // The hardness gate, read from the packs here: hardened tool steel
    // against the granite law's mean mineral hardness.
    let (steel_h, granite_h) = {
        let densities = w.items.densities.as_ref().expect("pack data");
        (
            densities.law("steel_hardened").expect("steel law").hardness,
            densities.law("granite").expect("granite law").hardness,
        )
    };
    assert!(
        steel_h >= 0.25 * granite_h,
        "steel {steel_h:.3e} Pa passes the 0.25x gate on granite {granite_h:.3e} Pa"
    );
    // Anvil (axle + arm) at the lump's top face, crank turning.
    let (_cam, crank) = mount_cam(&mut w, centre + up * (0.25 + 0.72), north);
    let ada = w.avatar_of("ada");
    w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
        .unwrap();
    for _ in 0..300 {
        w.step();
    }
    let _ = id;
    let (grit, _) = dust_mass(&w, "granite");
    assert!(grit > 0.0, "hammer chips lay granite grit");
    let loss = mass0 - solids_mass(&w);
    assert!(loss > 0.0, "the lump lost the chipped mass: {loss} kg");
    // Tolerance 2e-3 rel as on the saw path: the shared commit rebuild's
    // one-time cell-volume drift (measured 1.1e-3 there), not the contact
    // ledger — dust is the clip's removed volume at the solid's density.
    assert!(
        (loss - grit).abs() < 2e-3 * mass0,
        "lost {loss:.4} kg = grit {grit:.4} kg (of {mass0:.3} kg)"
    );
}

#[test]
fn trip_hammer_only_pushes_timber() {
    let (mut w, id, centre, up, north, mass0) = rod_world(0.9);
    let (_cam, crank) = mount_cam(&mut w, centre + up * (ROD_R + 0.72), north);
    let ada = w.avatar_of("ada");
    w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
        .unwrap();
    let set_centre = |w: &mut ServerWorld, at: DVec3| {
        let i = w.index(id).unwrap();
        w.world.bodies[i].structure.position[0] = at;
    };
    // Held at the anvil station and at rest into each tick: whatever
    // downward velocity the tick ends with, the hammer's impulse put
    // there (plus one tick of gravity, 0.16 m/s). Drop impulse
    // j = m*sqrt(2*g*h), h in [0.65, 1] x 0.34 m -> j in [31, 39] N s on
    // the 52.5 kg rod: expect 0.59-0.74 m/s, asserted loosely [0.4, 1.1].
    let mut max_down = 0.0_f64;
    for _ in 0..240 {
        set_centre(&mut w, centre);
        set_velocity(&mut w, id, DVec3::ZERO);
        w.step();
        let v = w.world.bodies[w.index(id).unwrap()].structure.velocity[0];
        max_down = max_down.max(-v.dot(up));
    }
    assert!(
        w.solids.bodies.is_empty(),
        "blunt hammer on wood bruises only: no promotion, no cut"
    );
    assert_eq!(
        dust_mass(&w, "spruce_green").0,
        0.0,
        "timber lays no dust under the hammer"
    );
    let mass1 = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    assert!(
        (mass1 - mass0).abs() < 1e-9,
        "rod mass kept under the hammer: {mass0} -> {mass1} kg"
    );
    assert!(
        (0.4..1.1).contains(&max_down),
        "hammer pushes the rod down at order j/m: {max_down:.2} m/s"
    );
}
