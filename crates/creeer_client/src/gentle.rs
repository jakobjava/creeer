//! What the hands hold is moved as arms move it (ADR-0161). Where it is to be is told in many ways
//! (carried, held out, put down, brought to a vice), and from one to the next that place leaps; what
//! is held does not: it sets off gently, goes no faster than a hand does at ease, slows down before
//! it is there, and takes longer the heavier it is. What already goes on at a steady way is followed
//! without lag. (Asked to be there at once, a board of 1 kg flew off the bench at 5 m/s, with nine
//! times its own weight. The user, 2026-12-29: "it seems to yank things".)

use super::Holding;
use creeer_math::{
    det,
    glam::{DQuat, DVec3},
};
use creeer_net::{entity::EntityId, message::Hold};
use creeer_server::Connection;
use creeer_sim::solid::SolidBody;
use std::time::Instant;

/// No faster than this does a hand at ease go after where it is to be (m/s, rad/s): arm movements of
/// half a metre peak at about 1 m/s.
const FAST: f64 = 1.3;
const SPINS: f64 = 4.0;
/// What a hand at ease pushes with to set something going or stop it (N), beside the weight it bears;
/// and what of the arm goes along (kg).
const PUSHES: f64 = 45.0;
const ARM: f64 = 3.5;
/// It is turned so much harder than it is moved (rad/s² per m/s²).
const TURNED: f64 = 4.0;
/// It slows down with so much of that, to stop where it is to be, and settles there so soon (1/s).
const BRAKES: f64 = 0.6;
const SETTLES: f64 = 14.0;
/// Where it is to be goes on its way no faster than this (m/s, rad/s): what does leaps.
const LEAPS: (f64, f64) = (1.6, 4.5);
/// What goes on faster than that is caught up with at so much more than its speed.
const CATCHES: f64 = 1.2;
/// How soon it is known how fast that goes (1/s).
const LEARNS: f64 = 25.0;
/// A longer frame counts as this, reckoned in steps no longer than that (s).
const FRAME: f64 = 0.05;
const STEP: f64 = 1.0 / 240.0;

/// How what is held is moved.
#[derive(Clone, Copy, Debug)]
pub(super) struct Gentle {
    of: EntityId,
    /// Where it is asked to be (off the body, m) and how turned, and how that goes (m/s, rad/s).
    at: DVec3,
    turn: DQuat,
    goes: DVec3,
    spins: DVec3,
    /// Where it was to be a frame ago, and how that went.
    to: (DVec3, DQuat),
    went: (DVec3, DVec3),
    /// Drawn in from where it lay: that place goes there by a way of its own and stops dead, and is
    /// not gone along with. (Going along, a thing picked up was 12 cm in the belly and came back.)
    comes: bool,
    last: Instant,
}

/// The turn that takes `from` to `to`, about its axis (rad).
fn between(from: DQuat, to: DQuat) -> DVec3 {
    let by = to * from.inverse();
    let by = if by.w < 0.0 { -by } else { by };
    by.normalize().to_scaled_axis()
}

/// How `goes` changes in `dt` for what is `off` its place, which goes `went`: no faster after it than
/// `fast`, with no more than `hard`.
fn after(goes: DVec3, off: DVec3, went: DVec3, (fast, hard): (f64, f64), dt: f64) -> DVec3 {
    let far = off.length();
    let speed = (SETTLES * far)
        .min(fast)
        .min((2.0 * BRAKES * hard * far).sqrt());
    let want = went + off * (speed / far.max(1e-9));
    // (Catching up with what goes on, not much faster than that.)
    let want = want.clamp_length_max(fast.max(CATCHES * went.length()));
    goes + (want - goes).clamp_length_max(hard * dt)
}

/// The same with how high it is apart from how far aside: stopped going up, whatever it is steered
/// round by at the same time. (With one strength for both, a block of 25 kg drawn to the body by one
/// who looked about went on past the chest and over their head; measured 2026-12-30.)
fn rises(goes: DVec3, off: DVec3, went: DVec3, up: DVec3, most: (f64, f64), dt: f64) -> DVec3 {
    let part = |v: DVec3| v.project_onto(up);
    after(part(goes), part(off), part(went), most, dt)
        + after(
            goes - part(goes),
            off - part(off),
            went - part(went),
            most,
            dt,
        )
}

impl Gentle {
    /// At `at` off the body, turned `turn`, at rest there.
    pub(super) fn at(of: EntityId, at: DVec3, turn: DQuat) -> Self {
        Self {
            of,
            at,
            turn,
            goes: DVec3::ZERO,
            spins: DVec3::ZERO,
            to: (at, turn),
            went: (DVec3::ZERO, DVec3::ZERO),
            comes: false,
            last: Instant::now(),
        }
    }

    /// `hold` for what weighs `mass` (kg), as a hand gets it there; `with` is how the body has turned
    /// since (it is carried round with it), `up` its up.
    pub(super) fn hold(&mut self, hold: Hold, mass: f64, with: DQuat, up: DVec3) -> Hold {
        let now = Instant::now();
        let dt = (now - std::mem::replace(&mut self.last, now)).as_secs_f64();
        self.goes_on((hold.offset, hold.turn), mass, (with, up), dt);
        Hold {
            offset: self.at,
            turn: self.turn,
            ..hold
        }
    }

    fn goes_on(&mut self, to: (DVec3, DQuat), mass: f64, body: (DQuat, DVec3), dt: f64) {
        let (with, up) = body;
        (self.at, self.goes) = (with * self.at, with * self.goes);
        (self.turn, self.spins) = ((with * self.turn).normalize(), with * self.spins);
        let was = (with * self.to.0, with * self.to.1);
        self.to = to;
        if dt <= 0.0 {
            return;
        }
        let part = 1.0 - det::exp(-LEARNS * dt);
        let learn = |known: DVec3, by: DVec3, leaps: f64| {
            let is = by / dt;
            let is = if self.comes || is.length() > leaps {
                DVec3::ZERO
            } else {
                is
            };
            known.lerp(is, part)
        };
        self.went = (
            learn(with * self.went.0, to.0 - was.0, LEAPS.0),
            learn(with * self.went.1, between(was.1, to.1), LEAPS.1),
        );
        let hard = PUSHES / (ARM + mass.max(0.0));
        let mut left = dt.min(FRAME);
        while left > 1e-9 {
            let dt = left.min(STEP);
            left -= dt;
            self.goes = rises(self.goes, to.0 - self.at, self.went.0, up, (FAST, hard), dt);
            self.at += self.goes * dt;
            let off = between(self.turn, to.1);
            self.spins = after(self.spins, off, self.went.1, (SPINS, TURNED * hard), dt);
            self.turn = (DQuat::from_scaled_axis(self.spins * dt) * self.turn).normalize();
        }
    }
}

impl Holding {
    /// `hold` as arms get what is in hand there; it goes round with `round` (level; none: with nothing).
    pub(super) fn gently(&mut self, hold: Hold, round: DVec3, c: &Connection) -> Hold {
        let (Some(me), Some(load)) = (c.avatar(), c.own_load()) else {
            self.gentle = None;
            return hold;
        };
        let up = me.position.normalize();
        // (On its way in from where it lay it is told off the ground there, not off the body.)
        let comes = self.lift.as_ref().is_some_and(super::lifting::Lift::comes);
        let round = if comes { DVec3::ZERO } else { round };
        let (mut g, was) = match self.gentle {
            Some(g) if g.0.of == load => g,
            _ => {
                // (From where it is when it is taken.)
                let Some(pose) = c.poses().get(&load).copied() else {
                    return hold;
                };
                (
                    Gentle::at(load, pose.position - me.position, pose.orientation),
                    DVec3::ZERO,
                )
            }
        };
        g.comes = comes;
        let with = if round == DVec3::ZERO || was == DVec3::ZERO {
            DQuat::IDENTITY
        } else {
            DQuat::from_axis_angle(
                up,
                was.angle_between(round) * up.dot(was.cross(round)).signum(),
            )
        };
        let mass = (c.solids.get(&load).map(SolidBody::mass))
            .or_else(|| c.items.get(&load).map(|l| l.mass));
        let hold = g.hold(hold, mass.unwrap_or(1.0), with, up);
        self.gentle = Some((g, round));
        hold
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 60.0;
    const STILL: (DQuat, DVec3) = (DQuat::IDENTITY, DVec3::Y);

    /// Where it is to be swung from side to side all the while, a heavy thing raised is stopped as
    /// high as it is to be.
    #[test]
    fn swung_about_on_its_way_up_it_goes_no_higher_than_asked() {
        for mass in [0.5, 8.0, 25.0, 60.0] {
            let mut g = Gentle::at(EntityId(1), DVec3::ZERO, DQuat::IDENTITY);
            let mut most = 0.0_f64;
            for k in 0..480 {
                let (aside, _) = det::sin_cos(f64::from(k) * DT * 5.2);
                let to = DVec3::new(0.3 * aside, 1.0, 0.0);
                g.goes_on((to, DQuat::IDENTITY), mass, STILL, DT);
                most = most.max(g.at.y);
            }
            assert!(most > 0.99 && most < 1.002, "{mass} kg: {most} m up of 1");
        }
    }

    /// The fastest, the hardest and how long till it is there, brought `far` (m) and turned `round`.
    fn brought(mass: f64, far: f64, round: f64) -> (f64, f64, f64) {
        let to = (DVec3::X * far, DQuat::from_rotation_y(round));
        let mut g = Gentle::at(EntityId(1), DVec3::ZERO, DQuat::IDENTITY);
        let (mut fast, mut hard, mut there) = (0.0_f64, 0.0_f64, 0.0);
        for k in 0..600 {
            let was = g.goes;
            g.goes_on(to, mass, STILL, DT);
            fast = fast.max(g.goes.length());
            hard = hard.max((g.goes - was).length() / DT);
            assert!(g.at.x < far + 2e-3, "past it: {}", g.at.x);
            if (g.at - to.0).length() > 5e-3 || g.turn.angle_between(to.1) > 0.02 {
                there = f64::from(k) * DT;
            }
        }
        (fast, hard, there)
    }

    #[test]
    fn it_sets_off_and_stops_gently_and_slower_the_heavier_it_is() {
        for (mass, most) in [(0.1, 1.2), (1.0, 1.3), (12.0, 2.0)] {
            let (fast, hard, there) = brought(mass, 0.7, 1.5);
            println!("{mass} kg: {fast:.2} m/s, {hard:.1} m/s2, there in {there:.2} s");
            assert!(fast <= FAST + 1e-9 && hard <= PUSHES / (ARM + mass) + 1e-9);
            assert!(there < most, "{mass} kg took {there} s");
        }
        assert!(brought(12.0, 0.7, 0.0).2 > brought(0.1, 0.7, 0.0).2);
    }

    /// Drawn in from where it lay in less than half a second, it stops where it is carried.
    #[test]
    fn what_is_picked_up_is_not_drawn_past_where_it_is_carried() {
        for mass in [0.1, 1.0, 5.0, 12.0, 25.0] {
            for far in [0.15, 0.3, 0.6, 1.0] {
                let mut g = Gentle::at(EntityId(1), DVec3::ZERO, DQuat::IDENTITY);
                g.comes = true;
                let mut most = 0.0_f64;
                for k in 1..240 {
                    let part = (f64::from(k) * DT / 0.45).min(1.0);
                    let to = (DVec3::X * far * part, DQuat::IDENTITY);
                    g.goes_on(to, mass, STILL, DT);
                    most = most.max(g.at.x);
                }
                assert!((most - far).abs() < 2e-3, "{mass} kg: {most} m, not {far}");
            }
        }
    }

    /// Where it is to be goes on steadily, it is there with it; carried round with the body, it stays
    /// where it is before it.
    #[test]
    fn what_goes_on_steadily_is_followed_without_lag() {
        let mut g = Gentle::at(EntityId(1), DVec3::ZERO, DQuat::IDENTITY);
        let mut to = DVec3::ZERO;
        for k in 0..120 {
            to += DVec3::Z * (0.8 * DT * (f64::from(k) / 20.0).min(1.0));
            g.goes_on((to, DQuat::IDENTITY), 1.0, STILL, DT);
            assert!(
                (g.at - to).length() < 0.02,
                "{} m behind",
                (g.at - to).length()
            );
        }
        let mut g = Gentle::at(EntityId(1), DVec3::X * 0.4, DQuat::IDENTITY);
        let step = DQuat::from_rotation_y(0.08);
        let mut to = (DVec3::X * 0.4, DQuat::IDENTITY);
        for _ in 0..60 {
            to = (step * to.0, (step * to.1).normalize());
            g.goes_on(to, 1.0, (step, DVec3::Y), DT);
            assert!((g.at - to.0).length() < 1e-6);
        }
    }
}
