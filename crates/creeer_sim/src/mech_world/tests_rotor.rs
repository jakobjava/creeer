//! Rotor flow samples and the sail / float / pocket torque laws (g3-rotor-flow,
//! sawmill research S4): flow is supplied per part, torque follows from built
//! geometry. Pockets are overshot gravity wheels; floats undershot paddles.

use super::tests::ctx;
use super::*;
use creeer_math::glam::DVec3;
use std::f64::consts::TAU;

const G: f64 = 9.806_65;
const AXIS: DVec3 = DVec3::Z;
const DOWN: DVec3 = DVec3::new(0.0, -G, 0.0);

/// The overshot example of the sawmill research §1.7: H = 3 m, Q = 0.30 m³/s,
/// a Ø4 m wheel with 24 pockets of 0.12 m³ each, tailwater 0.5 m deep at the
/// wheel. Available ρgQH = 8.83 kW; well-kept overshot wheels return
/// η ≈ 0.65–0.85 of that (Reynolds; research §1.7).
const POCKETS: u16 = 24;
const POCKET_VOLUME: f64 = 0.12;
const SPILL: f64 = 0.45;
const RADIUS: f64 = 2.0;
const WIDTH: f64 = 0.6;
const DISCHARGE: f64 = 0.30;
const HEAD: f64 = 3.0;
const IMMERSION: f64 = 0.5;
const DENSITY: f64 = 1000.0;

fn pocket_torque_at(omega: f64, discharge: f64, head: f64, immersion: f64) -> f64 {
    // Angle-averaged over one revolution (64 stations): the shaft sees the
    // mean, the pocket positions only ripple it.
    let mut sum = 0.0;
    for k in 0..64 {
        let angle = f64::from(k) * std::f64::consts::TAU / 64.0;
        sum += pocket_wheel_torque(
            (POCKETS, POCKET_VOLUME, SPILL, RADIUS, WIDTH),
            (AXIS, angle, omega, DOWN),
            (discharge, head, immersion, DENSITY),
        );
    }
    sum / 64.0
}

fn pocket_power_curve() -> Vec<(f64, f64, f64)> {
    // (omega, mean torque, shaft power)
    let mut curve = Vec::new();
    for k in 1..=60 {
        let omega = f64::from(k) * 0.1;
        let tau = pocket_torque_at(omega, DISCHARGE, HEAD, IMMERSION);
        curve.push((omega, tau, tau * omega));
    }
    curve
}

/// Still water (the sea provider's answer) gives no rotor torque at all: the
/// old code turned any rotor below sea level with a quarter of the wind.
#[test]
fn still_water_gives_no_rotor_torque() {
    for rotor in [
        RotorGeom::Sail,
        RotorGeom::Float,
        RotorGeom::Pocket {
            pockets: POCKETS,
            pocket_volume: POCKET_VOLUME,
            spill_angle: SPILL,
        },
    ] {
        let mut mw = MechWorld::new();
        let axle = mw.mount_axle(MountHost::World, DVec3::new(0.0, 3.0, 0.0), AXIS, 0.05, 0.8);
        mw.attach_to_axle(
            axle,
            MechKind::Blades {
                count: 4,
                length: 1.6,
                chord: 0.32,
                pitch: 0.35,
                rotor,
            },
            0.0,
        )
        .unwrap();
        let mut c = ctx(1.0 / 60.0);
        c.rotor_flow.push(RotorFlow {
            part: mw.parts().find(|p| p.axle == Some(axle)).unwrap().id,
            velocity: DVec3::ZERO,
            density: 1026.0,
            discharge: 0.0,
            head: 0.0,
            immersion: 1.0,
        });
        for _ in 0..120 {
            mw.step(&c, |_, _| None);
        }
        let p = mw.part(axle).unwrap();
        assert!(
            p.speed.abs() < 1e-9 && p.torque.abs() < 1e-9,
            "still water must not turn a rotor: speed {}, torque {}",
            p.speed,
            p.torque
        );
    }
}

/// No sample at all (no provider found this rotor) is also still: a rotor the
/// surroundings do not reach is not driven through the air either.
#[test]
fn an_unsampled_rotor_gets_no_torque() {
    let mut mw = MechWorld::new();
    let axle = mw.mount_axle(MountHost::World, DVec3::ZERO, AXIS, 0.05, 0.8);
    mw.attach_to_axle(
        axle,
        MechKind::Blades {
            count: 4,
            length: 1.6,
            chord: 0.32,
            pitch: 0.35,
            rotor: RotorGeom::Sail,
        },
        0.0,
    )
    .unwrap();
    let c = ctx(1.0 / 60.0);
    for _ in 0..60 {
        mw.step(&c, |_, _| None);
    }
    assert!(mw.part(axle).unwrap().speed.abs() < 1e-9);
}

/// The §1.7 overshot example reaches its head-power band, and its shaft work
/// never exceeds ρgQH at any speed: the fill integral captures at most the
/// delivered discharge, and each captured kilogramme falls at most the head.
#[test]
fn pocket_wheel_delivers_its_head_power_band() {
    let bound = DENSITY * G * DISCHARGE * HEAD;
    let curve = pocket_power_curve();
    for &(omega, _tau, power) in &curve {
        assert!(
            power <= bound * 1.000_001,
            "omega {omega}: shaft power {power:.0} W exceeds rho*g*Q*H {bound:.0} W"
        );
        assert!(power.is_finite());
    }
    let (best_omega, _best_tau, best) = curve
        .iter()
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .copied()
        .unwrap();
    assert!(
        (0.55 * bound..=bound).contains(&best),
        "best pocket-wheel power {best:.0} W at omega {best_omega:.1} outside \
         [55%, 100%] of rho*g*Q*H {bound:.0} W"
    );
    // Held still, the pockets on the descending side fill and the wheel pulls
    // with its full static torque in the designed direction.
    let stall = pocket_torque_at(0.0, DISCHARGE, HEAD, IMMERSION);
    assert!(
        stall > 0.0,
        "stall torque should drive the designed way: {stall}"
    );
    // The mounted wheel spins up under the sample and settles where the
    // pocket torque falls to the bearings' drag (a slow, heavy wheel).
    let mut mw = MechWorld::new();
    let axle = mw.mount_axle(MountHost::World, DVec3::new(0.0, 3.0, 0.0), AXIS, 0.06, 0.8);
    let rotor = mw
        .attach_to_axle(
            axle,
            MechKind::Blades {
                count: 4,
                length: RADIUS,
                chord: WIDTH,
                pitch: 0.0,
                rotor: RotorGeom::Pocket {
                    pockets: POCKETS,
                    pocket_volume: POCKET_VOLUME,
                    spill_angle: SPILL,
                },
            },
            0.0,
        )
        .unwrap();
    let mut c = ctx(1.0 / 60.0);
    c.rotor_flow.push(RotorFlow {
        part: rotor,
        velocity: DVec3::ZERO,
        density: DENSITY,
        discharge: DISCHARGE,
        head: HEAD,
        immersion: IMMERSION,
    });
    for _ in 0..600 {
        mw.step(&c, |_, _| None);
    }
    let w = mw.part(axle).unwrap().speed;
    assert!(
        w > 0.1 && w < 3.0,
        "pocket wheel should spin up slowly in the designed direction: {w}"
    );
}

/// Run a pocket wheel far past its best speed and its torque collapses (the
/// pockets pass the lip too fast to fill, and undrained water rides up the
/// ascending side against the drive); drown it (tailwater up, head gone at
/// the same headrace level) and the torque collapses with the head.
#[test]
fn overspeed_and_drowning_collapse_pocket_torque() {
    let curve = pocket_power_curve();
    let (best_omega, best_tau, best_power) = curve
        .iter()
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .copied()
        .unwrap();
    let fast_tau = pocket_torque_at(best_omega * 3.0, DISCHARGE, HEAD, IMMERSION);
    assert!(
        fast_tau.abs() < 0.4 * best_tau.abs(),
        "overspeed torque {fast_tau:.0} N·m should collapse from {best_tau:.0} at best speed"
    );
    assert!(
        fast_tau * best_omega * 3.0 < best_power,
        "overspeed power must fall below the best-speed power"
    );
    // Drowned: headrace level unchanged (delivery height 1.5 m over the shaft
    // centre), tailwater risen to 2.2 m over the wheel bottom, so the head is
    // what is left of the fall and the pockets discharge into deep water.
    let normal = pocket_torque_at(best_omega, DISCHARGE, HEAD, IMMERSION);
    let drowned = pocket_torque_at(best_omega, DISCHARGE, 1.3, 2.2);
    assert!(
        drowned < 0.55 * normal,
        "drowned torque {drowned:.0} N·m should collapse from {normal:.0} N·m"
    );
    // No discharge, no drive, whatever the head.
    assert_eq!(pocket_torque_at(0.7, 0.0, HEAD, IMMERSION), 0.0);
    assert_eq!(pocket_torque_at(0.7, DISCHARGE, 0.0, IMMERSION), 0.0);
}

/// The §1.7 flutter-wheel example: floats 0.5 m wide immersed 0.35 m in a
/// 2.2 m/s stream. Flat radial floats are drag paddles (Cd ≈ 1.28 normal to
/// the flow): peak power at float speed ≈ v/3, and the part-immersion arc
/// averages the submerged area well below the bottom-centre patch, so the
/// mean shaft power lands far under the 930 W kinetic flux through the
/// bottom patch — in the low hundreds of watts at best, never above it.
#[test]
fn undershot_float_wheel_matches_flat_paddle_drag() {
    let (count, radius, width) = (12_u8, 1.0, 0.5);
    let stream = DVec3::new(2.2, 0.0, 0.0);
    let mean_power = |omega: f64| {
        let mut sum = 0.0;
        for k in 0..64 {
            let angle = f64::from(k) * std::f64::consts::TAU / 64.0;
            sum += float_wheel_torque(
                (count, radius, width, 0.0),
                (AXIS, angle, omega, DOWN),
                (stream, DENSITY, 0.35),
            );
        }
        sum / 64.0 * omega
    };
    let mut best = (0.0_f64, 0.0_f64);
    for k in 1..=40 {
        let omega = f64::from(k) * 0.05;
        let power = mean_power(omega);
        assert!(
            power.is_finite() && power >= -1e-9,
            "omega {omega}: {power}"
        );
        if power > best.1 {
            best = (omega, power);
        }
    }
    let flux = 0.5 * DENSITY * (width * 0.35) * 2.2 * 2.2 * 2.2;
    assert!(
        best.1 > 40.0 && best.1 < flux,
        "flutter power {} W outside (40, kinetic flux {flux:.0})",
        best.1
    );
    let tip = best.0 * radius;
    assert!(
        (0.2 * 2.2..0.7 * 2.2).contains(&tip),
        "best float tip speed {tip:.2} m/s should sit near a third of the stream"
    );
    // Held still in the stream, the immersed floats drive it; still water not.
    assert!(mean_power(0.0).abs() < 1e-9);
    let held = float_wheel_torque(
        (count, radius, width, 0.0),
        (AXIS, 0.3, 0.0, DOWN),
        (stream, DENSITY, 0.35),
    );
    assert!(
        held > 0.0,
        "a held float wheel is driven by the stream: {held}"
    );
    let still = float_wheel_torque(
        (count, radius, width, 0.0),
        (AXIS, 0.3, 0.0, DOWN),
        (DVec3::ZERO, DENSITY, 0.35),
    );
    assert_eq!(still, 0.0);
}

/// A flume link in the pipe network samples honestly: its stepped flow is the
/// discharge, its reservoirs' head fall is the head, its liquid the density —
/// and a pocket wheel fed by that sample stays inside ρgQH.
#[test]
fn flume_link_samples_discharge_head_and_density() {
    use creeer_fluids::pipes::{FluidPresets as Presets, LinkKind, Network as Pipes, NodeKind};
    let mut pipes = Pipes::new(Presets::reference().liquid("water_20c").expect("water"), G);
    let upper = pipes.node(HEAD, NodeKind::Reservoir, HEAD);
    let lower = pipes.node(0.0, NodeKind::Reservoir, 0.0);
    let link = pipes.link(
        upper,
        lower,
        LinkKind::Pipe {
            length: 12.0,
            diameter: 0.35,
            roughness: 1.0e-4,
            minor: 0.5,
            check: false,
        },
    );
    pipes.tick(1.0 / 60.0);
    let sample = flume_flow_sample(&pipes, link, 7, IMMERSION);
    assert_eq!(sample.part, 7);
    assert!(
        (sample.discharge - pipes.links[link].flow).abs() < 1e-12,
        "sample discharge {} vs link flow {}",
        sample.discharge,
        pipes.links[link].flow
    );
    assert!(
        (sample.head - HEAD).abs() < 1e-12,
        "sample head {} vs reservoir fall {HEAD}",
        sample.head
    );
    assert!(
        (sample.density - pipes.liquid.density).abs() < 1e-9,
        "sample density {} vs liquid {}",
        sample.density,
        pipes.liquid.density
    );
    assert!(sample.discharge > 0.0, "the flume runs");
    let rho = sample.density;
    let bound = rho * G * sample.discharge * sample.head;
    for k in 1..=30 {
        let omega = f64::from(k) * 0.2;
        // The ρgQH bound is a mean over a revolution (the instantaneous
        // torque ripples as pockets pass); average 32 stations.
        let mut tau = 0.0;
        for a in 0..32 {
            tau += pocket_wheel_torque(
                (POCKETS, POCKET_VOLUME, SPILL, RADIUS, WIDTH),
                (AXIS, f64::from(a) * TAU / 32.0, omega, DOWN),
                (sample.discharge, sample.head, sample.immersion, rho),
            );
        }
        tau /= 32.0;
        assert!(
            tau * omega <= bound * 1.000_001,
            "omega {omega}: {} W over the flume bound {bound:.0} W",
            tau * omega
        );
    }
}

/// Degenerate pocket geometry is refused at the same boundary as every other
/// spec: zero pockets, no volume, a spill past the wheel, NaNs.
#[test]
fn degenerate_pocket_geometry_is_refused() {
    let mut mw = MechWorld::new();
    let axle = mw.mount_axle(MountHost::World, DVec3::ZERO, AXIS, 0.05, 0.8);
    let pocket = |pockets: u16, pocket_volume: f64, spill_angle: f64| MechKind::Blades {
        count: 4,
        length: 2.0,
        chord: 0.6,
        pitch: 0.0,
        rotor: RotorGeom::Pocket {
            pockets,
            pocket_volume,
            spill_angle,
        },
    };
    for kind in [
        pocket(0, POCKET_VOLUME, SPILL),
        pocket(POCKETS, 0.0, SPILL),
        pocket(POCKETS, -0.1, SPILL),
        pocket(POCKETS, f64::NAN, SPILL),
        pocket(POCKETS, POCKET_VOLUME, -0.2),
        pocket(POCKETS, POCKET_VOLUME, 4.0),
        pocket(POCKETS, POCKET_VOLUME, f64::INFINITY),
    ] {
        assert_eq!(
            mw.attach_to_axle(axle, kind.clone(), 0.0),
            None,
            "degenerate {kind:?} refused"
        );
    }
    assert!(
        mw.attach_to_axle(axle, pocket(POCKETS, POCKET_VOLUME, SPILL), 0.0)
            .is_some()
    );
}
