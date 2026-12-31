//! What counts as an open vessel.

use super::*;

/// What is shaped about its hollow is an open vessel; a pipe, a crate and what is solid are none
/// (ADR-0168).
#[test]
fn a_pot_is_open_and_a_pipe_a_crate_and_a_brick_are_not() {
    let kit = Densities::from_data(&creeer_data::Data::base()).expect("packs");
    let of = |material: &str, size: DVec3, wall: f64| {
        let mut p = Piece::solid(material, 1900.0, Form::Block { size });
        p.wall = wall;
        kit.cavity(&p)
    };
    let pot = of("fired_clay", DVec3::splat(0.09), 0.008).expect("open");
    assert!((pot - DVec3::splat(0.074)).length() < 1e-12);
    assert!(of("fired_clay", DVec3::new(0.16, 0.05, 0.06), 0.008).is_some());
    assert_eq!(
        of("fired_clay", DVec3::new(0.36, 0.045, 0.045), 0.006),
        None
    );
    assert_eq!(of("spruce_c24", DVec3::new(0.5, 0.4, 0.4), 0.018), None);
    assert_eq!(of("fired_clay", DVec3::splat(0.09), 0.0), None);
}
