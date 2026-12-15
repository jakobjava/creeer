use super::*;
use crate::body::BodyKind;
use crate::ephemeris::Ephemeris;
use crate::kepler::{Elements, hyperbolic_anomaly};
use crate::rails::{Group, Particle};
use crate::testkit;

const EARTH: f64 = 3.986_004_418e14;
const SUN: f64 = 1.327_124_400_18e20;

#[test]
fn hohmann_from_low_orbit_to_geostationary() {
    let (dv1, dv2, time) = hohmann(EARTH, 6.678e6, 4.2164e7);
    // 2.426 + 1.467 km/s; half the period of the 24,421 km transfer ellipse: 5.275 h.
    assert!((dv1 - 2426.0).abs() < 2.0, "{dv1}");
    assert!((dv2 - 1467.0).abs() < 2.0, "{dv2}");
    assert!((time / 3600.0 - 5.275).abs() < 0.001, "{time}");
    assert!((escape_speed(EARTH, 6.371e6) - 11_186.0).abs() < 1.0);
}

#[test]
fn earths_hill_sphere_soi_and_the_moons_roche_limit() {
    let a = 1.495_978_7e11;
    assert!((hill_radius(a, 0.0, EARTH, SUN) / 1.4966e9 - 1.0).abs() < 1e-3);
    assert!((sphere_of_influence(a, EARTH, SUN) / 9.246e8 - 1.0).abs() < 1e-3);
    // Rigid-body Roche limit of the Moon: 9,492 km.
    let d = roche_limit(6.371e6, 5514.0, 3344.0);
    assert!((d / 9.492e6 - 1.0).abs() < 1e-3, "{d}");
}

/// In the frame turning with a circular pair, all five points are equilibria.
#[test]
fn lagrange_points_balance_gravity_and_the_centrifugal_force() {
    for m in [1e-6, 0.012_15, 0.1, 0.3] {
        let (mu1, mu2) = (1.0 - m, m);
        let r = 1.0;
        // Circular orbit about the barycentre, angular velocity 1 (G(M+m) = r = 1).
        let x1 = DVec3::new(-m, 0.0, 0.0);
        let x2 = DVec3::new(1.0 - m, 0.0, 0.0);
        let v1 = DVec3::new(0.0, 0.0, m); // prograde about +Y: +X moves to −Z, so v ∥ −Z at +X
        let v2 = DVec3::new(0.0, 0.0, -(1.0 - m));
        let points = lagrange_points((x1, v1, mu1), (x2, v2, mu2));
        for (k, p) in points.iter().enumerate() {
            let pull = |x: DVec3, mu: f64| {
                let d = x - *p;
                d * (mu / (d.length_squared() * d.length()))
            };
            // Centrifugal: ω²·(distance from the axis through the barycentre).
            let net = pull(x1, mu1) + pull(x2, mu2) + *p;
            assert!(net.length() < 1e-12, "m = {m}, L{}: {net}", k + 1);
        }
        let l4 = points[3];
        assert!(((l4 - x1).length() - r).abs() < 1e-14);
        assert!(((l4 - x2).length() - r).abs() < 1e-14);
        // L4 leads: it lies ahead of the secondary in its direction of motion.
        assert!((l4 - x2).dot(v2) > 0.0, "m = {m}");
    }
}

/// Audit m2: degenerate inputs to the public orbit helpers either give the finite
/// documented value or refuse — never a silent NaN/inf formatted into a view.
/// Contracts pinned here (see ADR-0097-orbit-minors):
/// - `vis_viva` with v² < 0, a non-positive radius or μ, or any non-finite input
///   is "no such orbit": 0 m/s.
/// - `Body::density`/`surface_gravity` at a non-positive or non-finite radius (or
///   non-finite/negative μ) are 0 (no such body).
/// - Lagrange points with the relative velocity parallel to the separation have
///   no orbital plane: L1–L3 stay on the line between the bodies (they depend only
///   on the separation and the mass ratio) and L4/L5 keep the equilateral geometry
///   in a deterministic arbitrary plane, so lead/trail are meaningless but the
///   points are finite. Coincident bodies collapse every point to the common
///   position.
/// - Corotating axes with no orbital plane complete the separation direction to a
///   deterministic orthonormal frame (identity axes when the bodies coincide), so
///   `to_corotating`/`from_corotating` stay exact inverses.
/// - The e = 1 anomalies are Barker's function and H = 0 (detailed in
///   `kepler/tests.rs`); here they are pinned finite/non-NaN too.
#[test]
fn degenerate_orbit_inputs_do_not_silently_nan() {
    // Scalar helpers: exact documented zeros, table-driven.
    let finite_zero: [(&str, f64); 9] = [
        ("vis_viva v2<0", vis_viva(1.0, 3.0, 1.0)),
        ("vis_viva r=0", vis_viva(1.0, 0.0, 1.0)),
        ("vis_viva r<0", vis_viva(1.0, -3.0, 1.0)),
        ("vis_viva mu<0", vis_viva(-1.0, 1.0, 1.0)),
        ("vis_viva NaN mu", vis_viva(f64::NAN, 1.0, 1.0)),
        ("vis_viva NaN r", vis_viva(1.0, f64::NAN, 1.0)),
        ("vis_viva inf a", vis_viva(1.0, 1.0, f64::INFINITY)),
        ("hyperbolic_anomaly(0,1)", hyperbolic_anomaly(0.0, 1.0)),
        (
            "parabolic mean anomaly",
            Elements {
                mu: 1.0,
                p: 2.0,
                e: 1.0,
                inclination: 0.0,
                node: 0.0,
                periapsis_argument: 0.0,
                true_anomaly: 1.0,
            }
            .mean_anomaly()
                - 0.600_649_828_874_345_6,
        ),
    ];
    for (label, value) in finite_zero {
        assert!(value.is_finite(), "{label}: {value}");
        assert!(
            value.abs() < 1e-15,
            "{label}: {value} (expected the documented 0)"
        );
    }
    // Non-degenerate vis-viva is unchanged: a circular orbit a = r.
    let r = 7.0e6;
    assert!((vis_viva(EARTH, r, r) - (EARTH / r).sqrt()).abs() < 1e-9);
    // Body density/gravity at degenerate radius or μ.
    for (label, mu, radius) in [
        ("radius 0", EARTH, 0.0),
        ("radius <0", EARTH, -1.0),
        ("radius NaN", EARTH, f64::NAN),
        ("radius inf", EARTH, f64::INFINITY),
        ("mu NaN", f64::NAN, 6.371e6),
        ("mu <0", -EARTH, 6.371e6),
    ] {
        let body = testkit::body(label, BodyKind::Planet, mu, radius);
        assert_eq!(body.density(), 0.0, "{label} density");
        assert_eq!(body.surface_gravity(), 0.0, "{label} surface gravity");
    }
    // Lagrange points, relative velocity parallel to the separation (h = 0).
    let x1 = DVec3::ZERO;
    let x2 = DVec3::X;
    let points = lagrange_points((x1, DVec3::ZERO, 3.0), (x2, DVec3::X * 2.0, 1.0));
    for (k, p) in points.iter().enumerate() {
        assert!(p.is_finite(), "parallel L{}: {p}", k + 1);
    }
    // L1 stays on the segment between the bodies.
    assert!(points[0].x > 0.0 && points[0].x < 1.0, "L1 {}", points[0]);
    assert!(
        points[0].y.abs() < 1e-15 && points[0].z.abs() < 1e-15,
        "L1 {}",
        points[0]
    );
    // L4/L5 keep the equilateral-triangle geometry (distance = separation to each body).
    for p in [points[3], points[4]] {
        assert!(((p - x1).length() - 1.0).abs() < 1e-12, "L4/L5 {p}");
        assert!(((p - x2).length() - 1.0).abs() < 1e-12, "L4/L5 {p}");
    }
    assert!(
        (points[3] - points[4]).length() > 1.0,
        "L4 and L5 are distinct"
    );
    // Coincident bodies: every point is the common position.
    let here = DVec3::new(1.0, 2.0, 3.0);
    let collapsed = lagrange_points((here, DVec3::ZERO, 3.0), (here, DVec3::X * 5.0, 1.0));
    for p in collapsed {
        assert_eq!(p, here);
    }
    // Corotating frame, h = 0: finite, the secondary still on +x, exact round trip.
    let a = (DVec3::ZERO, DVec3::ZERO);
    let b = (DVec3::X, DVec3::X * 5.0);
    let p = DVec3::new(-7.0, 4.0, 0.5);
    let framed = to_corotating(p, a, b);
    assert!(framed.is_finite(), "framed {framed}");
    assert!(
        (from_corotating(framed, a, b) - p).length() < 1e-12,
        "round trip through the degenerate frame"
    );
    assert!(
        (to_corotating(b.0, a, b) - DVec3::X).length() < 1e-12,
        "secondary on +x"
    );
    // Corotating frame, coincident bodies: identity axes about the primary.
    let c = (here, DVec3::ZERO);
    let d = (here, DVec3::X * 5.0);
    assert_eq!(to_corotating(p, c, d), p - here);
    assert_eq!(from_corotating(p, c, d), here + p);
}

#[test]
fn the_hierarchy_of_a_star_planet_and_moon() {
    let eph = testkit::system();
    let mu: Vec<f64> = eph.bodies().iter().map(|b| b.mu).collect();
    let x: Vec<DVec3> = (0..3).map(|i| eph.position(i, 0.0)).collect();
    let parents = primaries(&mu, &x);
    assert_eq!(parents, vec![None, Some(0), Some(1)]);
    assert_eq!(primary_of(&mu, &x, &parents, x[2] + DVec3::X * 3e5), 2);
    assert_eq!(primary_of(&mu, &x, &parents, x[1] + DVec3::X * 6e5), 1);
    assert_eq!(primary_of(&mu, &x, &parents, x[1] * 0.5), 0);
}

#[test]
fn corotating_coordinates_round_trip() {
    let a = (DVec3::new(1.0, 2.0, 3.0), DVec3::new(0.1, 0.0, -0.2));
    let b = (DVec3::new(5.0, -1.0, 2.0), DVec3::new(-0.3, 0.2, 0.4));
    let p = DVec3::new(-7.0, 4.0, 0.5);
    let back = from_corotating(to_corotating(p, a, b), a, b);
    assert!((back - p).length() < 1e-13);
    // The secondary sits on +x at its distance.
    let s = to_corotating(b.0, a, b);
    assert!((s - DVec3::X * (b.0 - a.0).length()).length() < 1e-13);
}

/// Routh's criterion: L4 is stable only for mass ratios below 0.0385. A test particle placed
/// near L4 librates about it for m = 0.001 and wanders off for m = 0.1.
#[test]
fn trojans_are_stable_only_below_routhes_mass_ratio() {
    for (m, stable) in [(0.001, true), (0.1, false)] {
        let mu = 1e18;
        let (mu1, mu2) = (mu * (1.0 - m), mu * m);
        let a = 1e10;
        let (r, w) = Elements::from_semi_major_axis(mu, a, 0.0, [0.0; 4]).to_state();
        let bodies = vec![
            testkit::body("Sun", BodyKind::Star, mu1, 1e8),
            testkit::body("Giant", BodyKind::GasGiant, mu2, 1e7),
        ];
        let x = vec![-r * m, r * (1.0 - m)];
        let v = vec![-w * m, w * (1.0 - m)];
        let mut eph = Ephemeris::new(bodies, x.clone(), v.clone(), 0.0);
        let l4 = lagrange_points((x[0], v[0], mu1), (x[1], v[1], mu2))[3];
        // Co-moving with L4 (rigid rotation about the barycentre), nudged by 1e-3 of a.
        let omega = (mu / (a * a * a)).sqrt();
        let axis = r.cross(w).normalize();
        let vel = axis.cross(l4) * omega;
        let mut trojan = Group::new(
            0.0,
            &[(l4 + DVec3::X * (1e-3 * a), vel)],
            vec![Particle { mass: 1.0, mu: 0.0 }],
        );
        let period = std::f64::consts::TAU / omega;
        let mut farthest = 0.0f64;
        for k in 1..=200 {
            let t = f64::from(k) * 0.25 * period;
            eph.extend_to(t);
            trojan.propagate(&eph, t, Some(0.0));
            let pair = (eph.state(0, t), eph.state(1, t));
            let here = to_corotating(trojan.state(0).0, pair.0, pair.1);
            let l4_now = to_corotating(
                lagrange_points((pair.0.0, pair.0.1, mu1), (pair.1.0, pair.1.1, mu2))[3],
                pair.0,
                pair.1,
            );
            farthest = farthest.max((here - l4_now).length() / a);
        }
        println!("m = {m}: farthest {farthest:.4} of a from L4 in 50 orbits");
        if stable {
            assert!(farthest < 0.05, "m = {m}: {farthest}");
        } else {
            assert!(farthest > 0.3, "m = {m}: {farthest}");
        }
    }
}
