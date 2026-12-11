//! A nail pulled out (`fastened.rs`, ADR-0033 amended in G2.11): it yields within the step at
//! its withdrawal capacity, draws out along its load–slip curve and lets go at a slip, not at a
//! force; what drawing it takes is booked as plastic work; and a board pulled at its end by a
//! blow is not torn off nail by nail. The cases and their numbers: `docs/validation/g2p-validation.md`.

use super::fastened::SLIDING;
use super::section::STEEL_S235;
use super::*;
use super::{NodeId, StructureBuilder, Support};

const DT: f64 = 1.0 / 60.0;

/// A 4 × 100 mm smooth nail through a 50 mm C24 board into a 50 mm C24 board, as
/// `creeer_building`'s law makes it (ADR-0033, G2.2: withdrawal 20·10⁻⁶·420²·4·50 = 706 N,
/// mode (f) 1,097 N plus the rope effect, K_ser 869 N/mm; bearing across the grain over
/// 50 × 50 mm, E₉₀ = E₀/30 of both boards in series over the 100 mm between their axes; the
/// boards' damping, C24's).
const NAIL: JointLaw = JointLaw {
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

/// Between the boards' axes (m).
const BETWEEN: f64 = 0.1;

/// A tick of the slow pull: the joint's pull (N), how far it has drawn (m), the work done on
/// the nail so far (J), the elastic energy it holds (J) and the plastic work booked (J).
struct Tick {
    pull: f64,
    drawn: f64,
    done: f64,
    held: f64,
    booked: f64,
}

/// The nail pulled by a stiff steel rod whose far end is drawn away at `rate` (m/s), as a
/// testing machine pulls: the joint's first node clamped, its other (1 kg, kept from turning)
/// between it and the rod. Each tick, and the tick it let go.
fn pulled(rate: f64, ticks: usize) -> (Vec<Tick>, Option<usize>) {
    let mut b = StructureBuilder::new();
    let a = b.node(DVec3::ZERO);
    let n = b.node(DVec3::Y * BETWEEN);
    let end = b.node(DVec3::Y * (BETWEEN + 1.0));
    b.support(a, Support::Clamped);
    b.support(
        n,
        Support::Custom {
            translation: DVec3::ONE,
            rotation: DVec3::ZERO,
        },
    );
    b.support(end, Support::Clamped);
    b.fasten(a, n, &NAIL);
    // An 8 mm steel rod, 1 m: 10.6 MN/m, stiffer than the joint, so its end leads the pull.
    b.beam(n, end, Section::solid_round(0.008), STEEL_S235);
    for node in [a, n] {
        b.mass(node, 1.0, DMat3::from_diagonal(DVec3::splat(1e-3)));
    }
    let mut s = b.build();
    s.gravity = DVec3::ZERO;
    let start = s.position[end];
    let mut solver = ImplicitSolver::new(&s, Scheme::Newmark, DT, 1);
    let (mut ticks_seen, mut done, mut was) = (Vec::new(), 0.0, s.position[n].y);
    for tick in 0..ticks {
        #[allow(clippy::cast_precision_loss)]
        let t = (tick + 1) as f64 * DT;
        s.position[end] = start + DVec3::Y * rate * t;
        solver.step(&mut s);
        let pull = s.carried()[0].along;
        // The work done on the nail: the pull each step settled at over the way its node went
        // in it (an implicit step's force; at the plunge past the peak the pull drops at the
        // step's start, not along it).
        let at = s.position[n].y;
        done += pull * (at - was);
        was = at;
        let joint = &s.elements[0];
        ticks_seen.push(Tick {
            pull,
            drawn: joint.plastic[0],
            done,
            held: 0.5 * pull * pull / NAIL.axial,
            booked: solver.plastic_work,
        });
        if joint.broken {
            return (ticks_seen, Some(tick));
        }
    }
    (ticks_seen, None)
}

/// Pulled at 2 mm/s (a testing machine's pace), the nail carries its tabled withdrawal at its
/// peak, slides on at its sliding friction as it draws, and is out at its last slip.
#[test]
fn a_nail_pulled_slowly_reaches_its_withdrawal_and_draws_out_along_its_curve() {
    let (ticks, out) = pulled(0.002, 1_500);
    let peak = ticks.iter().map(|t| t.pull).fold(0.0, f64::max);
    assert!(
        (peak / NAIL.withdrawal - 1.0).abs() < 0.01,
        "its peak {peak:.1} N, its withdrawal {} N",
        NAIL.withdrawal
    );
    // Along the sliding branch: at 5, 10 and 15 mm drawn.
    for drawn in [0.005, 0.010, 0.015] {
        let t = ticks
            .iter()
            .find(|t| t.drawn >= drawn)
            .expect("drawn so far");
        let law = SLIDING * NAIL.withdrawal * (1.0 - t.drawn / NAIL.slip_at_failure);
        assert!(
            (t.pull - law).abs() < 0.02 * NAIL.withdrawal,
            "drawn {:.4} m: {:.1} N, the curve {law:.1} N",
            t.drawn,
            t.pull
        );
    }
    let tick = out.expect("drawn out");
    let at = ticks[tick].drawn;
    assert!(
        (at / NAIL.slip_at_failure - 1.0).abs() < 0.01,
        "out at {at:.4} m drawn, its last slip {} m",
        NAIL.slip_at_failure
    );
}

/// Pulled slowly, the work done on the nail is what it holds, what it took drawing and what it
/// let go of as it slipped past its peak: the plastic work booked within 1 % of the work done
/// less the other two, and of the area under its curve (its sliding friction over the way it
/// drew). Past the peak the pull drops from R to a fifth of it at once: the nail's elastic
/// energy above that, R²/2k·(1 − 0.2²), goes, 0.2R·0.8R/k of it into drawing on and the rest,
/// 0.64·R²/2k, into the parts' motion (a stick–slip's jolt).
#[test]
fn the_work_of_drawing_a_nail_is_booked_as_plastic_work() {
    let (ticks, out) = pulled(0.002, 1_500);
    let last = &ticks[out.expect("drawn out") - 1];
    let r = NAIL.withdrawal;
    let jolt =
        (1.0 - SLIDING * SLIDING - 2.0 * SLIDING * (1.0 - SLIDING)) * r * r / (2.0 * NAIL.axial);
    let took = last.done - last.held - jolt;
    assert!(
        last.booked > 1.0 && (last.booked / took - 1.0).abs() < 0.01,
        "booked {:.4} J, the work done less what is held and the jolt {took:.4} J",
        last.booked
    );
    let (w, out) = (last.drawn, NAIL.slip_at_failure);
    let area = SLIDING * NAIL.withdrawal * (w - w * w / (2.0 * out));
    assert!(
        (last.booked / area - 1.0).abs() < 0.01,
        "booked {:.4} J, the curve's area {area:.4} J",
        last.booked
    );
}

/// A nail drawn 15 mm of its 20 mm and given a second nail at the same crossing: the fresh
/// nail is undrawn, so the joint holds its full withdrawal again (plus the old nail's
/// sliding share), and lets go only when the fresh nail too has drawn its 20 mm, 15 mm
/// further on. (As it was, the pair held a tenth of one nail's withdrawal and let go 5 mm
/// later: the fresh nail inherited the old nail's draw against the doubled withdrawal.)
#[test]
fn a_second_nail_at_a_drawn_joint_restores_its_hold() {
    let mut b = StructureBuilder::new();
    let a = b.node(DVec3::ZERO);
    let n = b.node(DVec3::Y * BETWEEN);
    let end = b.node(DVec3::Y * (BETWEEN + 1.0));
    b.support(a, Support::Clamped);
    b.support(
        n,
        Support::Custom {
            translation: DVec3::ONE,
            rotation: DVec3::ZERO,
        },
    );
    b.support(end, Support::Clamped);
    b.fasten(a, n, &NAIL);
    b.beam(n, end, Section::solid_round(0.008), STEEL_S235);
    for node in [a, n] {
        b.mass(node, 1.0, DMat3::from_diagonal(DVec3::splat(1e-3)));
    }
    let mut s = b.build();
    s.gravity = DVec3::ZERO;
    let start = s.position[end];
    let mut solver = ImplicitSolver::new(&s, Scheme::Newmark, DT, 1);
    let rate = 0.002;
    let mut tick = 0u64;
    // Pull slowly until the nail has drawn 15 mm.
    while s.elements[0].plastic[0] < 0.015 {
        tick += 1;
        #[allow(clippy::cast_precision_loss)]
        let t = tick as f64 * DT;
        s.position[end] = start + DVec3::Y * rate * t;
        solver.step(&mut s);
        assert!(!s.elements[0].broken, "out before it was refastened");
        assert!(tick < 3_000, "never drawn 15 mm");
    }
    // A second nail driven there: the law of two, the joint refastened where it stands.
    let two = JointLaw {
        axial: 2.0 * NAIL.axial,
        bearing: 2.0 * NAIL.bearing,
        withdrawal: 2.0 * NAIL.withdrawal,
        lateral: 2.0 * NAIL.lateral,
        lateral_yield: 2.0 * NAIL.lateral_yield,
        lateral_peak: 2.0 * NAIL.lateral_peak,
        twist: 2.0 * NAIL.twist,
        twist_yield: 2.0 * NAIL.twist_yield,
        ..NAIL
    };
    s.refasten(0, &two);
    solver.refactor(&s);
    // Keep pulling: the most it holds now, and whether it is out past the old last slip.
    let mut most = 0.0f64;
    let mut out_at: Option<f64> = None;
    let mut past_old_out = false;
    for _ in 0..3_000 {
        tick += 1;
        #[allow(clippy::cast_precision_loss)]
        let t = tick as f64 * DT;
        s.position[end] = start + DVec3::Y * rate * t;
        solver.step(&mut s);
        most = most.max(s.carried()[0].along);
        let drawn = s.elements[0].plastic[0];
        if drawn >= NAIL.slip_at_failure + 0.001 {
            past_old_out = true;
        }
        if s.elements[0].broken {
            out_at = Some(drawn);
            break;
        }
    }
    assert!(
        most > 0.8 * NAIL.withdrawal,
        "after the second nail it holds {most:.0} N, one nail's withdrawal {} N",
        NAIL.withdrawal
    );
    assert!(
        past_old_out,
        "still holding past the old nail's last slip {} m",
        NAIL.slip_at_failure
    );
    let out = out_at.expect("out at last, with the fresh nail drawn out too");
    assert!(
        (0.030..=0.045).contains(&out),
        "out at {out:.4} m drawn: the fresh nail's 20 mm past its driving at 15 mm"
    );
}

/// A 2 m C24 board, 150 × 50 mm laid flat, nailed at five crossings 0.5 m apart to stringers
/// held fast below (one nail each), its end pulled up by `force` (N) for three ticks (50 ms):
/// how many nails let go in each tick of the next second.
fn blown(force: f64) -> Vec<usize> {
    let wood = Material {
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
    };
    let mut b = StructureBuilder::new();
    let board: Vec<NodeId> = (0..5)
        .map(|i| b.node(DVec3::X * (0.5 * f64::from(i))))
        .collect();
    for pair in board.windows(2) {
        b.beam(pair[0], pair[1], Section::rectangle(0.05, 0.15), wood);
    }
    for (i, &node) in board.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let below = b.node(DVec3::new(0.5 * i as f64, -BETWEEN, 0.0));
        b.support(below, Support::Clamped);
        b.mass(below, 1.0, DMat3::from_diagonal(DVec3::splat(1e-3)));
        b.fasten(below, node, &NAIL);
    }
    let mut s = b.build();
    let mut solver = ImplicitSolver::new(&s, Scheme::Newmark, DT, 1);
    let joints: Vec<usize> = (0..s.elements.len())
        .filter(|&e| s.elements[e].is_joint())
        .collect();
    let (mut let_go, mut gone) = (Vec::new(), 0);
    for tick in 0..60 {
        s.load[board[0]] = if tick < 3 {
            DVec3::Y * force
        } else {
            DVec3::ZERO
        };
        solver.step(&mut s);
        let now = joints.iter().filter(|&&e| s.elements[e].broken).count();
        let_go.push(now - gone);
        gone = now;
    }
    let_go
}

/// Its end pulled up by 1 kN for 50 ms (a post rammed against it, held: 1.4 times what the end
/// nail holds), the board is not torn off nail by nail (as it was while a nail let go at once at
/// its capacity: all five, one a tick): the end nail draws first, not at once, and the two
/// farthest hold.
#[test]
fn a_board_pulled_by_a_blow_is_not_torn_off_nail_by_nail() {
    let let_go = blown(1_000.0);
    let first = let_go.iter().position(|&n| n > 0);
    let all: usize = let_go.iter().sum();
    assert!(
        first.is_none_or(|t| t > 0) && all <= 3,
        "nails let go tick by tick: {let_go:?}"
    );
}
