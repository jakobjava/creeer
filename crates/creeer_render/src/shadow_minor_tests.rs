//! Audit-minor tests for the shadow basis and gate (m3, m4), split out to keep
//! `shadow.rs` under the line limit.

use super::*;

/// The light basis must turn continuously as the sun crosses the zenith: the reference
/// axis must not switch there (audit m3).
#[test]
fn light_basis_is_continuous_through_the_zenith() {
    let mut previous: Option<LightBasis> = None;
    for step in 0..=160u32 {
        // Elevation 70° to 110° through the zenith, in the XY plane, in quarter degrees.
        #[allow(clippy::cast_precision_loss)] // small step counts
        let elevation = (70.0 + f64::from(step) * 0.25).to_radians();
        let (sin, cos) = creeer_math::det::sin_cos(elevation);
        let basis = LightBasis::new(DVec3::new(cos, sin, 0.0));
        if let Some(previous) = previous {
            assert!(
                basis.right.dot(previous.right) > 0.9,
                "right flipped at step {step}: {} vs {}",
                basis.right,
                previous.right
            );
            assert!(
                basis.up.dot(previous.up) > 0.9,
                "up flipped at step {step}: {} vs {}",
                basis.up,
                previous.up
            );
        }
        previous = Some(basis);
    }
}

/// A chunk beside the far cascade (outside its shadow-distance sphere but inside the
/// cascade sphere sideways) casts into it: the terrain gate must agree with
/// `may_cast_into`, not with the Euclidean distance to the camera (audit m4).
#[test]
fn terrain_gate_matches_may_cast_into() {
    let basis = LightBasis::new(DVec3::new(0.0, 0.0, -1.0));
    let far = Cascade {
        view_proj: Mat4::IDENTITY,
        center: Vec3::new(0.0, 0.0, -250.0),
        radius: 357.0,
        far: 250.0,
        texel: 0.35,
    };
    let cascades = [far, far, far, far];
    // Centre 250 m ahead and 357 m lateral (the audit's geometry), radius 10 m: the
    // Euclidean distance (435.8 m) exceeds the 250 m shadow distance, yet the chunk
    // overlaps the far cascade sideways (offset 357 m <= reach 367 m).
    let centre = Vec3::new(357.0, 0.0, -250.0);
    assert!(far.may_cast_into(&basis, centre, 10.0));
    assert!(
        any_may_cast(&cascades, &basis, centre, 10.0),
        "a chunk beside the far cascade must cast into it"
    );
    assert!(!any_may_cast(
        &cascades,
        &basis,
        Vec3::new(5_000.0, 0.0, -250.0),
        10.0
    ));
}
