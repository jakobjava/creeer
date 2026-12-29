//! A bit on a crank (`work_view.rs`, ADR-0157): set where the ring shows, leant on with the left
//! hand, and turned with the right: the mouse goes round in circles. A circle of the hand is a turn of
//! the crank, however large or lopsided it is; the way the mouse goes tells where on its round the
//! hand is. The screw draws the bit in, the server takes the wood out (`Command::Stroke`).

use super::*;
use creeer_math::det;
use creeer_net::message::{Bit, Stroke, Target};
use creeer_render::DebugLines;
use std::f64::consts::{PI, TAU};

/// The way the mouse goes is what it was over so many pixels.
const OVER_PIXELS: f64 = 14.0;
/// No circle is smaller than this (pixels): the crank goes no farther than the hand.
const SMALLEST: f64 = 55.0;
/// Back by more than this it is on forward to there (rad): the hand goes up and down, not round.
const FORWARD: f64 = 1.9;
/// Where the hand took the crank up is less for each radian it goes by this (rad).
const TAKEN_LESS: f64 = 0.25;
/// Off the wood the handle hangs out to the right, clear of where it goes in, and gets there so fast
/// (rad; 1/s).
const ASIDE: f64 = 0.5 * PI;
const HANGS: f64 = 6.0;
/// So far ahead of the crank the hand gets (rad), how closely that follows (1/s) and how fast it is
/// turned at most (rad/s).
const AHEAD: f64 = 1.2;
const FOLLOWS_ROUND: f64 = 14.0;
const FASTEST_ROUND: f64 = 11.0;
/// The hand has gone so far round before it is told (m).
const TOLD_ROUND: f64 = 8.0e-3;
/// It is no farther in than its hole is deep, its screw before that, and so much that the server is
/// behind (m); out at the other side it goes on so far.
const BEHIND: f64 = 3.0e-3;
const PAST: f64 = 6.0e-3;
/// How high it is held over the wood (m), and how near it is on it.
const OVER_BIT: f64 = 5.0e-3;
const DOWN: f64 = 0.4e-3;
/// Pulled so far aside (pixels) it is drawn out of its hole, so fast (m/s).
const PULLS: f64 = 60.0;
const OUT: f64 = 0.12;
/// The wood under it is looked for from so far before it (m).
const FEELS: f64 = 1.0e-3;
/// The eyes on it (m, as `EYES`), a little to the left, where the hand stays on the handle all round and
/// no sleeve is before the work (`animate/boring_tests.rs`): to what stands upright, and what lies.
const EYES_BIT: DVec3 = DVec3::new(0.38, 0.34, 0.17);
const EYES_BIT_LYING: DVec3 = DVec3::new(0.38, 0.22, 0.1);
/// So far before the wood they look (m).
pub(super) const BEFORE_IT: f64 = 0.06;
/// Where the body stands to it (m: back from it, and to the left): the pad before the chest.
pub(super) const STANDS_BIT: (f64, f64) = (0.62, 0.06);
/// The ring's dashes, and how far off the wood it is (m).
const DASHES: u32 = 24;
const OFF: f64 = 0.0006;
const COLOUR: [f32; 4] = [1.0, 0.03, 0.01, 1.0];

/// How a crank is turned and how far its bit is in.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bore {
    bit: Bit,
    /// Where the handle is on its round (rad from the top, to the right), and where the hand has it.
    angle: f64,
    meant: f64,
    /// The way the mouse goes (pixels to the right and up, of late).
    way: (f64, f64),
    /// How far round the crank was from there when the hand took it up again (rad): it goes on from
    /// where it is, and that is less the farther it goes. None till the hand goes some way.
    taken: Option<f64>,
    /// How far the screw's tip is in, and the farthest it was (m).
    fed: f64,
    most: f64,
    /// The server knows of the hole it is in.
    told: bool,
    /// How far it was in when it came out at the other side (m).
    through: Option<f64>,
    /// How far the hand went round that is not told yet (m).
    gone: f64,
    /// How far it is pulled aside, in its hole (pixels); and whether it comes out.
    pulled: (f64, f64),
    out: bool,
    /// Where the hand has it over the wood.
    to: DVec3,
}

fn wrapped(a: f64) -> f64 {
    (a + PI).rem_euclid(TAU) - PI
}

impl Bore {
    pub fn new(blade: &Blade, on: DVec3) -> Option<Self> {
        Some(Self {
            bit: blade.edge.bit?,
            angle: ASIDE,
            meant: ASIDE,
            way: (0.0, 0.0),
            taken: None,
            fed: 0.0,
            most: 0.0,
            told: false,
            through: None,
            gone: 0.0,
            pulled: (0.0, 0.0),
            out: false,
            to: on,
        })
    }

    /// The mouse goes `x` to the right and `y` up: the hand is where on its round it goes that way.
    /// (By how far the mouse goes along the crank's own way it turned too little where circles
    /// were smaller than the crank's, and stood where they were not round.)
    fn turned(&mut self, (x, y): (f64, f64)) {
        let far = det::hypot(x, y);
        let kept = det::exp(-far / OVER_PIXELS);
        self.way = (self.way.0 * kept + x, self.way.1 * kept + y);
        if det::hypot(self.way.0, self.way.1) < 0.3 * OVER_PIXELS {
            return;
        }
        let to = det::atan2(-self.way.1, self.way.0);
        // (Going to there at once it went back first, as often as forward.)
        let taken = self.taken.get_or_insert(wrapped(self.meant - to));
        let mut by = wrapped(to + *taken - self.meant);
        if by < -FORWARD {
            by += TAU;
        }
        let most = far / SMALLEST;
        *taken -= taken.signum() * taken.abs().min(TAKEN_LESS * by.abs().min(most));
        let meant = self.meant + by.clamp(-most, most);
        self.meant = meant.clamp(self.angle - AHEAD, self.angle + AHEAD);
    }

    /// A step of the crank with the bit on wood that is `deep` under where it was set (none: it is
    /// through).
    fn turns(&mut self, dt: f64, deep: Option<f64>) {
        let most = FASTEST_ROUND * dt;
        let mut by = ((self.meant - self.angle) * FOLLOWS_ROUND * dt).clamp(-most, most);
        let each = self.bit.pitch / TAU;
        match (deep, self.through) {
            (Some(deep), _) => {
                // (It is as stiff as what it cuts: no farther round than it gets in.)
                let left = ((deep + self.bit.lead + BEHIND - self.fed) / each).max(0.0);
                if by > left {
                    // (The hand goes on pressing: a stroke that got lost, and it stood there for
                    // good, the bit ahead of what the server had it at.)
                    self.gone += self.bit.throw * (by - left);
                    by = left;
                }
                self.through = None;
                self.fed = (self.fed + by * each).max(0.0);
            }
            (None, None) => self.through = Some(self.fed),
            (None, Some(was)) => {
                self.fed = (self.fed + by * each).clamp(0.0, was + self.bit.lead + PAST);
            }
        }
        self.angle += by;
        if self.fed > self.most {
            self.gone += self.bit.throw * (self.fed - self.most) / each;
            self.most = self.fed;
        }
    }
}

impl WorkView {
    /// Whether it is a bit on a crank.
    pub fn bores(&self) -> bool {
        self.at.as_ref().is_some_and(|a| a.bore.is_some())
    }
}

impl At {
    /// Whether a bit is in the wood or pressed on it: the eyes stay where they are, however that
    /// turns with it.
    pub(super) fn bites(&self) -> bool {
        (self.bore.as_ref()).is_some_and(|b| self.held || b.fed > 0.0)
    }

    /// The button pressed or let go: the hand is where the crank is.
    pub(super) fn press_bore(&mut self) {
        if let Some(b) = &mut self.bore {
            (b.meant, b.way, b.pulled) = (b.angle, (0.0, 0.0), (0.0, 0.0));
            b.taken = None;
            b.out = !self.held && b.through.is_some();
        }
    }

    /// The mouse went `x` to the right and `y` down.
    pub(super) fn bore_to(&mut self, (x, y): (f64, f64), c: &Connection) {
        let (held, away) = (self.held, self.right() * x - self.facing * y);
        let Some(b) = &mut self.bore else { return };
        if held {
            return b.turned((x, -y));
        }
        if b.fed > 0.0 {
            b.pulled = (b.pulled.0 + x, b.pulled.1 + y);
            b.out |= det::hypot(b.pulled.0, b.pulled.1) > PULLS;
            return;
        }
        let (to, radius) = (b.to + away * LAYING, b.bit.radius);
        let ways = (self.right(), self.facing);
        let near = self.lie.near(c, to, ways);
        if !near || !reach::within(self.centre, self.centre.normalize(), to) {
            return;
        }
        self.lie.on = self
            .in_a_hole(c, to, radius)
            .or_else(|| self.lie.face(c, to))
            .unwrap_or(to);
        if let Some(b) = &mut self.bore {
            // (On the face it is on, whatever takes it in.)
            b.to = to + self.lie.into * (self.lie.on - to).dot(self.lie.into);
        }
    }

    /// The middle of a hole as wide as the bit that `at` is over, if there is one.
    fn in_a_hole(&self, c: &Connection, at: DVec3, radius: f64) -> Option<DVec3> {
        let pose = *c.poses_shared().get(&self.lie.body)?;
        let own = pose.orientation.inverse();
        // (`at` is on the face it comes from.)
        let at = at + self.lie.into * (self.lie.on - at).dot(self.lie.into);
        let solid = c.solids.get(&self.lie.body)?;
        let middle = solid.hole_at(own * (at - pose.position), own * self.lie.into, radius)?;
        Some(at + pose.orientation * (middle - own * (at - pose.position)))
    }

    /// How deep the wood is under where the bit is set, if there is any of its own.
    fn floor(&self, c: &Connection) -> Option<f64> {
        let from = self.lie.on - self.lie.into * FEELS;
        let (p, _) = self.lie.own(c, from, self.lie.into, 0.5)?;
        Some((p - self.lie.on).dot(self.lie.into).max(0.0))
    }

    /// A frame of it; what of it is to be told.
    pub(super) fn bores(&mut self, dt: f64, c: &Connection) -> Option<Stroke> {
        // (A cut gives the wood a new middle, and turned with the bit it has gone on by then: the bit
        // is still in its hole.)
        if let Some(b) = self.bore.filter(|b| b.fed > 0.0)
            && let Some(middle) = self.in_a_hole(c, self.lie.on, b.bit.radius)
        {
            self.lie.on = middle;
        }
        let deep = self.floor(c);
        self.deep = Some(deep.unwrap_or(0.0));
        let (held, over) = (self.held, self.over);
        let b = self.bore.as_mut()?;
        if held && over < DOWN && b.fed <= 0.0 && b.most <= 0.0 {
            // (In a hole already it begins at the bottom of that.)
            (b.fed, b.most) = (deep.unwrap_or(0.0), deep.unwrap_or(0.0));
        }
        if held && over < DOWN {
            b.turns(dt, deep);
        } else if b.out {
            b.fed = (b.fed - OUT * dt).max(0.0);
            if b.fed <= 0.0 {
                (b.out, b.most, b.through) = (false, 0.0, None);
                b.told = false;
                b.to = self.lie.on;
            }
        }
        let rests = held || b.fed > 0.0;
        if !rests {
            b.angle += wrapped(ASIDE - b.angle) * (HANGS * dt).min(1.0);
            b.meant = b.angle;
        }
        self.sunk = b.fed;
        self.over += (if rests { 0.0 } else { OVER_BIT } - self.over) * (30.0 * dt).min(1.0);
        let now = c.drawn_at();
        if b.gone < TOLD_ROUND || now < self.told + EVERY || deep.is_none() {
            return None;
        }
        self.told = now;
        Some(Stroke {
            target: Target {
                body: Some(self.lie.body),
                at: self.lie.on,
                seen: now,
            },
            into: self.lie.into,
            along: self.facing,
            travel: std::mem::take(&mut b.gone),
            swept: if std::mem::replace(&mut b.told, true) {
                DVec3::ZERO
            } else {
                self.lie.into * OVER_BIT
            },
            narrow: false,
        })
    }

    /// The tool as its bit is in: its frame's turn and its grip's place.
    pub(super) fn cranked(&self, b: &Bore) -> (DQuat, DVec3) {
        let e = &self.blade.edge;
        let off = self.blade.grip - e.at;
        let (sin, cos) = det::sin_cos(b.angle);
        let out = self.facing * cos + self.right() * sin;
        let frame = |way: DVec3, out: DVec3| DMat3::from_cols(way, out, way.cross(out));
        let own = frame(e.along, off.reject_from(e.along).normalize());
        let turn = DQuat::from_mat3(&(frame(self.lie.into, out) * own.transpose())).normalize();
        (turn, self.touches() + turn * off)
    }

    /// The hands at it: the right goes round with the handle, the left leans on the pad.
    pub(super) fn cranks(&self, b: &Bore, leant: f64) -> Work {
        let (turn, grip) = self.cranked(b);
        let into = self.lie.into;
        let pad = self.touches() - into * b.bit.back;
        let fingers = (self.right() * 0.8 + self.facing * 0.6).normalize();
        Work {
            slant: true,
            round: self.round_in_line(turn, self.arm(self.touches() - into * (0.5 * b.bit.back))),
            leans: Some((self.eyes(), leant)),
            rests: Some((pad, -into, fingers)),
            ..gripped(grip, turn, self.blade.radius)
        }
    }

    /// Where the hole will be, before the bit is in.
    pub(super) fn draw_hole(&self, b: &Bore, lines: &mut DebugLines, c: &Connection) {
        if b.fed <= 0.0 && !self.held {
            ring(lines, c, &self.lie, b.bit.radius);
        }
    }
}

/// The eyes' place to a bit, the face it is on so far upright (0 to 1).
pub(super) fn eyes(rise: f64) -> DVec3 {
    EYES_BIT_LYING.lerp(EYES_BIT, rise)
}

/// Where a bit laid at `lie` will cut: a dashed ring as wide as it, and a cross where its screw goes.
pub(super) fn ring(lines: &mut DebugLines, c: &Connection, lie: &Lie, radius: f64) {
    let (x, y) = (lie.along, lie.along.cross(lie.into));
    let at = |k: u32| {
        let (sin, cos) = det::sin_cos(TAU * f64::from(k) / f64::from(2 * DASHES));
        let out = x * cos + y * sin;
        let on = lie.face(c, lie.on + out * radius)? - lie.into * OFF;
        Some((on, out))
    };
    for k in 0..DASHES {
        if let (Some((a, out)), Some((b, _))) = (at(2 * k), at(2 * k + 1)) {
            for wide in [-0.0002, 0.0, 0.0002] {
                lines.line(a + out * wide, b + out * wide, COLOUR);
            }
        }
    }
    point::cross(lines, c, lie);
}

#[cfg(test)]
#[path = "work_bore_tests.rs"]
mod tests;
