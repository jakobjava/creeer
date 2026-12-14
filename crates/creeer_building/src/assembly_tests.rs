//! Parts fastened into one structure: their mass, their motion and their joints as built.

use crate::assembly::{Fastening, LONGEST, Motion, Part, Profile, assemble};
use creeer_math::glam::DVec3;
use creeer_physics::structure::section::STEEL_S235;
use creeer_physics::structure::{JointLaw, Material, Support, statics};

/// Spruce timber along the grain (C24's: EN 338).
pub(crate) fn spruce() -> Material {
    Material {
        youngs_modulus: 11.0e9,
        shear_modulus: 0.69e9,
        density: 420.0,
        yield_strength: 24.0e6,
        ultimate_strength: 24.0e6,
        elongation: 0.0,
        hardening_start: 0.0,
        uniform_elongation: 0.0,
        damping: 6.4e-5,
        ..STEEL_S235
    }
}

const NAILED: JointLaw = JointLaw {
    axial: 5.0e6,
    bearing: 20.0e3,
    withdrawal: 600.0,
    lateral: 7.0e5,
    lateral_yield: 1000.0,
    lateral_peak: 1300.0,
    slip_at_peak: 0.008,
    slip_at_failure: 0.015,
    twist: 50.0,
    twist_yield: 2.0,
    interaction: 1.0,
    damping: 0.002,
};

/// A 3 m beam along x (a 75 × 150 mm board), and a 2 m post hanging down beside its middle
/// (in z, a 100 mm log), nailed where they cross.
fn tee(motions: [Motion; 2]) -> (Vec<Part>, Vec<Fastening>) {
    let beam = Part {
        start: DVec3::new(-1.5, 0.0, 0.0),
        end: DVec3::new(1.5, 0.0, 0.0),
        up: DVec3::Y,
        profile: Profile::Board {
            width: 0.15,
            depth: 0.075,
        },
        material: spruce(),
        motion: motions[0],
    };
    let between = 0.5 * 0.075 + 0.05;
    let post = Part {
        start: DVec3::new(0.0, 0.0, between),
        end: DVec3::new(0.0, -2.0, between),
        up: DVec3::X,
        profile: Profile::Round {
            start: 0.1,
            end: 0.1,
        },
        material: spruce(),
        motion: motions[1],
    };
    let nailed = Fastening {
        a: 0,
        b: 1,
        on_a: 1.5,
        on_b: 0.0,
        law: NAILED,
    };
    (vec![beam, post], vec![nailed])
}

#[test]
fn an_assembly_weighs_its_parts_and_splits_them_into_members() {
    let (parts, fastenings) = tee([Motion::default(); 2]);
    let built = assemble(&parts, &fastenings).expect("builds");
    let s = &built.structure;
    let board = 420.0 * 3.0 * 0.15 * 0.075;
    let log = 420.0 * 2.0 * std::f64::consts::PI * 0.05 * 0.05;
    assert!(
        (s.total_mass() / (board + log) - 1.0).abs() < 1e-12,
        "{}",
        s.total_mass()
    );
    // The beam at its ends, its joint and every metre (4 elements), the post in 2, and one
    // joint between them.
    assert_eq!(built.nodes[0].len(), 5);
    assert_eq!(built.nodes[1].len(), 3);
    assert_eq!(s.element_count(), 4 + 2 + 1);
    let longest = (built.nodes.iter().flat_map(|n| n.windows(2)))
        .map(|w| w[1].0 - w[0].0)
        .fold(0.0, f64::max);
    assert!(longest <= LONGEST + 1e-12);
    // Every element's two halves collide on its nodes.
    assert_eq!(built.shapes.len(), 2 * 6);
}

/// Built from parts moving and turning, the structure moves on as they did: the same
/// momentum, each node with its part's rigid motion.
#[test]
fn an_assembly_keeps_its_parts_momentum() {
    let beam = Motion {
        centre: DVec3::ZERO,
        velocity: DVec3::new(0.3, -0.1, 0.0),
        spin: DVec3::new(0.0, 0.2, 0.1),
    };
    let post = Motion {
        centre: DVec3::new(0.0, -1.0, 0.0875),
        velocity: DVec3::new(-0.2, 0.0, 0.4),
        spin: DVec3::new(0.5, 0.0, 0.0),
    };
    let (parts, fastenings) = tee([beam, post]);
    let built = assemble(&parts, &fastenings).expect("builds");
    let s = &built.structure;
    let momentum: DVec3 = (s.masses().iter().zip(&s.velocity))
        .map(|(m, v)| *v * *m)
        .sum();
    // Each part's momentum is its mass at its middle's velocity (its density uniform).
    let expected: DVec3 = parts
        .iter()
        .map(|p| {
            let mass = parts_mass(p);
            p.motion.at(0.5 * (p.start + p.end)) * mass
        })
        .sum();
    assert!(
        (momentum - expected).length() < 1e-12,
        "{momentum} against {expected}"
    );
}

fn parts_mass(p: &Part) -> f64 {
    let length = (p.end - p.start).length();
    match p.profile {
        Profile::Board { width, depth } => p.material.density * length * width * depth,
        Profile::Round { start, .. } => {
            p.material.density * length * std::f64::consts::PI * 0.25 * start * start
        }
    }
}

/// The beam clamped at both ends, 500 N on the post's foot: the post's top slips past the
/// beam's middle by F/K, the nails' slip modulus.
#[test]
fn a_fastened_joint_slips_as_its_law_says() {
    let (parts, fastenings) = tee([Motion::default(); 2]);
    let mut built = assemble(&parts, &fastenings).expect("builds");
    let (beam, post) = (&built.nodes[0], &built.nodes[1]);
    let (left, right, middle) = (beam[0].1, beam[beam.len() - 1].1, beam[2].1);
    let (top, foot) = (post[0].1, post[post.len() - 1].1);
    let s = &mut built.structure;
    s.set_support(left, Support::Clamped);
    s.set_support(right, Support::Clamped);
    s.gravity = DVec3::ZERO;
    s.load[foot] = DVec3::NEG_Y * 500.0;
    let (d, r) = statics::linear(s).expect("held");
    // The post hangs beside the beam's axis, so the load twists the beam and the post's top
    // swings with it: its slip is what is left past the beam node's own turn.
    let arm = s.position[top] - s.position[middle];
    let slip = (d[top] - d[middle] - r[middle].cross(arm)).y;
    let expected = -500.0 / NAILED.lateral;
    // Measured 3 % over F/K: the post turns against the beam under the twist, and the joint's
    // equivalent member bends a little with it (Φ = 100, ADR-0033's limits).
    assert!(
        (slip / expected - 1.0).abs() < 0.04,
        "slip {slip} m, F/K {expected} m"
    );
}

#[test]
fn a_fastening_off_its_part_is_refused() {
    let (parts, mut fastenings) = tee([Motion::default(); 2]);
    fastenings[0].on_a = 3.5;
    assert!(assemble(&parts, &fastenings).is_err());
}

/// Two poles assembled apart, the second taken into the first, a node put into each where
/// they cross and a nailed joint between: it steps under gravity, held at one pole's ends.
#[test]
fn poles_joined_after_assembly_step() {
    use creeer_physics::structure::{ImplicitSolver, Scheme};
    let pole = |start: DVec3, end: DVec3| Part {
        start,
        end,
        up: DVec3::Y,
        profile: Profile::Round {
            start: 0.05,
            end: 0.05,
        },
        material: Material {
            density: 800.0,
            ..spruce()
        },
        motion: Motion::default(),
    };
    let a = pole(DVec3::new(-0.8, 0.05, 0.0), DVec3::new(0.8, 0.05, 0.0));
    let b = pole(DVec3::new(0.1, 0.0, -0.8), DVec3::new(0.1, 0.0, 0.8));
    let mut s = assemble(&[a], &[]).expect("a").structure;
    let other = assemble(&[b], &[]).expect("b").structure;
    let first = s.element_count();
    let offset = s.append(&other);
    let na = s.insert_node(0, 0.5625);
    let _ = offset;
    let nb = s.insert_node(first, 0.5);
    let law = JointLaw {
        axial: 1.5e7,
        bearing: 4500.0,
        withdrawal: 700.0,
        lateral: 9.6e5,
        lateral_yield: 1000.0,
        lateral_peak: 1160.0,
        slip_at_peak: 0.01,
        slip_at_failure: 0.02,
        twist: 15.0,
        twist_yield: 4.0,
        interaction: 1.0,
        damping: 0.01,
    };
    s.join(na, nb, &law);
    s.set_support(0, Support::Pinned);
    let mut solver = ImplicitSolver::new(&s, Scheme::Newmark, 1.0 / 60.0, 1);
    for _ in 0..30 {
        solver.step(&mut s);
    }
    assert!(s.position.iter().all(|p| p.is_finite()));
}

/// Two poles nailed, the nail pulled: the structure falls apart into two bodies, mass and
/// momentum kept, each with its own shapes.
#[test]
fn a_structure_whose_joint_is_pulled_falls_apart_into_bodies() {
    use creeer_physics::world::shape::StaticShape;
    use creeer_physics::world::{Body, World};
    let (parts, fastenings) = tee([
        Motion {
            velocity: DVec3::new(0.2, 0.0, 0.0),
            ..Motion::default()
        },
        Motion::default(),
    ]);
    let built = assemble(&parts, &fastenings).expect("builds");
    let mut w = World::new(1.0 / 60.0);
    w.statics.push(StaticShape::Plane {
        normal: DVec3::Y,
        offset: -5.0,
    });
    let mut body = Body::structure(built.structure, 1.0 / 60.0);
    body.shapes = built.shapes;
    let shapes = body.shapes.len();
    w.add(body);
    let s = &w.bodies[0].structure;
    let (mass, momentum) = (s.total_mass(), w.momentum());
    let joint = (0..s.element_count())
        .find(|&e| s.member(e).is_none())
        .expect("a joint");
    w.bodies[0].structure.sever(joint);
    let apart = w.fall_apart();
    assert_eq!(apart.len(), 1);
    assert_eq!(w.bodies.len(), 2);
    let total: f64 = w.bodies.iter().map(|b| b.structure.total_mass()).sum();
    assert!((total / mass - 1.0).abs() < 1e-12);
    assert!((w.momentum() - momentum).length() < 1e-12);
    assert_eq!(
        w.bodies.iter().map(|b| b.shapes.len()).sum::<usize>(),
        shapes
    );
    for _ in 0..30 {
        w.step();
    }
    assert!(
        w.bodies
            .iter()
            .all(|b| b.structure.position.iter().all(|p| p.is_finite()))
    );
}

/// A beam sawn through a quarter along its first element (0.25 m of the 2 m part):
/// each piece collides only with its own wood (its hull ends at the cut face, the other
/// piece's begins there), not to the element's old midpoint.
#[test]
fn a_cut_piece_collides_only_with_its_own_wood() {
    use creeer_physics::world::shape::Shape;
    use creeer_physics::world::{Body, World};
    let part = Part {
        start: DVec3::ZERO,
        end: DVec3::X * 2.0,
        up: DVec3::Y,
        profile: Profile::Board {
            width: 0.15,
            depth: 0.075,
        },
        material: spruce(),
        motion: Motion::default(),
    };
    let built = assemble(std::slice::from_ref(&part), &[]).expect("builds");
    let mut w = World::new(1.0 / 60.0);
    let mut body = Body::structure(built.structure, 1.0 / 60.0);
    body.shapes = built.shapes;
    w.add(body);
    w.bodies[0].structure.cut_at(0, 0.25);
    let apart = w.fall_apart();
    assert_eq!(apart.len(), 1, "cut through: {apart:?}");
    assert_eq!(w.bodies.len(), 2, "two pieces");
    // The wood each piece's hulls reach along x (their nodes stand unturned, as built).
    let reach = |b: &Body| {
        let s = &b.structure;
        let mut xs = Vec::new();
        for (node, shape) in &b.shapes {
            if let Shape::Hull(hull) = shape {
                xs.extend(
                    hull.vertices()
                        .iter()
                        .map(|v| (s.position[*node] + s.orientation[*node] * *v).x),
                );
            }
        }
        let lo = xs.iter().fold(f64::INFINITY, |a, &x| a.min(x));
        let hi = xs.iter().fold(f64::NEG_INFINITY, |a, &x| a.max(x));
        (lo, hi)
    };
    let (lo_a, hi_a) = reach(&w.bodies[0]);
    let (lo_b, hi_b) = reach(&w.bodies[1]);
    assert!(
        (hi_a - 0.25).abs() < 1e-6,
        "the first piece reaches to its cut face at 0.25 m, not {hi_a} m"
    );
    assert!(
        (lo_b - 0.25).abs() < 1e-6,
        "the second piece begins at the cut face at 0.25 m, not {lo_b} m"
    );
    assert!((lo_a - 0.0).abs() < 1e-6 && (hi_b - 2.0).abs() < 1e-6);
}

/// The same cut in a frame, in the beam element ending at its nailed joint: the cut
/// member's own hulls are the ones clipped at its end nodes (where the next beam element
/// and the joint also stand), and both pieces meet at the cut face.
#[test]
fn a_frame_member_cut_before_its_joint_clips_its_own_hull() {
    use creeer_physics::world::shape::Shape;
    use creeer_physics::world::{Body, World};
    let (parts, fastenings) = tee([Motion::default(); 2]);
    let built = assemble(&parts, &fastenings).expect("builds");
    let mut w = World::new(1.0 / 60.0);
    let mut body = Body::structure(built.structure, 1.0 / 60.0);
    body.shapes = built.shapes;
    w.add(body);
    // The beam element ending at the joint (x from −0.75 m to the joint at 0, z = 0: the
    // beam's stations are its joint and every metre from its ends).
    let e = {
        let s = &w.bodies[0].structure;
        (0..s.element_count())
            .find(|&e| {
                s.member(e).is_some_and(|(a, b, _)| {
                    (s.position[a].x + 0.75).abs() < 1e-12
                        && s.position[b].x.abs() < 1e-12
                        && s.position[a].z.abs() < 1e-12
                })
            })
            .expect("the beam element before the joint")
    };
    w.bodies[0].structure.cut_at(e, 0.25);
    let apart = w.fall_apart();
    assert_eq!(apart.len(), 1, "cut through: {apart:?}");
    assert_eq!(w.bodies.len(), 2, "the cut-off end and the frame");
    let reach_x = |b: &Body| {
        let s = &b.structure;
        let mut xs = Vec::new();
        for (node, shape) in &b.shapes {
            if let Shape::Hull(hull) = shape {
                xs.extend(
                    hull.vertices()
                        .iter()
                        .map(|v| (s.position[*node] + s.orientation[*node] * *v).x),
                );
            }
        }
        (
            xs.iter().fold(f64::INFINITY, |a, &x| a.min(x)),
            xs.iter().fold(f64::NEG_INFINITY, |a, &x| a.max(x)),
        )
    };
    let (_, hi_a) = reach_x(&w.bodies[0]);
    let (lo_b, _) = reach_x(&w.bodies[1]);
    // The cut face stands at −0.75 + 0.25·0.75 = −0.5625 m.
    assert!(
        (hi_a + 0.5625).abs() < 1e-6,
        "the cut-off end reaches its cut face at −0.5625 m, not {hi_a} m"
    );
    assert!(
        (lo_b + 0.5625).abs() < 1e-6,
        "the frame begins at the cut face at −0.5625 m, not {lo_b} m"
    );
}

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
