//! Working wood with a blade in hand (ADR-0129, docs/milestones/one-board-plan.md): a click on
//! the wood leans in close and lays the blade there. Then the mouse is the hand: it slides the
//! blade over the wood, the wheel turns it, and with the button held it draws it to and fro. A
//! dashed line shows where it will cut until it does. The server cuts (`Command::Stroke`), only
//! where the blade is; here is where it is and how it feels.
//!
//! A point is a blade without length (`work_point.rs`): the mouse draws its line.
//!
//! TO ADD A TOOL: its item tells its blade (`ItemLook::edge`); nothing here names one.

use crate::animate::Work;
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::message::DrawnEdge;
use creeer_server::Connection;
use creeer_sim::reach;

#[path = "work_wood.rs"]
mod wood;
use wood::{Lie, hit_from_above};
#[path = "work_frame.rs"]
mod frame;
#[path = "work_push.rs"]
mod push;
use push::Push;
#[path = "work_point.rs"]
mod point;
use point::Point;
#[cfg(test)]
pub(crate) use point::{EYES_POINT, STILL, point_turn, round_in_hand};

/// How far the hand goes a pixel of the mouse: laying the blade, and drawing it (m).
const LAYING: f64 = 0.22e-3;
const DRAWING: f64 = 0.45e-3;
/// The wheel's turn of the blade a notch (rad: two degrees).
const NOTCH: f64 = 0.035;
/// How fast the blade is drawn at most, and how closely it follows the hand (m/s, 1/s): its
/// weight and its teeth in the wood.
const FASTEST: f64 = 1.6;
const FOLLOWS: f64 = 16.0;
/// How much of the blade is kept off the work at its ends (m).
const ENDS: (f64, f64) = (0.10, 0.05);
/// How far the hand goes sideways before the blade leaves its kerf (m), and how deep a kerf
/// holds it (m).
const LIFTS: f64 = 0.012;
const HOLDS: f64 = 1.0e-3;
/// The least told of a stroke at once (m), and how often (server's ticks).
const TOLD: f64 = 2.0e-3;
const EVERY: f64 = 3.0;
/// Where the eyes are from the work leaned in to it (m: off it, back from it, to the left).
const EYES: DVec3 = DVec3::new(0.34, 0.22, 0.19);
/// Where the body stands to it (m: back from it, and to the left, the right shoulder behind the
/// blade), how fast it steps there (m/s), for how long at most (s), and how far along the wood
/// the work goes before it steps again (m).
const STANDS: (f64, f64) = (0.62, 0.18);
const STEPS: f64 = 1.1;
const STEPPING: f64 = 1.5;
const AGAIN: f64 = 0.15;
/// The same with a blade that is pushed, its handle short: nearer, looking down on it, and more
/// so on a face that stands upright. The eyes go there once the feet are as near as this (m).
const EYES_PUSHED: DVec3 = DVec3::new(0.32, 0.20, 0.08);
const EYES_UPRIGHT: DVec3 = DVec3::new(0.25, 0.25, 0.20);
const BY_IT: f64 = 0.2;
const STANDS_PUSHED: (f64, f64) = (0.45, 0.14);
/// How high over the wood the blade is held until it is drawn (m): the line shows under it.
const OVER: f64 = 0.015;
/// How far to the right of the eyes the right arm comes from (m).
const ASIDE: f64 = 0.25;
/// How long leaning in and straightening up take (s), and how soon the eyes follow along (1/s).
const LEANS: f64 = 0.35;
const LOOKS_ALONG: f64 = 2.5;

/// A tool in hand with a blade to draw, and where it is held.
#[derive(Clone, Copy, Debug)]
struct Blade {
    edge: DrawnEdge,
    grip: DVec3,
    radius: f64,
    /// How far beyond the grip its handle goes, toward what it works with (m).
    front: f64,
}

impl Blade {
    /// Whether it is a point: an edge without length.
    fn is_point(&self) -> bool {
        self.edge.length <= 0.0
    }
}

/// At work: where the blade is (the world).
#[derive(Clone, Debug)]
struct At {
    blade: Blade,
    lie: Lie,
    /// The way the player faced it (level on the wood): what the mouse's up is.
    facing: DVec3,
    /// The place on the blade's length that is on the work (m from its middle, forward), and
    /// where the hand means it.
    place: f64,
    meant: f64,
    held: bool,
    /// How deep its kerf is, drawn (m), and as the wood has it (none: no wood under it).
    sunk: f64,
    deep: Option<f64>,
    /// Drawn since last told (m), and when that was.
    drawn: f64,
    told: f64,
    /// How far sideways the hand has gone with the blade in its kerf (m).
    aside: f64,
    /// How a blade that is pushed lies and goes (a saw is drawn along itself: none).
    push: Option<Push>,
    /// How a point is held and where it goes, if it is one.
    point: Option<Point>,
    /// Where the left hand holds the wood down.
    steadied: Option<DVec3>,
    /// Where the eyes look.
    watched: DVec3,
    /// How far the blade is held off the wood (m).
    over: f64,
    /// Stepping to where it is worked from: how long yet (s), and where the work was then.
    stepping: f64,
    stood_to: DVec3,
    centre: DVec3,
}

/// The work under way, if any.
#[derive(Clone, Debug, Default)]
pub struct WorkView {
    at: Option<At>,
    leaving: bool,
    leant: f64,
    /// The way they looked before.
    from: Option<DVec3>,
    /// Where the drawn head's eyes are, which lean in from there and come back to it.
    pub head: Option<DVec3>,
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn blade_in_hand(c: &Connection) -> Option<Blade> {
    let look = c.items.get(&c.own_load()?)?;
    let grip = look.grip?;
    Some(Blade {
        edge: look.edge?,
        grip,
        radius: crate::people_held::haft(&look.parts, grip),
        front: crate::people_held::front(&look.parts, grip),
    })
}

/// A hand on a tool's handle at `at`, the tool turned `turn`: the handle, the tool's x, is along
/// the hand's y, and its working end, its y, along the hand's z (`people_held::in_hand`).
pub(crate) fn gripped(at: DVec3, turn: DQuat, radius: f64) -> Work {
    let hand = DQuat::from_mat3(&DMat3::from_cols(DVec3::Z, DVec3::X, DVec3::Y));
    Work {
        grip: Frame64::new(at, (turn * hand).normalize()),
        radius,
        pinched: None,
        slant: false,
        round: 0.0,
        bound: None,
        comes: None,
        hangs: None,
        leans: None,
        rests: None,
    }
}

impl At {
    /// Whether it is worked close to the eyes, its handle short: a blade that is pushed, a point.
    fn close(&self) -> bool {
        self.push.is_some() || self.point.is_some()
    }

    /// Where the blade is: on its kerf's floor, or held over the wood.
    fn touches(&self) -> DVec3 {
        self.lie.on + self.lie.into * (self.sunk - self.over)
    }

    fn right(&self) -> DVec3 {
        self.facing.cross(-self.lie.into)
    }

    /// The way the right arm comes to `grip`, the shoulders having come along with the eyes; from
    /// a little higher than they are, over the wood.
    fn arm(&self, grip: DVec3) -> DVec3 {
        grip - (self.eyes() + self.right() * ASIDE)
    }

    /// Where the eyes look: at the work; over a point past it on the left, straight the way the
    /// mouse goes, so that a line drawn away from the player runs up the picture.
    fn looks_at(&self) -> DVec3 {
        let past = self.point.as_ref().map_or(0.0, |_| point::EYES_POINT.z);
        self.watched - self.right() * past
    }

    /// Where the eyes lean in to.
    fn eyes(&self) -> DVec3 {
        // (Never below the work: before an upright face, over it.)
        let up = self.centre.normalize();
        let rise = self.facing.dot(up).max(0.0);
        let back = self.facing * (1.0 - rise) - up * rise;
        let from = match (&self.push, &self.point) {
            (Some(_), _) => EYES_PUSHED.lerp(EYES_UPRIGHT, rise),
            (_, Some(_)) => point::EYES_POINT.lerp(point::EYES_POINT_UPRIGHT, rise),
            _ => EYES,
        };
        self.watched - self.lie.into * from.x - back * from.y - self.right() * from.z
    }

    /// Where the body's middle would be to work there, level with it now.
    fn stands(&self) -> DVec3 {
        let up = self.centre.normalize();
        // Back from it, or before a face that stands upright.
        let back = (-self.lie.into - self.facing)
            .reject_from(up)
            .normalize_or(-self.facing);
        let (far, left) = if self.close() { STANDS_PUSHED } else { STANDS };
        let to = self.stood_to + back * far - self.right() * left;
        self.centre + (to - self.centre).reject_from(up)
    }

    /// The tool where the blade is: its frame's turn and its grip's place.
    fn tool(&self) -> (DQuat, DVec3) {
        let e = &self.blade.edge;
        if self.point.is_some() {
            let turn = point::point_turn(e.along, self.lie.into, self.facing);
            return (turn, self.touches() - turn * (e.at - self.blade.grip));
        }
        let across = |along: DVec3, into: DVec3| DMat3::from_cols(along, into, along.cross(into));
        let faces = (self.push).map_or(self.lie.into, |p| p.faces(&self.lie));
        let taken = self.push.map_or(0.0, |p| p.taken);
        let round = DMat3::from_quat(DQuat::from_axis_angle(self.lie.into, taken));
        let turn = round * across(self.lie.along, faces) * across(e.along, e.out).transpose();
        let off = e.at + e.along * self.place - self.blade.grip;
        (
            DQuat::from_mat3(&turn).normalize(),
            self.touches() - turn * off,
        )
    }
}

impl WorkView {
    /// The steps to where the work is done from (m/s), while the hands are at it.
    pub fn walk(&self) -> Option<DVec3> {
        let at = self.at.as_ref().filter(|_| !self.leaving)?;
        let to = at.stands() - at.centre;
        Some(if at.stepping > 0.0 {
            (to * 5.0).clamp_length_max(STEPS)
        } else {
            DVec3::ZERO
        })
    }

    /// Whether the player is at work (or straightening up from it).
    pub fn is_active(&self) -> bool {
        self.at.is_some()
    }

    /// Whether the mouse is the working hand.
    pub fn hand(&self) -> bool {
        self.at.is_some() && !self.leaving
    }

    /// Whether the blade is in a kerf of its own.
    pub fn cutting(&self) -> bool {
        (self.at.as_ref()).is_some_and(|a| a.push.is_none() && a.deep.is_some_and(|d| d > HOLDS))
    }

    /// Whether it is a point that draws lines.
    pub fn draws(&self) -> bool {
        self.at.as_ref().is_some_and(|a| a.point.is_some())
    }

    /// Whether the blade is pushed over the wood, not drawn along itself.
    pub fn pushed(&self) -> bool {
        self.at.as_ref().is_some_and(|a| a.push.is_some())
    }

    /// Straightens up.
    pub fn leave(&mut self) {
        self.leaving = true;
        if let Some(at) = &mut self.at {
            at.held = false;
        }
    }

    /// The button pressed or let go.
    pub fn press(&mut self, held: bool) {
        if let Some(at) = &mut self.at {
            at.held = held && !self.leaving;
            at.meant = at.place;
            at.aside = 0.0;
            at.press_push();
            at.press_point();
        }
    }

    /// The wheel turns the blade where it lies (a kerf holds it as it is).
    pub fn wheel(&mut self, notches: f64) {
        let free = !self.cutting();
        // (A point is the same all round.)
        if let Some(at) = (self.at.as_mut()).filter(|a| free && !a.held && a.point.is_none()) {
            let notch = if at.push.is_some() {
                push::NOTCH_PUSHED
            } else {
                NOTCH
            };
            let turn = DQuat::from_axis_angle(-at.lie.into, notches * notch);
            at.lie.along = (turn * at.lie.along).normalize();
            at.takes_round();
        }
    }

    /// The mouse moved (pixels at the player's sensitivity; down is positive).
    pub fn mouse(&mut self, (x, y): (f64, f64), c: &Connection) {
        let cutting = self.cutting();
        let Some(at) = &mut self.at else {
            return;
        };
        let half = 0.5 * at.blade.edge.length;
        if at.push.is_some() {
            let by = (at.right() * x - at.facing * y) * LAYING;
            return at.slide(by, c);
        }
        if at.point.is_some() {
            let by = (at.right() * x - at.facing * y) * LAYING;
            return at.point_to(by, c);
        }
        if at.held {
            // Pushed away, the blade goes forward: what is on the work is nearer the handle.
            at.meant = (at.meant + y * DRAWING).clamp(ENDS.0 - half, half - ENDS.1);
            return;
        }
        let right = at.right();
        let by = (right * x - at.facing * y) * LAYING;
        if cutting {
            at.aside += by.dot(at.lie.along.cross(at.lie.into));
            if at.aside.abs() < LIFTS {
                return;
            }
            at.aside = 0.0;
        }
        let to = at.lie.on + by;
        let up = at.centre.normalize();
        let found = hit_from_above(c, to, at.lie.into);
        let was = hit_from_above(c, at.lie.on, at.lie.into);
        if (found.is_some() || was.is_none()) && reach::within(at.centre, up, to) {
            at.lie.on = to;
            if let Some((_, point, _)) = found.filter(|f| (f.1 - to).length() < 0.03) {
                at.lie.on = point;
            }
        }
    }

    /// Where the own body's hands work, for its animation.
    pub fn hands(&self, c: &Connection) -> Option<Work> {
        let at = self.at.as_ref().filter(|_| !self.leaving)?;
        let (turn, grip) = at.tool();
        let right = at.right();
        if at.close() && self.leant <= 0.0 {
            return None;
        }
        let arm = at.arm(grip);
        let round = (at.push.map(|p| p.round_in_hand(&at.lie, arm))).or_else(|| {
            at.point
                .as_ref()
                .map(|_| point::round_in_hand(turn, at.lie.into, right))
        });
        if let Some(round) = round {
            return Some(Work {
                round,
                pinched: at.point.as_ref().map(|p| p.fingers),
                slant: true,
                leans: Some((at.eyes(), smooth(self.leant))),
                rests: at.rests(),
                ..gripped(grip, turn, at.blade.radius)
            });
        }
        let rests = [(-0.13, 0.0), (-0.13, -0.05), (-0.17, 0.03), (-0.10, -0.03)]
            .into_iter()
            .find_map(|(r, f)| {
                let on = at.lie.on + right * r + at.facing * f;
                let (_, p, n) = hit_from_above(c, on, at.lie.into)?;
                let flat = (p - on).dot(at.lie.into).abs() < 0.01 && n.dot(at.lie.into) < -0.9;
                flat.then_some((p, n, (at.facing * 0.8 - right * 0.6).normalize()))
            });
        Some(Work {
            rests,
            ..gripped(grip, turn, at.blade.radius)
        })
    }
}
