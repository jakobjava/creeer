//! Whole builds played with direct spatial hold (ADR-0036 redesign), lossless and over 100 ms
//! each way: two 3 m poles carried and laid across a trench, a pole carried steadily before the
//! chest, and a rail lifted out from under two heavy poles.

use super::builder::{Builder, looking, pole};
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::reach;

impl Builder {
    /// Carries what is held to within `within` m (level) of `to`, looking level the way she
    /// walks (up to 3 m/s), turning the held orientation horizontally with her heading just as
    /// `holding.rs` does.
    fn carry_to(&mut self, to: DVec3, within: f64) {
        let mut prev_heading: Option<DVec3> = None;
        for _ in 0..600 {
            let me = self.game.clients[0]
                .0
                .avatar()
                .map_or(self.game.avatar(0), |a| a.position);
            let way = (to - me).reject_from(self.up);
            if way.length() < within {
                break;
            }
            let speed = (way.length() * 1.5).clamp(0.3, 2.5);
            let fwd = way.normalize();
            if let Some(prev) = prev_heading {
                let angle = prev.angle_between(fwd) * self.up.dot(prev.cross(fwd)).signum();
                self.orient = (DQuat::from_axis_angle(self.up, angle) * self.orient).normalize();
            }
            prev_heading = Some(fwd);
            let view = looking(fwd, self.up);
            self.hold_in_view(view, fwd * speed, 1);
        }
        let view = looking(self.east, self.up);
        if let Some(prev) = prev_heading {
            let angle = prev.angle_between(self.east) * self.up.dot(prev.cross(self.east)).signum();
            self.orient = (DQuat::from_axis_angle(self.up, angle) * self.orient).normalize();
        }
        self.hold_in_view(view, DVec3::ZERO, 60);
    }
}

/// Where a pole lies: its two ends (its nodes' farthest along its long axis).
fn ends(b: &Builder, id: creeer_net::entity::EntityId) -> (DVec3, DVec3) {
    let w = &b.game.server.world;
    let s = &w.world.bodies[w.index(id).expect("there")].structure;
    let (p, q) = (s.position[0], s.orientation[0]);
    (p - q * DVec3::X * 1.5, p + q * DVec3::X * 1.5)
}

/// Two 3 m poles taken, carried to a 1.5 m trench, aligned across, pushed out over the gap and
/// lowered onto both banks, then let go.
fn two_poles_across(link: Option<creeer_net::link::Conditions>) -> Vec<(f64, f64, f64, f64)> {
    let mut b = Builder::over(link);
    let (east, north, up) = (b.east, b.north, b.up);
    let start = b.game.avatar(0);
    let at = |b: &Builder, e: f64, n: f64| {
        (b.game.server.world).ground_under(start + east * e + north * n)
    };
    let (a, c) = (at(&b, 5.5, -3.0), at(&b, 5.5, 3.0));
    (b.game.server.world.terrain).edit(creeer_terrain::edits::Edit::Dig(
        creeer_terrain::edits::Brush::Capsule {
            a: a - up * 0.3,
            b: c - up * 0.3,
            radius: 0.8,
        },
    ));
    let poles = [
        b.lay(
            pole(3.0, 0.06),
            at(&b, 0.0, 1.6),
            (east + north).normalize(),
        ),
        b.lay(pole(3.0, 0.06), at(&b, 0.5, 2.2), north),
    ];
    b.game.run(60, super::still);
    let mut out = Vec::new();
    for (pole, n) in poles.into_iter().zip([0.0, 0.8]) {
        b.step_towards(b.centre(pole), 1.2);
        b.take(pole);
        b.dist = 1.6;
        // Stop 0.7 m short of the trench's rounded rim (4.0 E), even over a 200 ms RTT link.
        b.carry_to(at(&b, 3.3, n), 0.15);
        b.align_long_to(east);
        // Finish aligning in front of the chest, then extend over the gap and lower onto both banks.
        b.hold_in_view(looking(east, up), DVec3::ZERO, 60);
        // Supports near the pole's ends (±1.4 m of its 3 m), not ±1.2 m: laid gently on the
        // rim crests at ±1.2 m the second pole bridges between them and its ends cantilever
        // 0.19-0.21 m over the ground falling away past the trench (measured), failing "on
        // both banks" at its ends. On supports near its ends it rests on them there, as laid.
        let bank_mid = 0.5 * (at(&b, 4.1, n) + at(&b, 6.9, n));
        // Each hold stops once the pole is there and across the gap (the counts are the old
        // fixed ones, as caps; the angle is far inside the asserted 10°).
        let aligned = |b: &Builder, at: DVec3, tol: f64| {
            let w = &b.game.server.world;
            let q = w.world.bodies[w.index(pole).expect("there")]
                .structure
                .orientation[0];
            b.settled_at(pole, at, tol) && (q * DVec3::X).dot(east).abs() > 0.998
        };
        let held = bank_mid + up * 0.25;
        b.hold_centre_until(held, DVec3::ZERO, 60, |b| aligned(b, held, 0.03));
        let lowered = bank_mid + up * 0.06;
        b.hold_centre_until(lowered, DVec3::ZERO, 120, |b| aligned(b, lowered, 0.02));
        b.game.clients[0]
            .0
            .command(creeer_net::message::Command::Drop);
        // Settling takes its time laid gently (the old helper overshot by up to 0.40 m and
        // dropped the poles from that height, bouncing them to sleep inside 180 ticks): the
        // second pole comes to rest on the banks slowly, rolling a little on the rim as it
        // settles under the carried-spring friction (ADR-0005), and sleeps at about tick
        // 570 after the drop (measured; the slow link's sleeps within 90). Twelve seconds
        // lets both links come to the same rest the assertion below asks (on both banks, at
        // rest): run to that rest — asleep and under the asserted speed — capped at twelve
        // seconds, so a pole that never settles fails exactly as a fixed wait would leave it.
        for _ in 0..720 {
            b.game.run(1, super::still);
            let w = &b.game.server.world;
            let body = &w.world.bodies[w.index(pole).expect("there")];
            if body.sleep.asleep && body.structure.velocity[0].length() < 0.01 {
                break;
            }
        }
        let (e0, e1) = ends(&b, pole);
        let over = |e: DVec3| (e - b.game.server.world.ground_under(e)).dot(up);
        let across = creeer_math::det::acos(((e1 - e0).normalize().dot(east)).abs().min(1.0));
        let w = &b.game.server.world;
        let speed = w.world.bodies[w.index(pole).expect("there")]
            .structure
            .velocity[0]
            .length();
        out.push((over(e0), over(e1), across.to_degrees(), speed));
    }
    out
}

#[test]
fn two_poles_carried_and_laid_across_a_gap() {
    for link in [None, Some(super::held_view::slow())] {
        let laid = two_poles_across(link);
        eprintln!(
            "{}: {laid:?}",
            if link.is_some() { "slow" } else { "lossless" }
        );
        for (e0, e1, across, speed) in laid {
            assert!(
                e0.abs() < 0.15 && e1.abs() < 0.15,
                "on both banks: {e0} {e1}"
            );
            assert!(across < 10.0 && speed < 0.01, "{across}° {speed} m/s");
        }
    }
}

#[test]
fn a_pole_taken_from_the_ground_is_carried_level_before_the_chest() {
    let mut b = Builder::new();
    let (east, north, up) = (b.east, b.north, b.up);
    let lies = b.ground(0.0, 1.6);
    let id = b.lay(pole(3.0, 0.06), lies, (east + north).normalize());
    b.game.run(60, super::still);
    b.take(id);
    let level = looking(east, up);
    let (yaw, tilt) = b.game.clients[0].0.held_turn(level).expect("held");
    assert!(
        (yaw.to_degrees() + 45.0).abs() < 3.0 && tilt.abs() < 0.05,
        "as it lay: {yaw} {tilt}"
    );
    let (mut tilted, mut above, mut ahead) = (0.0f64, f64::MIN, (f64::MAX, f64::MIN));
    for tick in 0..300u32 {
        let walk = if (60..140).contains(&tick) {
            east * 3.0
        } else {
            DVec3::ZERO
        };
        b.hold_in_view(level, walk, 1);
        let w = &b.game.server.world;
        let s = &w.world.bodies[w.index(id).expect("there")].structure;
        let (p, q) = (s.position[0], s.orientation[0]);
        tilted = tilted.max(creeer_math::det::asin(
            (q * DVec3::X).dot(up).abs().min(1.0),
        ));
        // Once brought from north of her into position ahead of her (about 1.5 s at 2 m/s),
        // it rides steadily in front of her chest while walking.
        if tick >= 90 {
            let d = p - reach::eye(b.game.avatar(0), up);
            above = above.max(d.dot(up));
            ahead = (ahead.0.min(d.dot(east)), ahead.1.max(d.dot(east)));
        }
    }
    eprintln!(
        "tilted {:.1}°, at most {above:.2} m from the eyes' height, {ahead:?} ahead",
        tilted.to_degrees()
    );
    assert!(
        w_held(&b) && tilted.to_degrees() < 2.0,
        "level: {}°",
        tilted.to_degrees()
    );
    // Carried below the eye line (upper chest) and rock-steady while walking.
    assert!(
        above < -0.15 && ahead.1 - ahead.0 < 0.1,
        "below the eyes, steady: {above} {ahead:?}"
    );
    let walked = (b.game.avatar(0) - lies).dot(east);
    assert!(walked > 3.7, "walked {walked} m with it");
}

#[test]
fn a_part_taken_from_under_others_lifts_clear_when_raised() {
    let mut b = Builder::new();
    let (east, north, up) = (b.east, b.north, b.up);
    let rail = b.lay(pole(2.0, 0.03), b.ground(0.0, -1.0), east);
    b.game.run(30, super::still);
    for along in [-0.6, 0.6] {
        let at = b.centre(rail) + east * along + north * 1.0 + up * 0.1;
        b.lay(pole(3.0, 0.06), at, north);
    }
    b.game.run(120, super::still);
    let start = b.centre(rail);
    b.take(rail);
    // Raising it upward lifts it clear out from under the poles, then it moves where placed.
    b.hold_centre(start + up * 0.45, DVec3::ZERO, 60);
    let rose = (b.centre(rail) - start).dot(up);
    let aim = b.ground(1.5, 0.0);
    b.hold_centre(aim + up * 0.05, DVec3::ZERO, 120);
    let off = (b.centre(rail) - aim).reject_from(up).length();
    eprintln!("rose {rose:.2} m, placed {off:.2} m from aim");
    assert!(rose > 0.25, "lifted clear: {rose} m");
    assert!(off < 0.3, "placed where aimed: {off} m");
}

fn w_held(b: &Builder) -> bool {
    b.game.server.world.carried(b.ada).is_some()
}
