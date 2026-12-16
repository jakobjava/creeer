//! `g3-gate-mount`: a crank pin on a shaft + a prismatic slider on a built frame,
//! discovered from the pin-to-frame datum, reciprocate as mounted matter
//! (research g3-sawmill S2). The rated geometry: crank radius r = 0.22 m
//! (stroke 0.44 m), pitman datum L = 1.2 m, shaft along Z, guide along +Y.

use super::tests::ctx;
use super::*;
use creeer_math::glam::DVec3;

const R: f64 = 0.22;
const L: f64 = 1.2;

/// Analytic slider place x(θ) = r·cosθ + √(L² − r²sin²θ) (m from the crank
/// centre), written out here so the mounted drive is checked against the
/// closed form, not against the solver's own function.
fn analytic_x(theta: f64) -> f64 {
    let (s, c) = creeer_math::det::sin_cos(theta);
    R * c + (L * L - R * R * s * s).sqrt()
}

/// The rig: a shaft along Z at the origin carrying a hand crank and a crank
/// pin (offset R) at axial station z = 0.2 m; a slider (45 kg gate) on frame
/// entity 42 whose datum pin point sits at (0, L, 0.2) — on the guide line
/// through the crank centre, in the pin's plane, L from the centre along +Y.
fn gate_rig() -> (MechWorld, MechId, MechId, MechId, MechId) {
    let mut mw = MechWorld::new();
    let shaft = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    let pin = mw
        .attach_to_axle(shaft, MechKind::CrankPin { offset: R }, 0.2)
        .expect("pin attaches");
    let crank = mw
        .attach_to_axle(shaft, MechKind::Crank { arm_radius: 0.30 }, 0.3)
        .expect("hand crank attaches");
    // A flywheel on the shaft (the rated mill's ≈11 kg·m² rim, research
    // §1.5): without it the bare shaft's inertia is so small against the
    // 45 kg gate's exchange that ω spikes past the crank's own ceiling.
    mw.attach_to_axle(
        shaft,
        MechKind::Blades {
            count: 4,
            length: 1.55,
            chord: 0.32,
            pitch: 0.4,
            rotor: RotorGeom::Sail,
        },
        -0.2,
    )
    .expect("flywheel attaches");
    let slider = mw.mount_slider(
        MountHost::Entity(42, 0),
        DVec3::new(0.0, L, 0.2),
        DVec3::Y,
        45.0,
        L,
    );
    (mw, shaft, pin, crank, slider)
}

fn frame_pose(offset: DVec3) -> impl Fn(u32, u32) -> Option<HostPose> {
    move |e, _| {
        (e == 42).then_some(HostPose {
            position: offset,
            orientation: creeer_math::glam::DQuat::IDENTITY,
            velocity: DVec3::ZERO,
            angular_velocity: DVec3::ZERO,
        })
    }
}

fn crank_ctx(crank: MechId) -> StepContext {
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    // The flywheel blades are inert mass here, not a rotor in wind: `ctx`
    // carries no per-rotor flow sample for the shaft, so it sits in still
    // fluid and takes no sail torque.
    c
}

/// A mounted crank pin reciprocates the built frame: 0.44 m stroke (= 2r) at
/// shaft speed, the slider's place on x(θ) every tick, and no topology
/// rebuild in the steady tick (discovery is mount/edit work only).
#[test]
fn a_mounted_crank_pin_reciprocates_a_built_frame_in_tick_budget() {
    let (mut mw, shaft, pin, crank, slider) = gate_rig();
    let c = crank_ctx(crank);
    let poses = frame_pose(DVec3::ZERO);
    // Spin up and settle (hand crank against bearing + guide friction).
    for _ in 0..600 {
        mw.step(&c, &poses);
    }
    let omega = mw.part(shaft).unwrap().speed;
    assert!(omega > 5.0, "shaft at speed: {omega}");
    assert_eq!(
        mw.crank_drives(),
        vec![(pin, slider)],
        "exactly the mounted pin drives the frame"
    );
    let builds = mw.island_builds;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut worst_u = 0.0_f64;
    let mut worst_tick = std::time::Duration::ZERO;
    for _ in 0..600 {
        let started = std::time::Instant::now();
        mw.step(&c, &poses);
        worst_tick = worst_tick.max(started.elapsed());
        let theta = mw.part(shaft).unwrap().angle;
        let u = mw.part(slider).unwrap().angle;
        // Translation is derived from the crank angle: u = x(θ) − L exactly
        // (the wrap in write-back makes the stored angle the same θ).
        let off_u = (u - (analytic_x(theta) - L)).abs();
        worst_u = worst_u.max(off_u);
        assert!(off_u < 1e-9, "slider place off x(θ): {off_u} m");
        // Slider speed = dx/dθ·ω is pinned in creeer_mech's friction-free
        // rig (`slider_speed_is_jacobian_times_crank_speed_in_motion`); at
        // this level the guide bearing's stick/slip at each dead centre
        // legitimately takes the solver's backward-Euler latch for a few
        // steps (measured identity error 0.13–0.18 m/s in |J| < 0.2 windows
        // against a 0.12 m/s smooth bound), so the place identity above —
        // exact on every step, latch or not — is the mounted-drive pin.
        lo = lo.min(u);
        hi = hi.max(u);
    }
    let stroke = hi - lo;
    assert!(
        (0.435..=0.445).contains(&stroke),
        "stroke {stroke} m over two+ revolutions (want 0.44 = 2r)"
    );
    assert_eq!(
        mw.island_builds, builds,
        "steady tick rebuilt topology (discovery is mount/edit only)"
    );
    eprintln!(
        "gate rig steady tick: worst {worst_tick:?} over 600 ticks, worst |u−x(θ)+L| {worst_u:.3e} m, shaft {omega:.2} rad/s"
    );
    assert!(
        worst_tick < std::time::Duration::from_millis(5),
        "worst server tick {worst_tick:?} over the 5 ms budget"
    );
}

/// Move the frame datum out of tolerance and the drive stops: no ghost drive
/// through air. The same move within tolerance (0.05 m < 0.08 m datum tol)
/// keeps the edge, as a gear mesh keeps its mesh inside its centre tol.
#[test]
fn pin_out_of_reach_stops_the_gate() {
    // Control: within tolerance along the guide, the drive persists.
    {
        let (mut mw, shaft, _pin, crank, slider) = gate_rig();
        let c = crank_ctx(crank);
        for _ in 0..600 {
            mw.step(&c, frame_pose(DVec3::ZERO));
        }
        let near = frame_pose(DVec3::new(0.0, 0.05, 0.0));
        for _ in 0..120 {
            mw.step(&c, &near);
        }
        assert_eq!(mw.crank_drives().len(), 1, "0.05 m off datum still drives");
        let theta = mw.part(shaft).unwrap().angle;
        let u = mw.part(slider).unwrap().angle;
        assert!(
            (u - (analytic_x(theta) - L)).abs() < 1e-9,
            "within tolerance the frame still rides x(θ)"
        );
    }
    // Out of tolerance laterally: the edge dissolves and the frame stops
    // following the crank while the shaft keeps turning.
    let (mut mw, shaft, _pin, crank, slider) = gate_rig();
    let c = crank_ctx(crank);
    let home = frame_pose(DVec3::ZERO);
    // Drive until mid-stroke (slider speed high) so a free frame would drift.
    for _ in 0..600 {
        mw.step(&c, &home);
        if mw.part(slider).unwrap().speed.abs() > 1.5 {
            break;
        }
    }
    assert_eq!(mw.crank_drives().len(), 1, "driving before the move");
    let far = frame_pose(DVec3::new(0.5, 0.0, 0.0));
    let mut worst_dev = 0.0_f64;
    for _ in 0..600 {
        mw.step(&c, &far);
        if mw.crank_drives().is_empty() {
            let theta = mw.part(shaft).unwrap().angle;
            let u = mw.part(slider).unwrap().angle;
            worst_dev = worst_dev.max((u - (analytic_x(theta) - L)).abs());
        }
    }
    assert!(mw.crank_drives().is_empty(), "edge gone out of tolerance");
    assert!(
        mw.part(shaft).unwrap().speed > 5.0,
        "the shaft keeps turning: {}",
        mw.part(shaft).unwrap().speed
    );
    assert!(
        worst_dev > 0.3,
        "frame no longer follows x(θ) (worst deviation {worst_dev} m)"
    );
}

/// Ambiguous mounting discriminates: two crank pins on one shaft both inside
/// the datum tolerance of one frame — discovery refuses the slider entirely
/// (at most one CrankSlider per slider) instead of letting the last-built
/// element win silently in the solver's projection loop.
#[test]
fn two_pins_in_reach_of_one_frame_drive_nothing() {
    let mut mw = MechWorld::new();
    let shaft = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    mw.attach_to_axle(shaft, MechKind::CrankPin { offset: R }, 0.2)
        .expect("pin one");
    mw.attach_to_axle(shaft, MechKind::CrankPin { offset: R }, 0.24)
        .expect("pin two");
    let crank = mw
        .attach_to_axle(shaft, MechKind::Crank { arm_radius: 0.30 }, 0.3)
        .expect("hand crank");
    let slider = mw.mount_slider(
        MountHost::Entity(42, 0),
        DVec3::new(0.0, L, 0.2),
        DVec3::Y,
        45.0,
        L,
    );
    let c = crank_ctx(crank);
    let poses = frame_pose(DVec3::ZERO);
    for _ in 0..300 {
        mw.step(&c, &poses);
    }
    assert!(
        mw.part(shaft).unwrap().speed > 5.0,
        "shaft turns: {}",
        mw.part(shaft).unwrap().speed
    );
    assert!(
        mw.crank_drives().is_empty(),
        "two candidate pins: discovery refuses the ambiguous slider"
    );
    assert!(
        mw.part(slider).unwrap().angle.abs() < 1e-12,
        "frame never moved: u = {}",
        mw.part(slider).unwrap().angle
    );
}

/// Mid-stroke save round trip is bit-exact: the crank angle (and speeds,
/// twists, grips) are saved state, the slider's translation is derived from
/// the angle on rebuild — a restored world steps bit-for-bit like the live
/// one through the change.
#[test]
fn mid_stroke_save_round_trip_is_bit_exact() {
    let (mut live, shaft, pin, crank, slider) = gate_rig();
    let _ = pin;
    let c = crank_ctx(crank);
    let poses = frame_pose(DVec3::ZERO);
    for _ in 0..600 {
        live.step(&c, &poses);
    }
    // Step to mid-stroke: θ well inside the stroke and the gate moving fast
    // (away from both dead centres, where every speed vanishes).
    let mut mid = false;
    for _ in 0..3000 {
        live.step(&c, &poses);
        let theta = live.part(shaft).unwrap().angle;
        if (0.3..2.8).contains(&theta) && live.part(slider).unwrap().speed.abs() > 0.5 {
            mid = true;
            break;
        }
    }
    assert!(
        mid,
        "reached mid-stroke (θ={}, v={})",
        live.part(shaft).unwrap().angle,
        live.part(slider).unwrap().speed
    );
    let (parts, belts, next_id, next_belt, revision, elem_state) = live.snapshot();
    let mut restored = MechWorld::new();
    restored.restore(parts, belts, next_id, next_belt, revision, elem_state);
    let bits = |w: &MechWorld| -> Vec<(u32, u64, u64, u64)> {
        w.parts()
            .filter(|p| p.id == shaft || p.id == crank || p.id == slider)
            .map(|p| {
                (
                    p.id,
                    p.angle.to_bits(),
                    p.speed.to_bits(),
                    p.torque.to_bits(),
                )
            })
            .collect()
    };
    for step in 0..240 {
        live.step(&c, &poses);
        restored.step(&c, &poses);
        assert_eq!(
            bits(&live),
            bits(&restored),
            "step {step} after restore diverged (θ live {}, restored {})",
            live.part(shaft).unwrap().angle,
            restored.part(shaft).unwrap().angle
        );
    }
    // The restored world really is mid-stroke again, not parked at a dead centre.
    assert!(restored.part(slider).unwrap().speed.abs() > 0.05);
}
