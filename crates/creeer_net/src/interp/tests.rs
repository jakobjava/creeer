//! Interpolated entities follow their true paths between snapshots, run on briefly past
//! the newest and blend back without a pop, and the playback clock fits its buffer to
//! the arrival jitter yet settles exactly where a quiet link always settled.

use super::*;
use crate::snapshot::Sender;

const DT: f64 = 1.0 / 60.0;
const G: f64 = 9.81;

/// A crate thrown at (8, 6) m/s from (100, 50) m, under gravity, spinning: its state at `t`.
fn thrown(t: f64) -> BodyState {
    let v = DVec3::new(8.0, 6.0 - G * t, 0.0);
    let p = DVec3::new(100.0 + 8.0 * t, 50.0 + 6.0 * t - 0.5 * G * t * t, 0.0);
    let spin = DVec3::new(0.0, 0.0, 2.0);
    BodyState::new(p, DQuat::from_scaled_axis(spin * t), (v, spin), false)
}

/// A body gliding at a steady (8, 2) m/s, spinning steadily: its jerk is zero, so any
/// jerk in what is drawn is the playback clock's, not the body's.
fn gliding(t: f64) -> BodyState {
    let spin = DVec3::new(0.0, 0.0, 2.0);
    BodyState::new(
        DVec3::new(8.0 * t, 10.0 + 2.0 * t, 0.0),
        DQuat::from_scaled_axis(spin * t),
        (DVec3::new(8.0, 2.0, 0.0), spin),
        false,
    )
}

/// Gliding, but reversing off a wall between t = 3.75 s and 4.25 s (ticks 225–255)
/// with a cosine velocity profile: the reversal peaks at 8·π/0.5 ≈ 50 m/s² and
/// 316 m/s³ of jerk, finite numbers a stall's extrapolation cannot know but
/// interpolation between snapshots can follow. (An instantaneous bounce would be
/// an impulse, whose drawn acceleration is the snapshot rate's artefact, not the
/// playback clock's.)
fn bouncing(t: f64) -> BodyState {
    let spin = DVec3::new(0.0, 0.0, 2.0);
    let (x, vx) = if t < 3.75 {
        (8.0 * t, 8.0)
    } else if t < 4.25 {
        let a = core::f64::consts::PI * (t - 3.75) / 0.5;
        (
            30.0 + (4.0 / core::f64::consts::PI) * creeer_math::det::sin(a),
            8.0 * creeer_math::det::cos(a),
        )
    } else {
        (30.0 - 8.0 * (t - 4.25), -8.0)
    };
    BodyState::new(
        DVec3::new(x, 10.0 + 2.0 * t, 0.0),
        DQuat::from_scaled_axis(spin * t),
        (DVec3::new(vx, 2.0, 0.0), spin),
        false,
    )
}

/// Gliding at 20 m/s: in a stall the run-on stops 10 ticks' travel (3.3 m) out
/// while the body goes on, so the correction on resuming is metres.
fn fast_gliding(t: f64) -> BodyState {
    let spin = DVec3::new(0.0, 0.0, 2.0);
    BodyState::new(
        DVec3::new(20.0 * t, 10.0, 0.0),
        DQuat::from_scaled_axis(spin * t),
        (DVec3::new(20.0, 0.0, 0.0), spin),
        false,
    )
}

fn received(ticks: impl Iterator<Item = u32>) -> Receiver {
    let (mut sender, mut receiver) = (Sender::default(), Receiver::default());
    for tick in ticks {
        let state = thrown(f64::from(tick) * DT);
        let bytes = sender.write(tick, 0, &[(EntityId(1), state, 1.0)], (usize::MAX, &[]));
        receiver.read(&bytes).expect("a snapshot");
        sender.ack(tick);
    }
    receiver
}

/// Two snapshots, at ticks 10 and 30, holding the given (entity, position) views: an
/// anchor entity 1 in both, and entity 2 in only one, as a body entering or leaving
/// view between two snapshots ticks apart (as over a loss gap) would be.
fn two_views(first: &[(u32, DVec3)], second: &[(u32, DVec3)]) -> Receiver {
    let (mut sender, mut receiver) = (Sender::default(), Receiver::default());
    for (tick, view) in [(10, first), (30, second)] {
        let view: Vec<_> = view
            .iter()
            .map(|&(id, p)| {
                (
                    EntityId(id),
                    BodyState::new(p, DQuat::IDENTITY, (DVec3::ZERO, DVec3::ZERO), false),
                    1.0,
                )
            })
            .collect();
        let bytes = sender.write(tick, 0, &view, (usize::MAX, &[]));
        receiver.read(&bytes).expect("a snapshot");
        sender.ack(tick);
    }
    receiver
}

#[test]
fn a_body_is_not_drawn_before_the_snapshot_that_introduces_it() {
    let at = DVec3::new(3.0, 1.0, -2.0);
    let receiver = two_views(
        &[(1, DVec3::ZERO)],
        &[(1, DVec3::ZERO), (2, at)],
    );
    // Strictly between the two ticks the body is not drawn yet: it first appears
    // at the tick of the snapshot that has it, not frozen at that future pose.
    assert!(!sample_at(&receiver, 20.0, DT).contains_key(&EntityId(2)));
    assert!(!sample_at(&receiver, 10.0, DT).contains_key(&EntityId(2)));
    let drawn = sample_at(&receiver, 30.0, DT)[&EntityId(2)].position;
    assert!((drawn - at).length() < 1e-3, "{drawn:?} not at {at:?}");
}

#[test]
fn a_body_is_not_dropped_before_the_snapshot_that_removes_it() {
    let at = DVec3::new(3.0, 1.0, -2.0);
    let receiver = two_views(
        &[(1, DVec3::ZERO), (2, at)],
        &[(1, DVec3::ZERO)],
    );
    // Strictly between, the departing body stays drawn at its earlier pose until
    // the snapshot that drops it.
    let between = sample_at(&receiver, 20.0, DT)[&EntityId(2)].position;
    assert!((between - at).length() < 1e-3, "{between:?} not at {at:?}");
    assert!(!sample_at(&receiver, 30.0, DT).contains_key(&EntityId(2)));
}

#[test]
fn between_snapshots_a_thrown_crate_keeps_its_parabola() {
    // Snapshots every other tick, one of them lost.
    let receiver = received((2..40).step_by(2).filter(|&t| t != 20));
    let mut worst = (0.0f64, 0.0f64);
    for k in 0..300 {
        let tick = 4.0 + f64::from(k) * 0.1;
        let pose = sample_at(&receiver, tick, DT)[&EntityId(1)];
        let truth = thrown(tick * DT);
        worst.0 = worst.0.max((pose.position - truth.position()).length());
        worst.1 = worst
            .1
            .max(pose.orientation.angle_between(truth.orientation()));
    }
    // A quadratic path is exactly Hermite's: only the quantisation is left (1 mm, 4 mm/s
    // over 33–67 ms); the spin is uniform, the arc exact.
    assert!(worst.0 < 2e-3, "{} m off", worst.0);
    assert!(worst.1 < 2e-4, "{} rad off", worst.1);
}

#[test]
fn past_the_newest_it_runs_on_freely_then_eases_to_a_stop() {
    let receiver = received([10, 12].into_iter());
    let at_newest = sample_at(&receiver, 12.0, DT)[&EntityId(1)].position;
    let v = thrown(12.0 * DT).velocity();
    // Inside the free run-on, exactly as it always ran on.
    let a_bit_later = sample_at(&receiver, 15.0, DT)[&EntityId(1)].position;
    assert!((a_bit_later - at_newest - v * 3.0 * DT).length() < 1e-3);
    // Far past it, it has eased to a stop EXTRAPOLATE + TAPER/2 ticks' travel out
    // (the heavier freeze the old clamped run-on made is gone: the speed eases off
    // over TAPER ticks instead of cutting to nothing at the cap).
    let much_later = sample_at(&receiver, 112.0, DT)[&EntityId(1)].position;
    let travelled = (much_later - at_newest - v * (EXTRAPOLATE + TAPER * 0.5) * DT).length();
    assert!(travelled < 1e-3, "{travelled} m off the eased stop");
    // And the travel is monotonic, slowing through the taper.
    let run = |ahead: f64| {
        (sample_at(&receiver, 12.0 + ahead, DT)[&EntityId(1)].position - at_newest).length()
    };
    assert!(run(4.0) < run(8.0) && run(8.0) < run(15.0) && run(15.0) < run(200.0));
    assert!(run(8.0) - run(4.0) < 4.0 * DT * v.length());
}

struct Frame {
    /// Local tick (sum of the frame steps and the phase) after this frame's advance.
    local: f64,
    drawn: f64,
    newest: u32,
    dev: f64,
    pose: Option<Pose>,
}

/// Plays `total` local ticks against snapshots sent every other tick, delivered at
/// the local ticks `arrival` names (`None`: lost), one frame (one local tick) at a
/// time. The sender is acked only for what was delivered, as a real one is.
/// Returns every frame and the clock's end state.
fn drive(
    truth: fn(f64) -> BodyState,
    total: u32,
    arrival: impl Fn(u32, u32) -> Option<u32>,
) -> (Vec<Frame>, Playback) {
    drive_frames(truth, total, 1.0, 0.0, |tick, k| {
        arrival(tick, k).map(f64::from)
    })
}

/// As [`drive`], at frames of `step` local ticks (2 at 30 fps, 1 at 60, 5⁄12 at
/// 144) offset by `phase` ticks from the snapshot grid: arrivals are delivered at
/// the first frame at or after the local tick `arrival` names, as a real client
/// only ever sees packets at its own frames.
fn drive_frames(
    truth: fn(f64) -> BodyState,
    total: u32,
    step: f64,
    phase: f64,
    arrival: impl Fn(u32, u32) -> Option<f64>,
) -> (Vec<Frame>, Playback) {
    let (mut sender, mut receiver) = (Sender::default(), Receiver::default());
    let mut playback = Playback::new(DT);
    playback.advance(phase, &receiver);
    let mut pending: Vec<(f64, Vec<u8>)> = Vec::new();
    let mut frames = Vec::new();
    let mut next_send = 0u32;
    let mut frame = 0u32;
    loop {
        let local = phase + f64::from(frame + 1) * step;
        if local > f64::from(total) + step {
            break;
        }
        // Sent when the frame starts (local - step), delivered by its end.
        while next_send <= total && f64::from(next_send) <= local - step {
            let state = truth(f64::from(next_send) * DT);
            let bytes = sender.write(
                next_send,
                0,
                &[(EntityId(1), state, 1.0)],
                (usize::MAX, &[]),
            );
            if let Some(at) = arrival(next_send, next_send / 2) {
                pending.push((at, bytes));
            }
            next_send += 2;
        }
        // Deliver everything due, in send order (the pending list is in send order).
        let mut rest = Vec::new();
        for (at, bytes) in std::mem::take(&mut pending) {
            if at <= local {
                let tick = receiver.read(&bytes).expect("a snapshot").tick;
                sender.ack(tick);
            } else {
                rest.push((at, bytes));
            }
        }
        pending = rest;
        let drawn = playback.advance(step, &receiver);
        let newest = receiver.newest().map_or(0, |s| s.tick);
        let pose = playback.sample(&receiver).get(&EntityId(1)).copied();
        frames.push(Frame {
            local,
            drawn,
            newest,
            dev: playback.rate_dev(),
            pose,
        });
        frame += 1;
    }
    (frames, playback)
}

/// The largest finite-difference acceleration and jerk (m/s², m/s³) of the drawn
/// positions from frame `from` on, one tick apart.
fn worst_accel_jerk(frames: &[Frame], from: usize) -> (f64, f64) {
    let points: Vec<DVec3> = frames[from..]
        .iter()
        .map(|f| f.pose.expect("drawn").position)
        .collect();
    let vel: Vec<DVec3> = points.windows(2).map(|w| (w[1] - w[0]) / DT).collect();
    let acc: Vec<DVec3> = vel.windows(2).map(|w| (w[1] - w[0]) / DT).collect();
    let jerk: Vec<DVec3> = acc.windows(2).map(|w| (w[1] - w[0]) / DT).collect();
    let largest = |v: &[DVec3]| v.iter().map(|x| x.length()).fold(0.0, f64::max);
    (largest(&acc), largest(&jerk))
}

#[test]
fn a_quiet_link_keeps_the_delay_it_always_had() {
    // No jitter, no loss, no latency: arrivals exactly when sent.
    let (frames, playback) = drive(gliding, 600, |tick, _| Some(tick));
    assert!(playback.jitter() < 1e-9, "jitter {}", playback.jitter());
    assert_eq!(playback.delay(), MIN_DELAY);
    for (local, frame) in frames.iter().enumerate().skip(300) {
        let server = f64::from(u32::try_from(local).expect("600 frames"));
        assert!(
            (frame.drawn - (server - MIN_DELAY)).abs() < 0.75,
            "drawn at {} for server {server}",
            frame.drawn
        );
    }
}

#[test]
fn jitter_and_loss_move_smoothly_and_the_lag_stays_bounded() {
    // Six ticks of latency, arrival spacing jittered by -3..+3 ticks in a fixed
    // pattern, every seventeenth snapshot lost.
    let (frames, playback) = drive(gliding, 600, |tick, k| {
        let jitter = i64::from((k * 37) % 7) - 3;
        (k % 17 != 8).then_some(u32::try_from(i64::from(tick) + 6 + jitter).expect("positive"))
    });
    assert!(
        playback.delay() > 6.0,
        "buffer grew to {} ticks on {} of jitter",
        playback.delay(),
        playback.jitter()
    );
    assert!(playback.delay() <= MAX_DELAY);
    let speed = DVec3::new(8.0, 2.0, 0.0).length();
    // The clock can add speed*DEV_SLEW*60 ≈ 1 m/s², reversing within a frame for
    // ≈120 m/s³ of jerk; quantisation (1 mm steps through 33 ms Hermite spans) and
    // the odd blend add their share. The old clock's pull-each-frame measured
    // 20,000 m/s³ on this same arrival pattern (see ADR-0050).
    let (accel, jerk) = worst_accel_jerk(&frames, 120);
    assert!(accel < 8.0, "acceleration {accel} m/s²");
    assert!(jerk < 500.0, "jerk {jerk} m/s³ at {speed} m/s");
    let mut worst_error = 0.0f64;
    for frame in frames.iter().skip(300) {
        assert!(frame.dev.abs() <= MAX_DEV, "rate dev {}", frame.dev);
        let lag = f64::from(frame.newest) - frame.drawn;
        assert!(
            (-EXTRAPOLATE..=MAX_DELAY + 3.0).contains(&lag),
            "lag {lag} ticks"
        );
        let truth = gliding(frame.drawn * DT).position();
        worst_error = worst_error.max((frame.pose.expect("drawn").position - truth).length());
    }
    assert!(worst_error < 0.1, "{worst_error} m off at the drawn tick");
    assert!(
        frames[60..].windows(2).all(|w| w[1].drawn >= w[0].drawn),
        "the drawn tick went backwards"
    );
}

#[test]
fn a_stall_eases_and_blends_back_without_a_pop() {
    // Snapshots sent at ticks 230..246 arrive only at 248: drawn time runs past the
    // newest snapshot and extrapolates, straight through the bounce at 240 that the
    // missing snapshots would have shown.
    let (frames, _) = drive(bouncing, 400, |tick, _| {
        Some(if (230..246).contains(&tick) {
            248
        } else {
            tick + 2
        })
    });
    let speed = DVec3::new(8.0, 2.0, 0.0).length();
    let mut largest_step = 0.0f64;
    for w in frames[120..].windows(2) {
        let step =
            (w[1].pose.expect("drawn").position - w[0].pose.expect("drawn").position).length();
        largest_step = largest_step.max(step);
    }
    // A frame's travel at top speed and top clock rate is about 0.18 m; blending a
    // correction of a few tenths of a metre over BLEND_TICKS (0.4 s) peaks near
    // 1.9*offset/0.4 s more. Anything approaching a metre in one frame would be a pop.
    assert!(largest_step < 0.45, "step of {largest_step} m in one tick");
    // The truth itself peaks at 50 m/s² and 316 m/s³ through the reversal; the
    // clock adds ~1 m/s² and ~120 m/s³, blending a few tenths of a metre over
    // 0.4 s adds up to ~14 m/s² and ~375 m/s³. The bounds leave room for all of
    // that and for quantisation, and nothing else.
    let (accel, jerk) = worst_accel_jerk(&frames, 120);
    assert!(accel < 120.0, "acceleration {accel} m/s² at {speed} m/s");
    assert!(jerk < 1500.0, "jerk {jerk} m/s³");
    // Once the blend has run its course the drawn pose is the interpolated truth.
    let resumed = frames
        .iter()
        .position(|f| f.newest >= 270)
        .expect("snapshots resume");
    let settled = frames
        .iter()
        .position(|f| f.drawn > 248.0 + BLEND_TICKS)
        .expect("drawn passes the stall");
    assert!(settled > resumed);
    let truth = bouncing(frames[settled].drawn * DT).position();
    let error = (frames[settled].pose.expect("drawn").position - truth).length();
    assert!(error < 0.02, "{error} m off after blending");
}

mod blend;
