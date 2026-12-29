//! The contacts' gradient is their energy's slope, and their blocks in the step's matrix its
//! slope's: against differences (ADR-0135).

use super::super::shape::Pose;
use super::law::Hertz;
use super::turning::Turning;
use super::{Contact, Contacts, Law, Side};
use crate::so3;
use crate::structure::group::{Coupling, MemberState};
use creeer_math::glam::{DQuat, DVec3};

/// A moved and turned by the first six of `by`, B by the last six.
fn moved(at: &[Pose; 2], by: &[f64; 12]) -> [Pose; 2] {
    std::array::from_fn(|m| {
        let v = |k: usize| DVec3::new(by[6 * m + k], by[6 * m + k + 1], by[6 * m + k + 2]);
        Pose {
            position: at[m].position + v(0),
            rotation: (so3::exp(v(3)) * at[m].rotation).normalize(),
        }
    })
}

fn with<T>(at: &[Pose; 2], use_it: impl FnOnce(&[MemberState<'_>]) -> T) -> T {
    let x = at.each_ref().map(|p| [p.position]);
    let q = at.each_ref().map(|p| [p.rotation]);
    use_it(&[0, 1].map(|m| MemberState {
        position: &x[m],
        orientation: &q[m],
    }))
}

fn gradient(c: &Contacts, at: &[Pose; 2]) -> [f64; 12] {
    let mut g = vec![vec![DVec3::ZERO; 2]; 2];
    with(at, |s| c.add_gradient(s, &mut g));
    std::array::from_fn(|k| g[k / 6][k % 6 / 3][k % 3])
}

/// Two bodies pressed together at a point far from both middles, sliding, the friction's anchor
/// beside the contact; the normal turning with `turning` (0 for A, 1 for B, 2 for neither).
fn pressed(turning: usize) -> (Contacts, [Pose; 2]) {
    let turn = |x: f64, y: f64, z: f64| so3::exp(DVec3::new(x, y, z));
    let at = [
        Pose {
            position: DVec3::new(0.1, 0.3, -0.2),
            rotation: turn(0.2, -0.4, 0.1),
        },
        Pose {
            position: DVec3::new(-0.2, -0.25, 0.1),
            rotation: turn(-0.3, 0.1, 0.5),
        },
    ];
    let normal = DVec3::new(0.1, 1.0, -0.05).normalize();
    let side = |member: usize, p: DVec3| Side::Node {
        member,
        node: 0,
        local: at[member].rotation.conjugate() * (p - at[member].position),
    };
    let p = DVec3::new(0.05, 0.02, 0.03);
    let law = Law::Hertz(Hertz::new(1e7, 0.01));
    let mut c = Contact::new(
        side(0, p - normal * 1e-4),
        side(1, p),
        normal,
        0.0,
        law,
        0.4,
    );
    c.anchor = side(1, p + DVec3::new(0.004, -0.001, 0.003));
    c.lambda = 12.0;
    c.turning = match turning {
        2 => Turning::Frozen,
        m => Turning::Body {
            at: (m, 0),
            from: at[m].rotation,
        },
    };
    let mut contacts = Contacts::new(vec![c], Vec::new(), Vec::new(), (None, Vec::new()));
    contacts.smoothing = 1e-3;
    // (A step on from where the normal was found.)
    let by = [
        2e-4, -1e-4, 1e-4, 1e-3, 2e-3, -1e-3, 0.0, 1e-4, 0.0, -2e-3, 1e-3, 1e-3,
    ];
    (contacts, moved(&at, &by))
}

/// All the blocks the step's matrix takes from the contacts, put together.
fn blocks(c: &Contacts) -> [[f64; 12]; 12] {
    let mut all = [[0.0; 12]; 12];
    let mut add = |a: usize, b: usize, m6: &[[f64; 6]; 6]| {
        for (r, k) in (0..6).flat_map(|r| (0..6).map(move |k| (r, k))) {
            all[6 * a + r][6 * b + k] += m6[r][k];
            if a != b {
                all[6 * b + k][6 * a + r] += m6[r][k];
            }
        }
    };
    (0..2).for_each(|m| add(m, m, &c.rigid_stiffness(m)));
    for (a, b, m6) in c.rigid_coupling().iter().chain(c.bending()) {
        add(a.0, b.0, m6);
    }
    all
}

#[test]
fn the_gradient_is_the_energys_slope() {
    for turning in 0..3 {
        let (c, at) = pressed(turning);
        let g = gradient(&c, &at);
        let most = g.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
        assert!(most > 1.0, "nothing presses");
        for k in 0..12 {
            let energy = |e: f64| {
                let mut by = [0.0; 12];
                by[k] = e;
                with(&moved(&at, &by), |s| c.energy(s))
            };
            let slope = (energy(1e-7) - energy(-1e-7)) / 2e-7;
            assert!(
                (slope - g[k]).abs() < 1e-5 * most,
                "turning {turning}, along {k}: {slope} and {}",
                g[k]
            );
        }
    }
}

#[test]
fn the_blocks_are_the_gradients_slope() {
    for turning in 0..3 {
        let (mut c, at) = pressed(turning);
        let used = with(&at, |s| {
            c.relinearise(s);
            blocks(&c)
        });
        let mut true_ = [[0.0; 12]; 12];
        for k in 0..12 {
            let side = |e: f64| {
                let mut by = [0.0; 12];
                by[k] = e;
                gradient(&c, &moved(&at, &by))
            };
            let (up, down) = (side(1e-7), side(-1e-7));
            // (A turn after a turn: the slope's even part is the second derivative.)
            for r in 0..12 {
                let half = 0.5 * (up[r] - down[r]) / 2e-7;
                true_[r][k] += half;
                true_[k][r] += half;
            }
        }
        let most = true_.iter().flatten().fold(0.0, |m: f64, x| m.max(x.abs()));
        for (r, k) in (0..12).flat_map(|r| (0..12).map(move |k| (r, k))) {
            assert!(
                (true_[r][k] - used[r][k]).abs() < 1e-5 * most,
                "turning {turning}, at {r} {k}: {} and {}",
                true_[r][k],
                used[r][k]
            );
        }
    }
}

/// Edges nearly along each other keep their normal: the cross product of their directions would
/// swing with a turn far smaller than it.
#[test]
fn nearly_parallel_edges_keep_their_normal() {
    let from = (DQuat::IDENTITY, DQuat::IDENTITY);
    let edge = |a: f64| so3::exp(DVec3::Y * a) * DVec3::X;
    let turning = |a: f64| Turning::crossed((DVec3::X, edge(a)), from, DVec3::Y);
    assert_eq!(turning(0.02), Turning::Frozen);
    assert!(matches!(turning(0.5), Turning::Edges { .. }));
}
