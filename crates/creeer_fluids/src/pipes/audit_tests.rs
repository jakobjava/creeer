//! The fluids audit's confirmed findings (docs/audits/audit-fluids.md) M2, M5 and m2:
//! a cut-off demand is dry, a link-free network steps, degenerate inputs are refused
//! or finite.

use super::friction::{colebrook, colebrook_slope};
use super::{FluidPresets, LinkKind, Liquid, Network, NodeKind};
use crate::aero::{Section, Shape, Surface};
use crate::atmosphere::Air;
use creeer_math::glam::{DMat3, DVec3};

const G: f64 = 9.806_65;
/// The shipped water preset, from `data/fluids/presets.ron`.
fn water() -> Liquid {
    FluidPresets::reference()
        .liquid("water_20c")
        .expect("the shipped water preset")
}

/// Air for the degenerate aero cases (sea-level values; viscosity overridden per case).
fn air_at(viscosity: f64) -> Air {
    Air {
        t: 288.15,
        p: 101_325.0,
        density: 1.225,
        viscosity,
        sound: 340.294,
        gamma: 1.4,
        cp: 1004.7,
    }
}

/// M2: a reservoir behind a shut valve, a junction drawing 0.002 m³/s: the junction is
/// dry and unmet (head at its elevation, no exported energy), not −2×10⁹ m. Second
/// case: a demand junction in a component with links but no reservoir or tank.
#[test]
fn a_cut_off_demand_is_unmet_not_a_billion_metres() {
    let mut net = Network::new(water(), G);
    let res = net.node(0.0, NodeKind::Reservoir, 5.0);
    let tap = net.node(0.0, NodeKind::Junction { demand: 0.002 }, 0.0);
    net.link(
        res,
        tap,
        LinkKind::Valve {
            diameter: 0.05,
            open: 0.2,
            opening: 0.0,
        },
    );
    assert!(net.step(1.0).converged);
    let head = net.nodes[tap].head;
    assert!(head.is_finite() && head > -1.0, "dry tap head {head} m");
    assert!(
        net.pressure(tap) > -1e-9,
        "dry tap pressure {}",
        net.pressure(tap)
    );
    let (_, _, exported, _) = net.ledger().totals();
    assert!(exported >= -1e-9, "exported {exported} J");
    assert!(net.ledger().relative_imbalance(net.stored()) < 1e-9);

    // No reservoir or tank anywhere, but an internal link: still dry, still finite.
    let mut net = Network::new(water(), G);
    let (a, b) = (
        net.node(0.0, NodeKind::Junction { demand: 0.0 }, 0.0),
        net.node(0.0, NodeKind::Junction { demand: 0.002 }, 0.0),
    );
    let pipe = net.link(
        a,
        b,
        LinkKind::Pipe {
            length: 20.0,
            diameter: 0.05,
            roughness: 1e-5,
            minor: 0.0,
            check: false,
        },
    );
    assert!(net.step(1.0).converged);
    for n in [a, b] {
        let head = net.nodes[n].head;
        assert!(head.is_finite() && head.abs() < 1.0, "dry head {head} m");
    }
    assert!(
        net.links[pipe].flow.abs() < 1e-12,
        "{}",
        net.links[pipe].flow
    );
    let (_, _, exported, _) = net.ledger().totals();
    assert!(exported >= -1e-9, "exported {exported} J");
    assert!(net.ledger().relative_imbalance(net.stored()) < 1e-9);
}

/// M5: a network with nodes but no links steps: a lone tank holds its level, a lone
/// demand junction (at its elevation) is dry and books nothing, and stepping by tick
/// agrees.
#[test]
fn a_link_free_network_steps() {
    let mut net = Network::new(water(), G);
    let tank = net.node(
        0.0,
        NodeKind::Tank {
            area: 2.0,
            floor: 0.0,
        },
        1.5,
    );
    assert!(net.step(1.0).converged);
    assert!(
        (net.nodes[tank].head - 1.5).abs() < 1e-12,
        "{}",
        net.nodes[tank].head
    );
    assert!(net.ledger().relative_imbalance(net.stored()) < 1e-9);

    let mut net = Network::new(water(), G);
    let tap = net.node(0.0, NodeKind::Junction { demand: 0.002 }, 0.0);
    assert!(net.step(1.0).converged);
    assert!(net.nodes[tap].head.abs() < 1e-12, "{}", net.nodes[tap].head);
    assert_eq!(net.ledger().totals(), (0.0, 0.0, 0.0, 0.0));
    assert!(net.ledger().relative_imbalance(net.stored()) < 1e-9);
    for _ in 0..3 {
        let (report, _) = net.tick(1.0 / 60.0).expect("a step every tick");
        assert!(report.converged);
    }
    assert!(net.nodes[tap].head.abs() < 1e-12);
}

/// m2 (measured four): zero gravity is refused at the boundary or never reports a
/// converged step with a non-finite flow; Colebrook at Re ≤ 0 is finite; a panel of
/// zero aspect gives a finite force; a sphere in zero-viscosity air keeps its
/// high-Reynolds drag instead of none.
#[test]
fn degenerate_fluid_inputs_are_refused_or_finite() {
    // Zero gravity.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut net = Network::new(water(), 0.0);
        let (a, b) = (
            net.node(0.0, NodeKind::Reservoir, 1.0),
            net.node(0.0, NodeKind::Reservoir, 0.0),
        );
        let pipe = net.link(
            a,
            b,
            LinkKind::Pipe {
                length: 10.0,
                diameter: 0.05,
                roughness: 1e-4,
                minor: 0.0,
                check: false,
            },
        );
        let report = net.step(1.0);
        (report.converged, net.links[pipe].flow)
    }));
    if let Ok((converged, flow)) = outcome {
        assert!(
            !converged || flow.is_finite(),
            "zero gravity: converged {converged} with flow {flow}"
        );
    }

    // Colebrook at non-positive Reynolds numbers.
    for re in [0.0, -5.0] {
        let (f, df) = colebrook_slope(re, 1e-4);
        assert!(
            f.is_finite() && f > 0.0 && df.is_finite(),
            "Re {re}: f {f}, df/dRe {df}"
        );
        assert!(colebrook(re, 1e-4).is_finite(), "Re {re}");
    }

    // A panel of zero aspect ratio.
    let panel = Surface {
        shape: Shape::Panel {
            area: 1.0,
            aspect: 0.0,
            efficiency: 0.9,
            section: Section::PLATE,
            normal: DVec3::Y,
            chord: DVec3::X,
        },
        offset: DVec3::ZERO,
    };
    let air = air_at(1.789e-5);
    let f = panel.force(DMat3::IDENTITY, DVec3::new(10.0, 0.0, 0.0), &air);
    assert!(
        f.to_array().iter().all(|x| x.is_finite()),
        "zero-aspect panel force {f}"
    );
    let (_, d) = panel.linearised(DMat3::IDENTITY, DVec3::new(10.0, 0.0, 0.0), &air);
    assert!(
        d.to_cols_array_2d().iter().flatten().all(|x| x.is_finite()),
        "zero-aspect panel damping {d:?}"
    );

    // A sphere in air of zero viscosity: Re is infinite, the drag is the finite
    // high-Reynolds one (≈0.25 at this Mach), not nought.
    let ball = Surface {
        shape: Shape::Sphere { diameter: 0.1 },
        offset: DVec3::ZERO,
    };
    let thin = air_at(0.0);
    let f = ball.force(DMat3::IDENTITY, DVec3::new(10.0, 0.0, 0.0), &thin);
    assert!(f.to_array().iter().all(|x| x.is_finite()), "{f}");
    assert!(
        f.length() > 0.01,
        "zero-viscosity sphere drag {}",
        f.length()
    );
}
