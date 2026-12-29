//! What is put down on the ground and turned right round, there and on the bench (ADR-0144): with
//! the real tools of `--board`, through the whole client and server. (A bare handle turning on the
//! spot had passed all of it, and no player could turn a saw farther than two notches.)

use super::*;
use std::f64::consts::{PI, TAU};

/// The notches of the wheel that turn a thing right round.
const ROUND: i32 = 24;

/// How a tool was turned right round.
#[derive(Debug, Default)]
struct Turned {
    /// How far it came round (rad), and how far its middle went off its place at most (m, level).
    round: f64,
    strayed: f64,
    /// How far off it the hand was at most while it had it (m); how far it moved while the hand
    /// went to another place (m); how far the player went (m).
    off: f64,
    alone: f64,
    walked: f64,
}

impl Player {
    /// Takes the tool `word`, holds it over `at` with G, turns it by the wheel right round, three
    /// notches at a time, and lets go.
    fn right_round(&mut self, word: &str, at: DVec3, way: f64) -> Turned {
        let id = self.tool(word).0;
        let up = self.site.up();
        let mut turned = Turned::default();
        self.takes(word);
        self.taken(at);
        let camera = self.camera(at);
        self.view.grab_or_drop(&camera);
        assert!(self.view.holding.is_placing(), "{word} is put down");
        self.looks(at, 3.0);
        let pose = |p: &Self| p.view.session.connection.poses()[&id];
        let body = |p: &Self| p.view.session.connection.avatar().expect("avatar").position;
        let (stood, place) = (body(self), pose(self).position);
        let mut was = pose(self).orientation;
        for _ in 0..ROUND / 3 {
            self.view.holding.turns_round(3.0 * way);
            let mut still = 0;
            let mut last = std::time::Instant::now();
            let (began, mut lay) = (last, None);
            while still < 12 && began.elapsed().as_secs_f64() < 6.0 {
                std::thread::sleep(std::time::Duration::from_millis(10));
                let now = std::time::Instant::now();
                let dt = (now - std::mem::replace(&mut last, now)).as_secs_f64();
                self.slowest = self.slowest.max(dt);
                let (bones, work) = self.frame(at, dt);
                let work = work.expect("held");
                let now = pose(self);
                let by = now.orientation * was.inverse();
                let by = 2.0 * creeer_math::det::atan2(by.xyz().dot(up), by.w);
                turned.round += (by + PI).rem_euclid(TAU) - PI;
                was = now.orientation;
                let strayed = (now.position - place).reject_from(up).length();
                turned.strayed = turned.strayed.max(strayed);
                if work.shifts.is_some() {
                    let lay = *lay.get_or_insert(now.position);
                    turned.alone = turned.alone.max((now.position - lay).length());
                } else {
                    lay = None;
                    let rest = engineer().shapes()[0].rest(work.hold());
                    let off = (bones[5] * rest).position - work.grip.position;
                    turned.off = turned.off.max(off.length());
                }
                still = if self.view.holding.still_turns() {
                    0
                } else {
                    still + 1
                };
            }
        }
        turned.walked = (body(self) - stood).reject_from(up).length();
        self.view.holding.release_placing();
        self.looks(at, 2.0);
        assert_eq!(self.view.session.connection.own_load(), None, "{word}");
        turned
    }

    /// How many things there are: bodies, and what small ones lie on the ground.
    fn things(&self) -> usize {
        let c = &self.view.session.connection;
        c.kinds.len() + c.laid.len()
    }

    /// That, over again as long as the machine did not keep up, to be all right.
    fn turns_right_round(&mut self, word: &str, at: DVec3, way: f64) {
        let before = self.things();
        for left in (0..TRIES).rev() {
            self.slowest = 0.0;
            let t = self.right_round(word, at, way);
            println!("{word}: {t:.3?}, a frame of {:.3} s", self.slowest);
            assert!((t.round.abs() - TAU).abs() < 0.12, "{word}: {t:.3?}");
            assert_eq!(self.things(), before, "broken");
            assert!(t.walked < 0.05, "walked off: {t:.3?}");
            let good = t.off < 0.04 && t.alone < 0.02 && t.strayed < 0.1;
            if good || left == 0 || self.slowest < STALLED {
                assert!(good, "{word}: {t:.3?}");
                return;
            }
        }
    }
}

/// The saw, held over the bench, is turned right round by the wheel, the hand on it but while it
/// lies there and is taken by another place; and the player stands.
#[test]
fn a_saw_is_turned_right_round_on_the_bench() {
    let mut player = Player::new();
    let at = player.site.at(0.0, TOP_HEIGHT, -0.05);
    player.turns_right_round("bow saw", at, 1.0);
}

/// And over the ground, the player gone down to it.
#[test]
fn a_saw_is_turned_right_round_on_the_ground() {
    let mut player = Player::new();
    let at = player.site.at(0.2, 0.0, -1.7);
    player.turns_right_round("bow saw", at, -1.0);
}

/// And so is the knife, that lies slantwise in the fist.
#[test]
fn a_knife_is_turned_right_round_on_the_ground() {
    let mut player = Player::new();
    let at = player.site.at(0.2, 0.0, -1.7);
    player.turns_right_round("knife", at, 1.0);
}

/// A knife laid on the ground lies there as it was let go, though it is no body any more (G1.6);
/// and it too is taken up by the hand that has gone down to it.
#[test]
fn a_knife_on_the_ground_stays_as_it_lies_till_the_hand_has_it() {
    let mut player = Player::new();
    let up = player.site.up();
    let at = player.site.at(0.2, 0.0, -1.9);
    let id = player.tool("knife").0;
    let grip = player.view.session.connection.items[&id]
        .grip
        .expect("a grip");
    player.takes("knife");
    player.taken(at);
    let camera = player.camera(at);
    player.view.grab_or_drop(&camera);
    player.view.holding.release_placing();
    let mut handle = DVec3::ZERO;
    for _ in 0..80 {
        let c = &player.view.session.connection;
        if let Some(pose) = c.poses().get(&id) {
            handle = pose.position + pose.orientation * grip;
        }
        if !c.laid.is_empty() {
            break;
        }
        player.looks(at, 0.05);
    }
    let lies = |p: &Player| {
        let l = p.view.session.connection.laid.values().next()?;
        Some(l.centre + l.turn * l.grip.expect("a grip"))
    };
    let there = lies(&player).expect("small, it lies as scenery");
    let hop = (there - handle).length();
    player.stood = (player.view.session.connection.avatar().expect("avatar")).position;
    player.looks(there, 0.6);
    let camera = player.camera(there);
    player.view.grab_or_drop(&camera);
    let (began, mut was) = (std::time::Instant::now(), std::time::Instant::now());
    let (mut had, mut alone) = (0.0, 0.0f64);
    while player.view.holding.is_taking() && began.elapsed().as_secs_f64() < 5.0 {
        std::thread::sleep(std::time::Duration::from_millis(8));
        let now = std::time::Instant::now();
        let dt = (now - std::mem::replace(&mut was, now)).as_secs_f64();
        let (bones, work) = player.frame(there, dt);
        let Some(work) = work.filter(|_| had == 0.0) else {
            continue;
        };
        let c = &player.view.session.connection;
        let body = c.own_load().and_then(|id| {
            let pose = *c.poses().get(&id)?;
            Some(pose.position + pose.orientation * c.items.get(&id)?.grip?)
        });
        let is = body.or_else(|| lies(&player)).unwrap_or(there);
        let rest = engineer().shapes()[0].rest(work.hold());
        if ((bones[5] * rest).position - is).length() < 0.03 {
            had = began.elapsed().as_secs_f64();
        } else {
            alone = alone.max((is - there).length());
        }
    }
    println!("knife: hopped {hop:.4} m to lie; had after {had:.2} s, moved {alone:.4} m before");
    let c = &player.view.session.connection;
    assert_eq!(
        c.own_load().map(|id| c.items[&id].word.as_str()),
        Some("knife")
    );
    assert!(hop < 0.012, "it hopped {hop:.3} m as it came to rest");
    assert!(
        had > 0.4 && alone < 0.01,
        "flew up: {alone:.3} m by {had:.2} s"
    );
    assert!((there - at).dot(up).abs() < 0.1);
}

/// G with nothing within reach where they look: the saw is laid on the ground before the player,
/// in the hand till it lies there, not dropped from the hip; and from there it is taken up by the
/// hand that has gone down to it, not flown up into it.
#[test]
fn a_saw_is_laid_on_the_ground_and_taken_from_it_by_the_hand() {
    let mut player = Player::new();
    let up = player.site.up();
    let far = player.site.at(3.0, 1.6, -8.0);
    let id = player.tool("bow saw").0;
    player.takes("bow saw");
    player.taken(far);
    let camera = player.camera(far);
    player.view.grab_or_drop(&camera);
    assert!(player.view.holding.is_placing(), "laid, not let go");
    player.view.holding.release_placing();
    let (mut last, mut off) = (None, 0.0f64);
    for _ in 0..60 {
        let c = &player.view.session.connection;
        if c.own_load().is_none() {
            break;
        }
        last = player.view.holding.puts_at();
        off = off.max(player.looks(far, 0.1).0);
    }
    let c = &player.view.session.connection;
    assert_eq!(c.own_load(), None, "let go");
    let (me, lies) = (
        c.avatar().expect("avatar").position,
        c.poses()[&id].position,
    );
    let feet = me - up * creeer_sim::character::heights().0;
    let (away, over) = ((lies - me).reject_from(up).length(), (lies - feet).dot(up));
    println!("saw: {off:.3} m off the hand, lies {away:.3} m off, {over:.3} m over the ground");
    assert!(
        (0.35..0.8).contains(&away) && over.abs() < 0.1,
        "lies there"
    );
    assert!((last.expect("a place").0 - lies).length() < 0.05, "fell");
    player.stood = me;
    let took = player.takes("bow saw");
    println!(
        "from the ground: {took:.3?}, a frame of {:.3} s",
        player.slowest
    );
    let c = &player.view.session.connection;
    assert_eq!(c.own_load(), Some(id));
    assert!(took.had > 0.4 && took.alone < 0.01, "flew up: {took:.3?}");
    assert!(took.off < 0.04 || player.slowest > STALLED, "{took:.3?}");
}
