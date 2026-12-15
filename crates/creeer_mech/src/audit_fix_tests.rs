//! Audit m7 + m2 (`docs/audits/audit-mech.md`): degenerate drivetrain parameters are
//! refused at construction instead of creating inf or energy, and a grip restored in a
//! state its element kind can never reach is reset instead of disabling the element.

use crate::dense::cholesky;
use crate::drivetrain::{Drivetrain, Element, Grip, HOUSING, Node};
use creeer_math::glam::DVec3;
use std::panic::{AssertUnwindSafe, catch_unwind};

fn gear(d: &mut Drivetrain, a: Node, b: Node, ratio: f64, eff: f64, backlash: f64) -> usize {
    d.add(Element::Gear {
        a,
        b,
        ratio,
        efficiency: eff,
        backlash,
    })
}
fn belt(d: &mut Drivetrain, a: Node, b: Node, ratio: f64, eff: f64, cap: f64) -> usize {
    d.add(Element::Belt {
        a,
        b,
        ratio,
        efficiency: eff,
        capacity: cap,
    })
}
fn clutch(d: &mut Drivetrain, a: Node, b: Node, cap: f64) -> usize {
    d.add(Element::Clutch {
        a,
        b,
        capacity: cap,
    })
}
fn bearing(d: &mut Drivetrain, a: Node, viscous: f64, coulomb: f64) -> usize {
    d.add(Element::Bearing {
        a,
        viscous,
        coulomb,
    })
}
fn shaft(d: &mut Drivetrain, a: Node, b: Node, stiffness: f64, damping: f64) -> usize {
    d.add(Element::Shaft {
        a,
        b,
        stiffness,
        damping,
    })
}
fn planetary(d: &mut Drivetrain, sun: Node, ring: Node, carrier: Node, t: f64, eff: f64) -> usize {
    d.add(Element::Planetary {
        sun,
        ring,
        carrier,
        teeth: t,
        efficiency: eff,
    })
}

/// Runs `make` on a fresh three-part drivetrain; records `label value` if it was accepted.
fn refused<R, F>(bad: &mut Vec<String>, label: &str, value: f64, make: F)
where
    F: FnOnce(&mut Drivetrain, Node, Node, Node) -> R,
{
    let mut d = Drivetrain::new();
    let a = d.part(0.1, DVec3::Z);
    let b = d.part(0.2, DVec3::Z);
    let c = d.part(0.3, DVec3::Z);
    if catch_unwind(AssertUnwindSafe(|| make(&mut d, a, b, c))).is_ok() {
        bad.push(format!("{label} {value}"));
    }
}

/// Records `label value` if a part/slider of `value` kg·m² (or kg) was accepted.
fn refused_inertia(bad: &mut Vec<String>, label: String, slider: bool, value: f64) {
    let mut d = Drivetrain::new();
    let ok = catch_unwind(AssertUnwindSafe(|| match slider {
        true => d.slider(value, DVec3::Z),
        false => d.part(value, DVec3::Z),
    }))
    .is_ok();
    if ok {
        bad.push(label);
    }
}

/// Degenerate parameters (m7) must be refused at construction; the boundary-legal ones
/// (efficiency 1, capacity 0, backlash 0, Coulomb 0, damping 0) build and step cleanly.
#[test]
fn degenerate_drivetrain_parameters_cannot_create_energy_or_inf() {
    let mut bad: Vec<String> = Vec::new();
    for ratio in [0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        refused(&mut bad, "gear ratio", ratio, |d, a, b, _| {
            gear(d, a, b, ratio, 0.9, 0.0)
        });
        refused(&mut bad, "belt ratio", ratio, |d, a, b, _| {
            belt(d, a, b, ratio, 0.9, 1.0)
        });
    }
    for eff in [0.0, 1.5, -0.25, f64::NAN, f64::INFINITY] {
        refused(&mut bad, "gear efficiency", eff, |d, a, b, _| {
            gear(d, a, b, -2.0, eff, 0.0)
        });
        refused(&mut bad, "belt efficiency", eff, |d, a, b, _| {
            belt(d, a, b, 2.0, eff, 1.0)
        });
        refused(&mut bad, "planetary efficiency", eff, |d, a, b, c| {
            planetary(d, a, b, c, 2.0, eff)
        });
    }
    for backlash in [-1.0, f64::NAN, f64::INFINITY] {
        refused(&mut bad, "gear backlash", backlash, |d, a, b, _| {
            gear(d, a, b, -2.0, 0.9, backlash)
        });
    }
    for teeth in [0.0, 0.5, f64::NAN, f64::INFINITY] {
        refused(&mut bad, "planetary teeth", teeth, |d, a, b, c| {
            planetary(d, a, b, c, teeth, 0.9)
        });
    }
    for cap in [-10.0, f64::NAN, f64::INFINITY] {
        refused(&mut bad, "belt capacity", cap, |d, a, b, _| {
            belt(d, a, b, 2.0, 0.9, cap)
        });
        refused(&mut bad, "clutch capacity", cap, |d, a, b, _| {
            clutch(d, a, b, cap)
        });
        refused(&mut bad, "set_capacity", cap, |d, a, _, _| {
            let brake = clutch(d, a, HOUSING, 1.0);
            d.set_capacity(brake, cap);
        });
    }
    for viscous in [-1.0, f64::NAN, f64::INFINITY] {
        refused(&mut bad, "bearing viscous", viscous, |d, a, _, _| {
            bearing(d, a, viscous, 0.0)
        });
    }
    for coulomb in [-1.0, f64::NAN, f64::INFINITY] {
        refused(&mut bad, "bearing coulomb", coulomb, |d, a, _, _| {
            bearing(d, a, 0.0, coulomb)
        });
    }
    for stiffness in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        refused(&mut bad, "shaft stiffness", stiffness, |d, a, b, _| {
            shaft(d, a, b, stiffness, 0.0)
        });
    }
    for damping in [-1.0, f64::NAN, f64::INFINITY] {
        refused(&mut bad, "shaft damping", damping, |d, a, b, _| {
            shaft(d, a, b, 100.0, damping)
        });
    }
    for value in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        refused_inertia(&mut bad, format!("part inertia {value}"), false, value);
        refused_inertia(&mut bad, format!("slider mass {value}"), true, value);
    }
    for diag in [f64::NAN, f64::INFINITY] {
        let mut m = [diag, 0.0, 0.0, 1.0];
        if cholesky(&mut m, 2) {
            bad.push(format!("cholesky diagonal {diag}"));
        }
    }
    let mut spd = [4.0, 1.0, 1.0, 3.0];
    assert!(cholesky(&mut spd, 2), "a plain SPD matrix factors");
    assert!(bad.is_empty(), "degenerate values accepted: {bad:?}");

    // Positive control: every boundary-legal zero/one above builds and steps cleanly.
    let mut d = Drivetrain::new();
    let x = d.part(0.05, DVec3::Z);
    let y = d.part(0.1, DVec3::Z);
    let z = d.part(0.2, DVec3::Z);
    let sun = d.part(0.02, DVec3::Z);
    let ring = d.part(0.03, DVec3::Z);
    let carrier = d.part(0.04, DVec3::Z);
    gear(&mut d, x, y, -2.0, 1.0, 0.0);
    belt(&mut d, y, z, 0.5, 1.0, 0.0);
    clutch(&mut d, z, HOUSING, 0.0);
    bearing(&mut d, z, 0.0, 0.0);
    shaft(&mut d, x, z, 200.0, 0.0);
    planetary(&mut d, sun, ring, carrier, 1.0, 1.0);
    d.set_speed(x, 3.0);
    d.set_speed(sun, 2.0);
    d.set_torque(x, 0.5);
    for _ in 0..100 {
        d.step(1e-3, DVec3::ZERO);
    }
    for node in [x, y, z, sun, ring, carrier] {
        assert!(d.speed(node).is_finite(), "speed at {node} is not finite");
    }
    assert!(
        d.ledger().totals().1 >= -1e-12,
        "dissipation {} J is negative (energy created)",
        d.ledger().totals().1
    );
}

/// The element variants exercised by the restored-grip table below.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Shaft,
    GearPlain,
    GearBacklash,
    Planetary,
    Belt,
    BeltZero,
    Clutch,
    ClutchZero,
    Bearing,
    BearingZero,
    CrankSlider,
}

fn build(kind: Kind) -> (Drivetrain, usize) {
    let mut d = Drivetrain::new();
    let a = d.part(0.1, DVec3::Z);
    let b = d.part(0.2, DVec3::Z);
    let c = d.part(0.3, DVec3::Z);
    let slider = d.slider(1.0, DVec3::X);
    let elem = match kind {
        Kind::Shaft => shaft(&mut d, a, b, 100.0, 1.0),
        Kind::GearPlain => gear(&mut d, a, b, -2.0, 0.9, 0.0),
        Kind::GearBacklash => gear(&mut d, a, b, -2.0, 0.9, 0.01),
        Kind::Planetary => planetary(&mut d, a, b, c, 2.0, 0.9),
        Kind::Belt => belt(&mut d, a, b, 2.0, 0.9, 10.0),
        Kind::BeltZero => belt(&mut d, a, b, 2.0, 0.9, 0.0),
        Kind::Clutch => clutch(&mut d, a, b, 10.0),
        Kind::ClutchZero => clutch(&mut d, a, b, 0.0),
        Kind::Bearing => bearing(&mut d, a, 0.1, 1.0),
        Kind::BearingZero => bearing(&mut d, a, 0.1, 0.0),
        Kind::CrankSlider => d.add(Element::CrankSlider {
            a,
            b: slider,
            crank_radius: 0.1,
            pitman_len: 0.3,
        }),
    };
    (d, elem)
}

fn unit(s: i8) -> i8 {
    if s < 0 { -1 } else { 1 }
}

/// The grip `set_grip` must leave for `kind` given `grip` restored. Legal grips (the
/// ones `grip::update` can reach and `Drivetrain::add` assigns afresh) pass unchanged,
/// sign normalised to ±1; anything else resets to the fresh-element grip.
fn expected(kind: Kind, grip: Grip) -> Grip {
    match kind {
        Kind::Shaft | Kind::GearPlain | Kind::Planetary | Kind::BearingZero | Kind::CrankSlider => {
            Grip::Stuck
        }
        Kind::GearBacklash => match grip {
            Grip::Free => Grip::Free,
            Grip::Meshed(s) => Grip::Meshed(unit(s)),
            _ => Grip::Free,
        },
        Kind::Belt | Kind::BeltZero | Kind::Clutch | Kind::Bearing => match grip {
            Grip::Stuck => Grip::Stuck,
            Grip::Slipping(s) => Grip::Slipping(unit(s)),
            _ => Grip::Stuck,
        },
        Kind::ClutchZero => match grip {
            Grip::Slipping(s) => Grip::Slipping(unit(s)),
            _ => Grip::Slipping(1),
        },
    }
}

/// A grip restored in a state its kind can never reach (m2) resets at `set_grip`: the
/// belt transmits again, the brake holds again, and every kind × grip pair lands legal.
#[test]
fn restored_wrong_kind_grip_is_reset() {
    // (a) A belt restored Free: it must grip and transmit at its ratio again.
    let mut d = Drivetrain::new();
    let input = d.part(0.01, DVec3::Z);
    let output = d.part(0.04, DVec3::Z);
    let belt = belt(&mut d, input, output, 2.0, 0.95, 1000.0);
    d.set_speed(input, 6.0);
    d.set_torque(input, 2.0);
    d.set_grip(belt, Grip::Free);
    for _ in 0..120 {
        d.step(1e-3, DVec3::ZERO);
    }
    assert!(
        (d.speed(output) - 2.0 * d.speed(input)).abs() < 1e-6,
        "belt did not transmit: input {} rad/s, output {} rad/s",
        d.speed(input),
        d.speed(output)
    );
    assert!(
        d.speed(output).abs() > 1.0,
        "output never moved: {} rad/s",
        d.speed(output)
    );

    // (b) A brake restored Meshed: it must hold its axle at rest under load again.
    let mut d = Drivetrain::new();
    let axle = d.part(0.1, DVec3::Z);
    let brake = clutch(&mut d, axle, HOUSING, 4000.0);
    d.set_load(axle, 30.0);
    d.set_grip(brake, Grip::Meshed(1));
    for _ in 0..120 {
        d.step(1e-3, DVec3::ZERO);
    }
    assert!(
        d.speed(axle).abs() < 1e-12,
        "braked axle spins at {} rad/s under 30 N·m",
        d.speed(axle)
    );

    // (c) Every kind × every grip variant lands on the legal grip for that kind, and a
    // legitimately legal grip is unchanged by `set_grip`.
    let kinds = [
        Kind::Shaft,
        Kind::GearPlain,
        Kind::GearBacklash,
        Kind::Planetary,
        Kind::Belt,
        Kind::BeltZero,
        Kind::Clutch,
        Kind::ClutchZero,
        Kind::Bearing,
        Kind::BearingZero,
        Kind::CrankSlider,
    ];
    let grips = [
        Grip::Stuck,
        Grip::Slipping(1),
        Grip::Slipping(-1),
        Grip::Slipping(0),
        Grip::Slipping(7),
        Grip::Slipping(-7),
        Grip::Meshed(1),
        Grip::Meshed(-1),
        Grip::Meshed(0),
        Grip::Meshed(-9),
        Grip::Free,
    ];
    for kind in kinds {
        for grip in grips {
            let (mut d, elem) = build(kind);
            d.set_grip(elem, grip);
            assert_eq!(
                d.grip(elem),
                expected(kind, grip),
                "{kind:?} restored as {grip:?}"
            );
        }
    }
}
