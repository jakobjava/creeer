//! Audit M2 degenerate-input tests for assembly (split out of assembly_tests.rs at the 400-line gate).

use crate::assembly::{Fastening, Motion, Part, Profile, assemble};
use crate::assembly_tests::{NAILED, spruce};
use creeer_math::glam::DVec3;
use creeer_physics::structure::Material;

/// A plain part between `start` and `end`, for the degenerate-input tests.
fn simple_part(start: DVec3, end: DVec3, profile: Profile, material: Material) -> Part {
    Part {
        start,
        end,
        up: DVec3::Y,
        profile,
        material,
        motion: Motion::default(),
    }
}

/// Audit M2: a part under a centimetre long used to lose its start station to the
/// same-node dedup, leaving one massless node for the builder's assert. Refused.
#[test]
fn a_part_shorter_than_a_centimetre_is_refused_not_a_panic() {
    let p = simple_part(
        DVec3::ZERO,
        DVec3::new(0.005, 0.0, 0.0),
        Profile::Round {
            start: 0.2,
            end: 0.2,
        },
        spruce(),
    );
    let err = assemble(std::slice::from_ref(&p), &[]).expect_err("a 5 mm part must be refused");
    assert!(err.contains("part 0"), "{err}");
}

/// Audit M2: two parts crossing at (1, 0, 0), fastened where they cross: both
/// nearest nodes stand at that one point, and the joint's zero-length equivalent
/// member used to panic. Refused, naming the coincidence.
#[test]
fn coincident_fastening_points_are_refused() {
    let profile = Profile::Round {
        start: 0.1,
        end: 0.1,
    };
    let a = simple_part(
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(2.0, 0.0, 0.0),
        profile,
        spruce(),
    );
    let b = simple_part(
        DVec3::new(1.0, -1.0, 0.0),
        DVec3::new(1.0, 1.0, 0.0),
        profile,
        spruce(),
    );
    let at = Fastening {
        a: 0,
        b: 1,
        on_a: 1.0,
        on_b: 1.0,
        law: NAILED,
    };
    let err = assemble(&[a, b], &[at]).expect_err("coincident points must be refused");
    assert!(err.contains("coincident"), "{err}");
}

/// Audit M2: out-of-reason part fields are refused by name, never built into a
/// mirrored prism, a wrong-signed section or a zero-mass node. (The infinite
/// length is last: on the old code it looped allocating stations until killed,
/// so no assert before it may pass on that code.)
#[test]
fn assemble_refuses_out_of_reason_parts() {
    let round = Profile::Round {
        start: 0.2,
        end: 0.2,
    };
    let good = |profile: Profile, material: Material| {
        simple_part(DVec3::ZERO, DVec3::new(2.0, 0.0, 0.0), profile, material)
    };
    let cases = [
        good(
            Profile::Board {
                width: -0.15,
                depth: 0.075,
            },
            spruce(),
        ),
        good(
            Profile::Round {
                start: 0.2,
                end: -0.1,
            },
            spruce(),
        ),
        good(
            round,
            Material {
                density: 0.0,
                ..spruce()
            },
        ),
        good(
            Profile::Board {
                width: 0.15,
                depth: 0.0,
            },
            spruce(),
        ),
        simple_part(
            DVec3::ZERO,
            DVec3::new(f64::INFINITY, 0.0, 0.0),
            round,
            spruce(),
        ),
    ];
    for (k, p) in cases.iter().enumerate() {
        let err =
            assemble(std::slice::from_ref(p), &[]).expect_err(&format!("case {k} must be refused"));
        assert!(err.contains("part 0"), "case {k}: {err}");
    }
}
