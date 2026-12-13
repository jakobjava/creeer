use super::frame_ticks;
use creeer_math::glam::DVec3;
use creeer_server::client::Status;

/// At 144 frames a second against 60 ticks: every tick comes once at its moment, and the
/// time passed adds up to the frames'.
#[test]
fn each_tick_comes_at_its_moment_within_its_frame() {
    let (dt, tick) = (1.0 / 144.0, 1.0 / 60.0);
    let (mut behind, mut clock, mut ticks) = (0.0, 0.0, Vec::new());
    for _ in 0..1440 {
        let (to_each, after, next) = frame_ticks(behind, dt);
        for to in to_each {
            clock += to;
            ticks.push(clock);
        }
        clock += after;
        behind = next;
    }
    assert!((clock - 10.0).abs() < 1e-9, "{clock}");
    assert_eq!(ticks.len(), 600);
    for (k, t) in ticks.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let due = (k + 1) as f64 * tick;
        assert!((t - due).abs() < 1e-9, "tick {k} at {t}, due {due}");
    }
    // A slow frame catches up at most a quarter of a second.
    assert_eq!(frame_ticks(0.0, 2.0).0.len(), 15);
}

/// m1 (audit-client): ticks deferred by the catch-up cap are owed, not dropped.
/// `behind` already over three ticks (the debt a capped frame left) makes those
/// three ticks due at once next frame, with no negative or non-finite step.
#[test]
fn catch_up_cap_defers_ticks_instead_of_dropping_them() {
    let tick = 1.0 / 60.0;
    let (to_each, after, next) = frame_ticks(3.0 * tick, 0.0);
    assert_eq!(
        to_each.len(),
        3,
        "the three owed ticks are due: {to_each:?}"
    );
    assert!(
        to_each.iter().all(|t| t.is_finite() && *t >= 0.0),
        "no negative step: {to_each:?}"
    );
    assert!(after.is_finite() && next.is_finite());
    // And the debt stays bounded: a quarter second owed plus a quarter second
    // of new frame is half a second of ticks, never more.
    let (many, _, _) = frame_ticks(10.0, 1.0);
    assert!(
        many.len() <= 31,
        "bounded debt, not unbounded: {}",
        many.len()
    );
}

/// M1 (audit-client): when the server end goes away the client says so and stops
/// stepping its prediction on local input.
#[test]
fn a_closed_connection_is_told_and_stops_sending_inputs() {
    use super::PlanetSession;
    let (mut session, _terrain) = PlanetSession::singleplayer(false).expect("a game");
    let zero = (DVec3::ZERO, false, DVec3::ZERO);
    let joined = std::time::Instant::now();
    while session.connection.status() != &Status::Joined {
        assert!(
            joined.elapsed() < std::time::Duration::from_secs(15),
            "never joined"
        );
        session.update(0.01, zero);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(session.connection.status(), &Status::Joined, "joined first");
    // The hosted server thread stops: its end of the memory link goes away.
    session.host = None;
    let avatar = session.connection.avatar().expect("avatar");
    let up = avatar.position.normalize();
    let walk = DVec3::X.reject_from(up).normalize_or_zero() * 3.0;
    for _ in 0..120 {
        session.update(1.0 / 60.0, (walk, false, DVec3::ZERO));
        if matches!(session.connection.status(), Status::Closed(_)) {
            break;
        }
    }
    assert!(
        matches!(session.connection.status(), Status::Closed(_)),
        "the close is seen: {:?}",
        session.connection.status()
    );
    let still = session.connection.avatar().expect("avatar");
    for _ in 0..30 {
        session.update(1.0 / 60.0, (walk, false, DVec3::ZERO));
    }
    let after = session.connection.avatar().expect("avatar");
    assert!(
        session.disconnected().is_some_and(|why| !why.is_empty()),
        "the disconnect is told (HUD state): {:?}",
        session.disconnected()
    );
    assert_eq!(
        after.position, still.position,
        "no further prediction steps on a closed connection"
    );
    assert_eq!(after.orientation, still.orientation);
}
