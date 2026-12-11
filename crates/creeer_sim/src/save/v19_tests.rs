//! Version 19's fixture: a joint drawn and given a second fastener there, whose batches
//! of fasteners a save must keep (each batch undrawn from when it was driven).

use super::Save;
use super::tests::scene;
use creeer_math::glam::{DMat3, DVec3};
use creeer_physics::structure::section::STEEL_S235;
use creeer_physics::structure::{
    ImplicitSolver, JointLaw, Scheme, Section, StructureBuilder, Support,
};
use creeer_physics::world::Body;

const DT: f64 = 1.0 / 60.0;

/// The scene with a joint drawn 15 mm and given a second fastener there (version 19: a
/// joint's batches of fasteners in `WRLD`).
fn jointed_scene() -> Save {
    let one = JointLaw {
        axial: 4.6e6,
        bearing: 6_250.0,
        withdrawal: 705.6,
        lateral: 8.69e5,
        lateral_yield: 1_097.0,
        lateral_peak: 1_262.0,
        slip_at_peak: 0.010,
        slip_at_failure: 0.020,
        twist: 13.9,
        twist_yield: 4.4,
        interaction: 1.0,
        damping: 6.4e-5,
    };
    // The nail pulled slowly by a stiff rod (as in the physics withdrawal tests): 450 ticks
    // at 2 mm/s draws it about 15 mm of its 20 mm last slip.
    let mut b = StructureBuilder::new();
    let a = b.node(DVec3::ZERO);
    let n = b.node(DVec3::Y * 0.1);
    let end = b.node(DVec3::Y * 1.1);
    b.support(a, Support::Clamped);
    b.support(
        n,
        Support::Custom {
            translation: DVec3::ONE,
            rotation: DVec3::ZERO,
        },
    );
    b.support(end, Support::Clamped);
    b.fasten(a, n, &one);
    b.beam(n, end, Section::solid_round(0.008), STEEL_S235);
    for node in [a, n] {
        b.mass(node, 1.0, DMat3::from_diagonal(DVec3::splat(1e-3)));
    }
    let mut s = b.build();
    s.gravity = DVec3::ZERO;
    let start = s.position[end];
    let mut solver = ImplicitSolver::new(&s, Scheme::Newmark, DT, 1);
    for tick in 1..=450u64 {
        #[allow(clippy::cast_precision_loss)]
        let t = tick as f64 * DT;
        s.position[end] = start + DVec3::Y * 0.002 * t;
        solver.step(&mut s);
    }
    let two = JointLaw {
        axial: 2.0 * one.axial,
        bearing: 2.0 * one.bearing,
        withdrawal: 2.0 * one.withdrawal,
        lateral: 2.0 * one.lateral,
        lateral_yield: 2.0 * one.lateral_yield,
        lateral_peak: 2.0 * one.lateral_peak,
        twist: 2.0 * one.twist,
        twist_yield: 2.0 * one.twist_yield,
        ..one
    };
    s.refasten(0, &two);
    let mut save = scene();
    save.world.add(Body::structure(s, DT));
    save.entities.push((9, None));
    save.next_id = 10;
    save
}

#[test]
#[ignore = "slow: writes the version 19 fixture; tool run by hand only on a format change — overwrites the committed fixture bytes"]
fn write_v19_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v19_g3_world.bin"
    );
    std::fs::write(path, jointed_scene().to_bytes()).unwrap();
}

/// Version 19 keeps a joint's batches: re-saving the fixture's joint (two fasteners, the
/// second driven into the drawn joint) reproduces its bytes, which a defaulted batch would
/// not.
#[test]
fn the_version_19_fixture_reads_as_it_was_saved() {
    let save = Save::from_bytes(include_bytes!("fixtures/v19_g3_world.bin")).unwrap();
    let withdrawal = save
        .world
        .bodies
        .iter()
        .filter_map(|b| b.structure.joint_withdrawal(0))
        .next()
        .expect("the fixture's joint, two fasteners");
    assert!(
        (withdrawal - 1_411.2).abs() < 1e-9,
        "two fasteners' withdrawal: {withdrawal} N"
    );
    let again = Save::from_bytes(&save.to_bytes()).unwrap();
    assert_eq!(again.to_bytes(), save.to_bytes());
}
