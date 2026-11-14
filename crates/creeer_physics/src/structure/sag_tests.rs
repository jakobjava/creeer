//! A member made where it lies starts in its sag (`statics::settle`, G2.11): a plank laid
//! across two supports is already bent under its weight, and does not fall into its bend and
//! ring when it becomes a member.

use super::section::STEEL_S235;
use super::*;

const DT: f64 = 1.0 / 60.0;
/// A spruce board's span (m), its elements, and its section (m): laid flat, 200 × 50 mm.
const SPAN: f64 = 4.0;
const ELEMENTS: usize = 8;
const WIDTH: f64 = 0.2;
const THICK: f64 = 0.05;

/// Spruce along the grain (C24, EN 338) at wood's own damping (ADR-0005, G2.11).
fn spruce() -> Material {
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

/// The board along x, straight, as a rigid item lies; its middle node.
fn board() -> (Structure, NodeId) {
    let mut b = StructureBuilder::new();
    #[allow(clippy::cast_precision_loss)]
    let nodes: Vec<NodeId> = (0..=ELEMENTS)
        .map(|i| b.node(DVec3::X * (SPAN * i as f64 / ELEMENTS as f64)))
        .collect();
    // Laid flat: its 50 mm along the vertical.
    let section = Section::rectangle(THICK, WIDTH);
    for pair in nodes.windows(2) {
        b.beam(pair[0], pair[1], section, spruce());
    }
    (b.build(), nodes[ELEMENTS / 2])
}

/// Euler–Bernoulli: a simply supported beam's middle under its own weight, 5wL⁴/(384EI).
fn sag() -> f64 {
    let w = 420.0 * WIDTH * THICK * 9.81;
    let i = WIDTH * THICK.powi(3) / 12.0;
    5.0 * w * SPAN.powi(4) / (384.0 * 11.0e9 * i)
}

#[test]
fn a_board_held_at_its_ends_settles_into_its_sag_its_motion_kept() {
    let (mut s, middle) = board();
    let speed = DVec3::new(0.3, 0.0, 0.1);
    for v in &mut s.velocity {
        *v = speed;
    }
    let ends = [0, ELEMENTS];
    let moved = statics::settle(&mut s, &ends, 0.1 * SPAN).expect("settled");
    let down = -s.position[middle].y;
    // Its weight lumped at its nodes: 1.25 % less at the middle than spread evenly, with 8
    // elements (Σ P·a(3L² − 4a²)/48EI over the nodes against 5wL⁴/384EI).
    assert!(
        (down / (0.9875 * sag()) - 1.0).abs() < 0.005 && (moved - down).abs() < 1e-6,
        "sag {:.3} mm against {:.3} mm",
        down * 1e3,
        0.9875 * sag() * 1e3
    );
    assert!(
        ends.iter().all(|&n| s.position[n].y == 0.0),
        "its ends where they lay"
    );
    assert!(s.velocity.iter().all(|v| *v == speed), "its motion kept");
    assert!(!s.is_anchored(), "held only while it settled");
}

/// Laid across two supports as a straight member, the board falls into its sag and rings
/// about it; settled first, it stays.
#[test]
fn a_settled_board_does_not_ring() {
    let ringing = |settled: bool| {
        let (mut s, middle) = board();
        let ends = [0, ELEMENTS];
        if settled {
            statics::settle(&mut s, &ends, 0.1 * SPAN).expect("settled");
        }
        let start = s.position[middle].y;
        // On a pin and a roller, as a board lies across two supports (pinned at both its ends,
        // its sag would pull them together, a cable's stiffening).
        s.set_support(ends[0], Support::Pinned);
        let roller = Support::Custom {
            translation: DVec3::X,
            rotation: DVec3::ONE,
        };
        s.set_support(ends[1], roller);
        let mut solver = ImplicitSolver::new(&s, Scheme::Newmark, DT, 1);
        let mut most: f64 = 0.0;
        let mut work = 0;
        for _ in 0..60 {
            solver.step(&mut s);
            work += solver.last_iterations;
            most = most.max((s.position[middle].y - start).abs());
        }
        (most, work)
    };
    // Measured: straight, 11.7 mm at most and 226 Newton iterations over the second; settled,
    // under a nanometre and one iteration a step.
    let (straight, straight_work) = ringing(false);
    let (settled, settled_work) = ringing(true);
    assert!(
        straight > 1.9 * sag(),
        "a straight board falls into its sag and past it: {:.3} mm",
        straight * 1e3
    );
    assert!(
        settled < 1e-6 * sag(),
        "settled, it moves {:.6} mm (its sag {:.3} mm)",
        settled * 1e3,
        sag() * 1e3
    );
    assert!(
        settled_work == 60 && straight_work > 3 * settled_work,
        "Newton iterations over a second: settled {settled_work}, straight {straight_work}"
    );
}

/// Held at one node, or too little to stand as it lies, it is left as it was.
#[test]
fn a_board_held_too_little_is_left_straight() {
    let (mut s, middle) = board();
    let before = s.position.clone();
    assert_eq!(statics::settle(&mut s, &[0, 0], 0.1 * SPAN), None);
    assert_eq!(s.position, before);
    // Held at two neighbouring nodes, the rest of it hangs 3.5 m out: 4 cm down at its end.
    assert_eq!(statics::settle(&mut s, &[0, 1], 0.01), None);
    assert_eq!(s.position, before);
    assert_eq!(s.position[middle].y, 0.0);
}
