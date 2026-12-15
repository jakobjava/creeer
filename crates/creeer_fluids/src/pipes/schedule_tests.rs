//! Each network's own rate: a small one steps every tick, a 5,000-pipe meshed grid picks a
//! slower rate that keeps it within its budget; the choice is the structure's alone.

use super::schedule::{BUDGET_NS, RATES, WORST_ITERATIONS};
use super::{FluidPresets, LinkKind, Liquid, Network, NodeKind};

const G: f64 = 9.80665;
const DT: f64 = 1.0 / 60.0;

/// The shipped water preset, from `data/fluids/presets.ron`.
fn water() -> Liquid {
    FluidPresets::reference()
        .liquid("water_20c")
        .expect("the shipped water preset")
}

fn pipe(length: f64, diameter: f64) -> LinkKind {
    LinkKind::Pipe {
        length,
        diameter,
        roughness: 1e-4,
        minor: 0.5,
        check: false,
    }
}

/// A house's water: the mains, a pump up to a roof tank, twenty taps on a branching line.
fn house() -> Network {
    let mut net = Network::new(water(), G);
    let mains = net.node(0.0, NodeKind::Reservoir, 30.0);
    let tank = net.node(
        12.0,
        NodeKind::Tank {
            area: 1.0,
            floor: 12.0,
        },
        12.5,
    );
    let pump = LinkKind::Pump {
        shutoff: 25.0,
        resistance: 4e4,
        speed: 1.0,
        best_flow: 0.002,
        best_efficiency: 0.6,
    };
    net.link(mains, tank, pump);
    let mut last = tank;
    for k in 0..20 {
        let tap = net.node(
            10.0 - f64::from(k % 5),
            NodeKind::Junction { demand: 5e-5 },
            0.0,
        );
        net.link(if k % 4 == 0 { tank } else { last }, tap, pipe(3.0, 0.02));
        last = tap;
    }
    net
}

/// A town's mains: a 50 × 50 grid of junctions, 4,900 pipes, fed by two pumped reservoirs and
/// a tank (as the fluids bench has it).
pub(super) fn town() -> Network {
    let mut net = Network::new(water(), G);
    let n = 50;
    let junctions: Vec<usize> = (0..n * n)
        .map(|k| {
            net.node(
                f64::from(u8::try_from(k % 7).expect("small")) * 2.0,
                NodeKind::Junction { demand: 2e-4 },
                30.0,
            )
        })
        .collect();
    for i in 0..n {
        for j in 0..n {
            let k = i * n + j;
            if j + 1 < n {
                net.link(junctions[k], junctions[k + 1], pipe(120.0, 0.15));
            }
            if i + 1 < n {
                net.link(junctions[k], junctions[k + n], pipe(120.0, 0.15));
            }
        }
    }
    let pump = LinkKind::Pump {
        shutoff: 60.0,
        resistance: 400.0,
        speed: 1.0,
        best_flow: 0.3,
        best_efficiency: 0.8,
    };
    for corner in [0, n * n - 1] {
        let lake = net.node(0.0, NodeKind::Reservoir, 0.0);
        net.link(lake, junctions[corner], pump);
    }
    let tank = net.node(
        40.0,
        NodeKind::Tank {
            area: 400.0,
            floor: 40.0,
        },
        45.0,
    );
    net.link(tank, junctions[n * n / 2 + n / 2], pipe(200.0, 0.4));
    net
}

/// A house's 21 links at their worst step (19 Newton iterations ≈ 39 µs on the
/// minimum-spec CPU, against a 10 µs least share) pick the slowest rate: costed at
/// a typical step's two iterations it would step every tick and spend the headroom
/// silently on the first pump restart or tap slam.
#[test]
fn a_small_network_is_costed_at_its_worst_step() {
    let mut net = house();
    let every = net.ticks_per_step();
    let (cost, share) = (net.estimated_cost(), net.budget_share());
    assert_eq!(every, 6, "cost {cost} ns, share {share} ns");
    assert!(cost > share && cost / f64::from(every) <= share);
    let ended: Vec<bool> = (0..2 * every).map(|_| net.tick(DT).is_some()).collect();
    for (k, &s) in ended.iter().enumerate() {
        assert_eq!(s, k > 0 && k % every as usize == 0, "tick {k}");
    }
}

/// The 4,900-pipe grid's worst step (19 iterations ≈ 15 ms on the minimum-spec CPU)
/// fits its share at no offered rate, so it picks the slowest (10 Hz, the rates'
/// fallback) and steps on every sixth tick by that interval: each step begins on one
/// of them and ends on the next (its outcome taken there, the end of its interval),
/// running beside the ticks between. Its typical step (≈2 iterations, 1.6 ms here)
/// would fit at 20 Hz — the estimate no longer pretends the worst is the typical.
#[test]
fn a_large_meshed_grid_picks_a_slower_rate_within_its_budget() {
    let mut net = town();
    let every = net.ticks_per_step();
    let (cost, share) = (net.estimated_cost(), net.budget_share());
    assert!(every > 1 && RATES.contains(&every), "every {every} ticks");
    assert!(
        cost > share,
        "too costly for every tick: {cost} ns against {share} ns"
    );
    assert!(
        cost / f64::from(every) > share && share <= BUDGET_NS,
        "{cost} ns every {every} ticks, share {share} ns: worst step fits no rate"
    );
    let ended: Vec<bool> = (0..3 * every).map(|_| net.tick(DT).is_some()).collect();
    for (k, &s) in ended.iter().enumerate() {
        assert_eq!(s, k > 0 && k % every as usize == 0, "tick {k}");
    }
}

/// A step run beside the ticks finds what the same step run at once finds, bit for bit, and
/// books the same joules.
#[test]
fn a_step_beside_the_ticks_is_the_step_itself() {
    let (mut beside, mut at_once) = (town(), town());
    let every = beside.ticks_per_step();
    let h = DT * f64::from(every);
    for _ in 0..2 {
        at_once.step(h);
    }
    for _ in 0..=2 * every {
        beside.tick(DT);
    }
    for (a, b) in beside.nodes.iter().zip(&at_once.nodes) {
        assert_eq!(a.head.to_bits(), b.head.to_bits());
    }
    for (a, b) in beside.links.iter().zip(&at_once.links) {
        assert_eq!(a.flow.to_bits(), b.flow.to_bits());
    }
    assert_eq!(beside.ledger().totals(), at_once.ledger().totals());
}

/// The rate is the structure's: the same network built again picks the same; a link added
/// has it worked out again.
#[test]
fn the_rate_is_the_structures_alone() {
    let (mut a, mut b) = (town(), town());
    assert_eq!(a.ticks_per_step(), b.ticks_per_step());
    assert_eq!(a.estimated_cost().to_bits(), b.estimated_cost().to_bits());
    let mut small = house();
    let mut small_again = house();
    assert_eq!(small.ticks_per_step(), small_again.ticks_per_step());
    let (x, y) = (small.links[1].b, small.links[2].b);
    let before = small.estimated_cost();
    small.link(x, y, pipe(2.0, 0.02));
    assert!(small.solver.is_none(), "a new link starts the solver again");
    assert!(small.estimated_cost() > before);
}

/// m8 (pin): the house network under a swinging demand, a pump stopped and restarted
/// and a tap slammed: no step's Newton iterations exceed the worst count the schedule
/// estimate is built on. (The audit's dry-cut schedule-share timing test has no
/// timing harness in the suite — `calibrate` below is ignored and print-only — so
/// the count is pinned here and the estimate corrected to it.)
#[test]
fn newton_iterations_stay_inside_the_estimated_worst_case() {
    let mut net = house();
    let mut worst = 0usize;
    for t in 0..600 {
        let swing =
            1.0 + 0.5 * creeer_math::det::sin(f64::from(t) * 0.1 * std::f64::consts::TAU / 60.0);
        for node in &mut net.nodes {
            if let NodeKind::Junction { demand } = &mut node.kind {
                *demand = 5e-5 * swing;
            }
        }
        if t == 200
            && let LinkKind::Pump { speed, .. } = &mut net.links[0].kind
        {
            *speed = 0.0;
        }
        if t == 300 {
            if let LinkKind::Pump { speed, .. } = &mut net.links[0].kind {
                *speed = 1.0;
            }
            if let NodeKind::Junction { demand } = &mut net.nodes[3].kind {
                *demand = 0.01;
            }
        }
        if t == 400
            && let NodeKind::Junction { demand } = &mut net.nodes[3].kind
        {
            *demand = 5e-5;
        }
        let report = net.step(0.1);
        worst = worst.max(report.iterations);
        assert!(report.converged, "step {t} did not converge");
    }
    eprintln!("worst Newton iterations over the swing: {worst}");
    assert_eq!(WORST_ITERATIONS, 19.0, "the measured worst this pin found");
    assert!(
        worst <= 19,
        "worst {worst} iterations past the estimated worst case {WORST_ITERATIONS}"
    );
}

#[test]
#[ignore = "slow: calibration: prints measured step times against the structure's counts"]
fn calibrate() {
    for (name, mut net) in [("house", house()), ("town", town())] {
        let mut tracer = net.tracer(&[0.0, 288.0]);
        let mut solver = net
            .solver
            .take()
            .unwrap_or_else(|| super::liquid::Solver::new(&net));
        let (nnz, flops) = solver.pattern_size(&net);
        net.solver = Some(solver);
        for _ in 0..20 {
            net.step(0.1);
            net.carry(&mut tracer, 0.1);
        }
        let ticks = if name == "house" { 2000 } else { 50 };
        let (mut steps, mut carry, mut iterations) = (0.0, 0.0, 0usize);
        for t in 0..ticks {
            let swing = 1.0
                + 0.5 * creeer_math::det::sin(f64::from(t) * 0.1 * std::f64::consts::TAU / 600.0);
            for node in &mut net.nodes {
                if let NodeKind::Junction { demand } = &mut node.kind {
                    *demand = 2e-4 * swing;
                }
            }
            let s = std::time::Instant::now();
            let r = net.step(0.1);
            steps += s.elapsed().as_secs_f64();
            iterations += r.iterations;
            let s = std::time::Instant::now();
            net.carry(&mut tracer, 0.1);
            carry += s.elapsed().as_secs_f64();
        }
        let n = f64::from(ticks);
        eprintln!(
            "{name}: links {} nnz {nnz} flops {flops}: step {:.1} us, carry {:.1} us, {} iterations",
            net.links.len(),
            steps / n * 1e6,
            carry / n * 1e6,
            iterations
        );
    }
}
