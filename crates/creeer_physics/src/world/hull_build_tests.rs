//! Regression tests for degenerate, nearly-coplanar, and clipped-rock point
//! clouds passed to [`Hull::new`] (reproducing the `by_ends[&(b, a)]` panic).

use super::super::hull::{Hull, HullError};
use creeer_math::glam::DVec3;

/// Every non-Err hull must be closed, outward-normal, manifold, finite, and positive-volume.
fn assert_valid_closed_hull(hull: &Hull, label: &str) {
    assert!(
        hull.volume().is_finite() && hull.volume() > 0.0,
        "{label}: invalid volume {}",
        hull.volume()
    );
    assert!(
        hull.bounding_radius().is_finite() && hull.bounding_radius() > 0.0,
        "{label}: invalid radius {}",
        hull.bounding_radius()
    );
    assert!(
        hull.vertices().len() >= 4 && hull.faces().len() >= 4,
        "{label}: too few vertices ({}) or faces ({})",
        hull.vertices().len(),
        hull.faces().len()
    );
    let mut directed = std::collections::BTreeMap::new();
    for (f, face) in hull.faces().iter().enumerate() {
        assert!(
            face.normal.is_finite() && (face.normal.length() - 1.0).abs() < 1e-6,
            "{label}: face {f} bad normal {:?}",
            face.normal
        );
        assert!(
            face.offset.is_finite(),
            "{label}: face {f} non-finite offset"
        );
        assert!(
            face.ring.len() >= 3,
            "{label}: face {f} has fewer than 3 corners: {:?}",
            face.ring
        );
        for k in 0..face.ring.len() {
            let a = face.ring[k];
            let b = face.ring[(k + 1) % face.ring.len()];
            assert_ne!(a, b, "{label}: face {f} self-loop at {a}");
            assert!(
                directed.insert((a, b), f).is_none(),
                "{label}: duplicate directed edge ({a}, {b})"
            );
            // Outward normal: face vertices sit on the positive side of the centroid (origin).
            let v = hull.vertices()[a];
            assert!(v.is_finite(), "{label}: non-finite vertex {a}");
        }
        assert!(
            face.offset > -1e-9 * hull.bounding_radius(),
            "{label}: face {f} normal points inward (offset {})",
            face.offset
        );
    }
    for &(a, b) in directed.keys() {
        assert!(
            directed.contains_key(&(b, a)),
            "{label}: unmatched half-edge ({a}, {b})"
        );
    }
    for edge in hull.edges() {
        assert_ne!(
            edge.faces[0], edge.faces[1],
            "{label}: edge {edge:?} has identical faces"
        );
        assert_eq!(
            directed.get(&(edge.ends[0], edge.ends[1])),
            Some(&edge.faces[0]),
            "{label}: edge {edge:?} mismatches face 0"
        );
        assert_eq!(
            directed.get(&(edge.ends[1], edge.ends[0])),
            Some(&edge.faces[1]),
            "{label}: edge {edge:?} mismatches face 1"
        );
    }
}

#[test]
fn degree_three_nearly_collinear_corner_does_not_panic() {
    // A cube with one corner bevelled by a razor-thin triple of faces around a
    // degree-3 apex whose incident turns are all within PLANAR * extent.
    // The apex previously had `bends[v] == false`, dropping it from all three
    // faces and panicking on `by_ends[&(b, a)]`.
    let base = vec![
        DVec3::new(-0.05, -0.05, -0.05),
        DVec3::new(0.05, -0.05, -0.05),
        DVec3::new(-0.05, 0.05, -0.05),
        DVec3::new(0.05, 0.05, -0.05),
        DVec3::new(-0.05, -0.05, 0.05),
        DVec3::new(0.05, -0.05, 0.05),
        DVec3::new(-0.05, 0.05, 0.05),
        DVec3::new(0.05, 0.05, 0.05),
    ];
    for shift in [1e-10_f64, 5e-10, 1e-9, 2e-9, 5e-9, 1e-8] {
        let mut pts = base.clone();
        // Flat cap above +Y face with a nearly-flat degree-3 peak.
        pts.push(DVec3::new(0.0, 0.05 + shift, 0.0));
        // Slightly raised corners on the top face so three faces meet gently.
        pts.push(DVec3::new(0.02, 0.05 + shift * 0.5, 0.0));
        pts.push(DVec3::new(-0.01, 0.05 + shift * 0.5, 0.017));
        pts.push(DVec3::new(-0.01, 0.05 + shift * 0.5, -0.017));
        if let Ok((hull, _)) = Hull::new(&pts) {
            assert_valid_closed_hull(&hull, &format!("shift={shift:e}"));
        }
    }
}

#[test]
fn clipped_rock_nearly_coplanar_bevels_and_duplicates_never_panic() {
    // Deterministic pseudo-random stress sweep simulating repeated high-energy
    // bevel cuts on a chert lump (near-coplanar vertices, tiny slivers, duplicates).
    let mut state = 0x5EED_C0DE_1234_5678_u64;
    let mut next = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        #[allow(clippy::cast_precision_loss)]
        let u = (state >> 11) as f64 / (1u64 << 53) as f64;
        2.0 * u - 1.0
    };
    let mut ok_count = 0usize;
    for case in 0..400 {
        let scale = 0.05;
        let eps = 1e-9 * scale;
        let mut pts = vec![
            DVec3::new(-scale, -scale, -scale),
            DVec3::new(scale, -scale, -scale),
            DVec3::new(-scale, scale, -scale),
            DVec3::new(scale, scale, -scale),
            DVec3::new(-scale, -scale, scale),
            DVec3::new(scale, -scale, scale),
            DVec3::new(-scale, scale, scale),
            DVec3::new(scale, scale, scale),
        ];
        // Add near-coplanar jittered bevel vertices & occasional exact duplicates.
        let extra = 6 + (case % 24);
        let mag = match case % 5 {
            0 => eps * 0.5,
            1 => eps * 1.5,
            2 => eps * 4.0,
            3 => eps * 20.0,
            _ => scale * 1e-5,
        };
        for j in 0..extra {
            if j % 5 == 0 {
                let copy = pts[j % pts.len()];
                pts.push(copy);
                continue;
            }
            let base = if j % 2 == 0 {
                // Near one of the 6 faces.
                let axis = j % 3;
                let sign = if (j / 3) % 2 == 0 { 1.0 } else { -1.0 };
                let mut v = DVec3::new(next() * scale, next() * scale, next() * scale);
                v[axis] = sign * (scale + next().abs() * mag);
                v
            } else {
                // Nearly collinear along a box edge.
                let mut v = DVec3::new(next() * scale, scale + next() * mag, scale + next() * mag);
                v.x = v.x.clamp(-scale, scale);
                v
            };
            pts.push(base);
        }
        match Hull::new(&pts) {
            Ok((hull, _)) => {
                ok_count += 1;
                assert_valid_closed_hull(&hull, &format!("case={case}"));
            }
            Err(HullError::Flat) => {}
            Err(e) => panic!("case={case}: unexpected error {e:?}"),
        }
    }
    assert!(
        ok_count > 300,
        "expected valid hulls for most cases, got {ok_count}"
    );
}

#[test]
fn razor_thin_curved_ring_and_chipped_lump_never_panic() {
    // A gently bowed ring (transitive coplanar merge trap) capped slightly above/below,
    // plus a razor-thin slab whose extent approaches the planar threshold.
    let mut pts = Vec::new();
    for k in 0..24 {
        let a = std::f64::consts::TAU * f64::from(k) / 24.0;
        let (s, c) = creeer_math::det::sin_cos(a);
        let wobble = 2e-9 * f64::from(k % 3);
        pts.push(DVec3::new(0.045 * c, -0.025, 0.035 * s));
        pts.push(DVec3::new(0.045 * c, 0.025 + wobble, 0.035 * s));
        // Mid-edge point displaced slightly right at PLANAR threshold.
        let b = std::f64::consts::TAU * (f64::from(k) + 0.5) / 24.0;
        let (sb, cb) = creeer_math::det::sin_cos(b);
        let r = 0.045 * (1.0 + 1e-9);
        pts.push(DVec3::new(r * cb, 0.0, 0.035 * (1.0 + 1e-9) * sb));
    }
    let (hull, _) = Hull::new(&pts).expect("chipped lump produces valid hull");
    assert_valid_closed_hull(&hull, "curved_ring");

    // Razor-thin wedge with thickness ~1e-8 m on a 1 m span.
    let thin = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(1.0, 0.0, 0.0),
        DVec3::new(0.0, 1.0, 0.0),
        DVec3::new(0.0, 0.0, 1e-8),
        DVec3::new(0.5, 0.5, 1e-8 + 5e-10),
        DVec3::new(0.5, 0.5, -5e-10),
    ];
    if let Ok((h, _)) = Hull::new(&thin) {
        assert_valid_closed_hull(&h, "thin_wedge");
    }
}
