//! Large corrections, aged-out history, and the local case at other frame rates
//! (review round 1): no correction pops, however it is reconstructed or whenever
//! frames happen to fall.

use super::*;

/// The largest distance drawn in one tick from frame `from` on (a pop is metres;
/// honest travel at these speeds is at most ~0.5 m a tick).
fn largest_step(frames: &[Frame], from: usize) -> f64 {
    frames[from..]
        .windows(2)
        .map(|w| (w[1].pose.expect("drawn").position - w[0].pose.expect("drawn").position).length())
        .fold(0.0, f64::max)
}

#[test]
fn a_large_correction_blends_over_a_longer_span_without_a_pop() {
    // A 20 m/s body, snapshots sent at ticks 230..260 arriving only at 264: the
    // run-on stops 10 ticks' travel out, so on resuming the body is drawn metres
    // behind where interpolation puts it. The blend stretches (its span is sized
    // to the correction, at most 6 m/s and 25 m/s² of added motion) instead of
    // snapping the metres in one tick.
    let (frames, _) = drive(fast_gliding, 700, |tick, _| {
        Some(if (230..260).contains(&tick) {
            264
        } else {
            tick + 2
        })
    });
    let step = largest_step(&frames, 120);
    // Peak travel: the body's 20 m/s at the fastest clock rate (×1.25) plus the
    // blend's own velocity (≤6 m/s by construction) is under 0.75 m a tick.
    assert!(step < 0.75, "step of {step} m in one tick");
    // The easing stop itself peaks at 20·1.875/0.2 ≈ 188 m/s² and
    // 20·0.040·60² ≈ 2,900 m/s³ (the taper's curvature and jerk peaks); the blend
    // and clock add tens. Bounds sit just above those peaks.
    let (accel, jerk) = worst_accel_jerk(&frames, 120);
    assert!(accel < 260.0, "acceleration {accel} m/s²");
    assert!(jerk < 4000.0, "jerk {jerk} m/s³");
    // And it does arrive: well past the stretched blend the drawn pose is the truth.
    let last = frames.last().expect("frames");
    let error =
        (last.pose.expect("drawn").position - fast_gliding(last.drawn * DT).position()).length();
    assert!(error < 0.02, "{error} m off at the end");
}

#[test]
fn a_stall_longer_than_the_kept_history_still_blends_back() {
    // Snapshots sent at ticks 230..310 (41 of them, more than the 32 kept) arrive
    // only at 312, so the snapshot the clock ran on from has aged out of the
    // receiver by the time they resume: the blend is read off the poses cached
    // while extrapolating, and still takes no pop.
    let (frames, _) = drive(gliding, 600, |tick, _| {
        Some(if (230..310).contains(&tick) {
            312
        } else {
            tick + 2
        })
    });
    let step = largest_step(&frames, 120);
    assert!(step < 0.5, "step of {step} m in one tick");
    // As above at 8.25 m/s: the taper peaks at ~77 m/s² and ~1,190 m/s³; the
    // cached finite differences add a little more.
    let (accel, jerk) = worst_accel_jerk(&frames, 120);
    assert!(accel < 140.0, "acceleration {accel} m/s²");
    assert!(jerk < 1800.0, "jerk {jerk} m/s³");
    let last = frames.last().expect("frames");
    let error = (last.pose.expect("drawn").position - gliding(last.drawn * DT).position()).length();
    assert!(error < 0.02, "{error} m off at the end");
}

#[test]
fn a_quiet_link_at_other_frame_rates_stays_near_the_old_delay() {
    // The local case off 60 fps: arrivals are only seen at frame boundaries, so
    // their measured spacing errs by up to one frame (step ticks). That bounds
    // the jitter estimate by `step` and the delay by MIN_DELAY + 2·step; the
    // drawn lag sits within a tick of the delay once settled. (The player's own
    // avatar is predicted and sees none of this.)
    for (step, name) in [(2.0, "30 fps"), (1.0, "60 fps"), (60.0 / 144.0, "144 fps")] {
        let (frames, playback) = drive_frames(gliding, 600, step, step * 0.37, |tick, _| {
            Some(f64::from(tick))
        });
        assert!(
            playback.delay() <= MIN_DELAY + 2.0 * step + 0.5,
            "{name}: delay {} ticks (jitter {})",
            playback.delay(),
            playback.jitter()
        );
        for frame in frames.iter().filter(|f| f.local > 300.0) {
            let lag = f64::from(frame.newest) - frame.drawn;
            assert!(
                (MIN_DELAY - 1.5..=MIN_DELAY + 2.0 * step + 1.0).contains(&lag),
                "{name}: lag {lag} ticks at local {}",
                frame.local
            );
        }
    }
}

/// A hand carrying a tool at 2 m/s for a second and laying it down, its steps uneven as they
/// are when a player's inputs come unevenly: it goes on every other tick, or two on and three
/// off, and stands between.
fn uneven(t: f64) -> BodyState {
    let tick = (t / DT).round();
    let mut at = 0.0;
    let mut speed = 0.0;
    let mut k = 0.0;
    while k < tick {
        let goes = (300.0..360.0).contains(&k) && [0.0, 2.0, 3.0].contains(&(k % 5.0));
        speed = if goes { 2.0 * 5.0 / 3.0 } else { 0.0 };
        at += speed * DT;
        k += 1.0;
    }
    let way = DVec3::new(0.8, -0.6, 0.0);
    BodyState::new(way * at, DQuat::IDENTITY, (way * speed, DVec3::ZERO), false)
}

#[test]
fn late_snapshots_of_an_uneven_hand_do_not_send_what_it_holds_off() {
    // A machine that stutters: frames of 0.4 to 6 ticks, snapshots up to 9 ticks late, and the
    // server at 0.7 of real time for a while, so the clock runs past the newest snapshot again
    // and again. (Drawn up to 72 m off its 2 m way here, and 130 m in play, 2026-12-24: the
    // blend matched velocity and acceleration over a span of up to 5 s.)
    let steps = [
        0.4, 0.7, 1.0, 1.3, 1.7, 2.0, 2.3, 2.6, 3.0, 3.4, 4.0, 4.5, 5.0, 6.0,
    ];
    let mut worst = (0.0, 0.0, 0);
    for (step, late) in (steps.into_iter()).flat_map(|s| (1..10u32).map(move |l| (s, l))) {
        let (frames, _) = drive_frames(uneven, 700, step, 0.0, |tick, k| {
            let slow = 0.4 * (f64::from(tick) - 280.0).clamp(0.0, 100.0);
            Some(f64::from(tick) + slow + f64::from((k * 37) % late))
        });
        for frame in frames.iter().filter(|f| f.local > 60.0) {
            let at = frame.pose.expect("drawn").position;
            let way = DVec3::new(0.8, -0.6, 0.0);
            // (Off the line it goes along, or past its ends.)
            let off = (at - way * at.dot(way).clamp(0.0, 2.0)).length();
            if off > worst.0 {
                worst = (off, step, late);
            }
        }
    }
    let (off, step, late) = worst;
    assert!(
        off < 0.3,
        "{off} m off its way, frames of {step} ticks, up to {late} late"
    );
}

#[test]
fn what_the_client_moves_itself_stays_at_the_newest_snapshot() {
    // The load in the player's own hands: the client moves it on by what it steers, so past the
    // newest snapshot it is there, not run on, and comes back with nothing to blend away.
    let (mut sender, mut receiver) = (Sender::default(), Receiver::default());
    let mut playback = Playback::new(DT);
    playback.knows(vec![EntityId(1)]);
    let sent = |tick: u32| gliding(f64::from(tick) * DT);
    let mut tells = |tick: u32, receiver: &mut Receiver| {
        let both = [
            (EntityId(1), sent(tick), 1.0),
            (EntityId(2), sent(tick), 1.0),
        ];
        let bytes = sender.write(tick, 0, &both, (usize::MAX, &[]));
        receiver.read(&bytes).expect("a snapshot");
        sender.ack(tick);
    };
    for tick in (0..=20).step_by(2) {
        tells(tick, &mut receiver);
        playback.advance(2.0, &receiver);
    }
    let drawn = playback.advance(10.0, &receiver);
    assert!(drawn > 22.0, "run on past the newest: {drawn}");
    let from = |p: &Playback, r: &Receiver, id| p.sample(r)[&EntityId(id)].position;
    let newest = sent(20).position();
    assert!((from(&playback, &receiver, 1) - newest).length() < 1e-9);
    assert!((from(&playback, &receiver, 2) - newest).length() > 0.2);
    tells(30, &mut receiver);
    let drawn = playback.advance(0.0, &receiver);
    let off = |id| (from(&playback, &receiver, id) - gliding(drawn * DT).position()).length();
    assert!(off(1) < 2e-3, "{} m off the snapshots", off(1));
}
