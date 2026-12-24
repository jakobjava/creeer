//! A point that draws lines, a scribe's (ADR-0134): held as a pencil is, its tip where the mouse
//! puts it. Held, it is on the wood and leaves its line exactly where it goes; the server keeps
//! the line, and until its own is there the line is drawn from here.

use super::*;
use creeer_net::message::{Stroke, Target};
use creeer_render::DebugLines;

/// How closely it follows the hand (1/s) and how fast at most (m/s): it is light.
const FOLLOWS_LIGHT: f64 = 35.0;
const DRAWN: f64 = 1.5;
/// How high it is held over the wood (m), how soon it comes down (1/s), and how near is on it.
pub(super) const OVER_POINT: f64 = 0.006;
pub(super) const COMES_DOWN: f64 = 45.0;
const DOWN: f64 = 0.4e-3;
/// A line has ended this near to where the hand meant it to (m).
const ENDED: f64 = 0.3e-3;
/// The least of its way that is kept (m), and how far off its way a part told may be (m): under
/// a line's own width.
const KEPT: f64 = 0.2e-3;
const OFF_WAY: f64 = 0.12e-3;
/// How often a part of the line is told (server's ticks), and when one told is not waited for.
const TELLS: f64 = 2.0;
const WAITS: f64 = 20.0;
/// How near the end of a line on the wood is this one's (m).
const THERE: f64 = 0.3e-3;
/// How high the handle stands off the wood (sine, cosine: 48 degrees), and the way it leans
/// over it (to the hand's side, and toward the player).
const STANDS_UP: (f64, f64) = (0.743, 0.669);
const LEANS_TO: (f64, f64) = (0.75, -0.66);
/// How far behind its handle's front end the fingers have it (m).
const FINGERS: f64 = 0.055;
/// How far it is rolled onto its side (sine, cosine: 35 degrees).
const ROLLED: (f64, f64) = (0.574, 0.819);
/// The eyes on it (m, as `EYES`), and how far it goes before they follow (m).
pub(crate) const EYES_POINT: DVec3 = DVec3::new(0.31, 0.21, 0.05);
pub(super) const EYES_POINT_UPRIGHT: DVec3 = DVec3::new(0.28, 0.22, 0.05);
pub(crate) const STILL: f64 = 0.05;
/// Its place before it draws: a cross, its arms and the gap about the tip (m).
const ARM: f64 = 0.006;
const GAP: f64 = 0.0012;
const COLOUR: [f32; 4] = [1.0, 0.03, 0.01, 1.0];
/// Its line until the wood has it, as dark as that is drawn, and this wide each side (m).
const INK: [f32; 4] = [0.020, 0.012, 0.008, 1.0];
const WIDE: f64 = 0.3e-3;

/// A place the point went over: in the wood's own frame, when it was told (never yet: infinite),
/// and whether there was wood under it.
#[derive(Clone, Copy, Debug)]
struct Gone {
    at: DVec3,
    told: f64,
    wood: bool,
}

/// How the point is held and where it goes.
#[derive(Clone, Debug)]
pub(super) struct Point {
    /// How far from the tool's grip towards its tip the fingers have it (m).
    pub fingers: f64,
    /// Where the hand means it, and where it has gone meanwhile when the line it let go of has
    /// yet to end.
    to: DVec3,
    later: DVec3,
    /// Whether it is on the wood.
    down: bool,
    /// Its line as far as the wood does not have it, and how much of that has been told.
    line: Vec<Gone>,
    told: usize,
}

/// How far `p` is from the way from `a` to `b` (m).
fn off(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let long = b - a;
    let share = (p - a).dot(long) / long.length_squared().max(1e-18);
    (p - (a + long * share.clamp(0.0, 1.0))).length()
}

/// How far along `line` from `from` one straight part goes that is nowhere off it.
fn straight(line: &[Gone], from: usize) -> usize {
    let mut to = from + 1;
    while to + 1 < line.len() {
        let (a, b) = (line[from].at, line[to + 1].at);
        if (line[from + 1..=to].iter()).any(|g| off(g.at, a, b) > OFF_WAY) {
            break;
        }
        to += 1;
    }
    to
}

impl Point {
    /// The point of `blade`, laid at `on`: the fingers near the front of its handle.
    pub fn new(blade: &Blade, on: DVec3) -> Self {
        let most = (blade.edge.at - blade.grip).dot(blade.edge.along) - 0.03;
        Self {
            fingers: (blade.front - FINGERS).clamp(0.0, most.max(0.0)),
            to: on,
            later: DVec3::ZERO,
            down: false,
            line: Vec::new(),
            told: 0,
        }
    }

    /// Whether its line, the point at `on`, has yet to end.
    pub fn draws(&self, on: DVec3) -> bool {
        self.down && (self.to - on).length() > ENDED
    }
}

impl At {
    /// Whether the hand is to hold the point on the wood.
    pub(super) fn point_down(&self) -> bool {
        (self.point.as_ref()).is_some_and(|p| self.held || p.draws(self.lie.on))
    }

    /// The button pressed or let go on a point: its line begins where it is.
    pub(super) fn press_point(&mut self) {
        let on = self.lie.on;
        if let Some(p) = self.point.as_mut().filter(|_| self.held) {
            (p.to, p.later) = (on, DVec3::ZERO);
        }
    }

    /// The hand moved the point `by` over the face: wherever there is wood by it.
    pub(super) fn point_to(&mut self, by: DVec3, c: &Connection) {
        let (up, right, facing) = (self.centre.normalize(), self.right(), self.facing);
        let (lie, held, centre) = (self.lie, self.held, self.centre);
        let Some(p) = &mut self.point else { return };
        if !held && p.draws(lie.on) {
            p.later += by;
            return;
        }
        let to = p.to + by + std::mem::take(&mut p.later);
        if lie.near(c, to, (right, facing)) && reach::within(centre, up, to) {
            p.to = to;
        }
    }

    /// A frame of it: it follows the hand, and leaves its line while it is down; and what of
    /// that is to be told.
    pub(super) fn draws_line(&mut self, dt: f64, c: &Connection) -> Vec<Stroke> {
        let (pressed, over) = (self.point_down(), self.over);
        let pose = c.poses().get(&self.lie.body).copied();
        let (Some(p), Some(pose)) = (&mut self.point, pose) else {
            return Vec::new();
        };
        let mut strokes = Vec::new();
        let now = c.drawn_at();
        let own = pose.orientation.inverse();
        let (into, along, body) = (self.lie.into, self.lie.along, self.lie.body);
        let mut tell = |from: DVec3, to: DVec3| {
            let at = pose.position + pose.orientation * to;
            strokes.push(Stroke {
                target: Target {
                    body: Some(body),
                    at,
                    seen: now,
                },
                into,
                along,
                travel: 0.0,
                swept: pose.orientation * (to - from),
            });
        };
        let on_it = pressed && over < DOWN;
        if on_it && !p.down {
            // Set down: what is left of the line before is told at once, and a new one begun.
            while p.told + 1 < p.line.len() {
                let to = straight(&p.line, p.told);
                tell(p.line[p.told].at, p.line[to].at);
                p.told = to;
            }
            let at = own * (self.lie.on - pose.position);
            let wood = self.lie.has(c, self.lie.on);
            p.line = vec![Gone {
                at,
                told: now,
                wood,
            }];
            (p.told, p.down) = (0, true);
            if wood {
                tell(at, at);
            }
            self.told = now;
        }
        if on_it || !pressed {
            let step = (p.to - self.lie.on) * (FOLLOWS_LIGHT * dt).min(1.0);
            self.lie.on += step.clamp_length_max(DRAWN * dt);
        }
        let face = self.lie.face(c, self.lie.on);
        if let Some(on) = face {
            p.to += on - self.lie.on;
            self.lie.on = on;
        }
        let at = own * (self.lie.on - pose.position);
        let ends = p.down && !self.held && !p.draws(self.lie.on);
        if p.down {
            let gone = p.line.last().map_or(0.0, |g| (g.at - at).length());
            if gone > KEPT || (ends && gone > 0.0) {
                p.line.push(Gone {
                    at,
                    told: f64::INFINITY,
                    wood: face.is_some(),
                });
            }
        }
        if ends {
            p.down = false;
        }
        if p.told + 1 < p.line.len() && now >= self.told + TELLS {
            let to = straight(&p.line, p.told);
            tell(p.line[p.told].at, p.line[to].at);
            (p.told, self.told) = (to, now);
            p.line[to].told = now;
        }
        p.forget(c, body, now);
        strokes
    }
}

impl Point {
    /// What of its line the wood has now is no longer drawn from here.
    fn forget(&mut self, c: &Connection, body: EntityId, now: f64) {
        let Some(solid) = c.solids.get(&body) else {
            return;
        };
        let there = |g: &Gone| {
            let near = |m: &creeer_sim::solid::Mark| (m.b - g.at).length() < THERE;
            now > g.told + WAITS || solid.marks.iter().rev().take(16).any(near)
        };
        let Some(had) = (1..=self.told.min(self.line.len().saturating_sub(1)))
            .rev()
            .find(|k| there(&self.line[*k]))
        else {
            return;
        };
        self.line.drain(..had);
        self.told -= had;
    }

    /// Its line as far as the wood does not have it yet.
    pub fn draw(&self, lines: &mut DebugLines, c: &Connection, lie: &Lie) {
        let Some(pose) = c.poses().get(&lie.body).copied() else {
            return;
        };
        let at = |g: &Gone| pose.position + pose.orientation * g.at - lie.into * 0.0004;
        for two in self.line.windows(2).filter(|w| w[0].wood && w[1].wood) {
            let (a, b) = (at(&two[0]), at(&two[1]));
            let aside = (b - a).cross(lie.into).normalize_or_zero() * WIDE;
            for k in -1..=1 {
                let off = aside * f64::from(k);
                lines.line(a + off, b + off, INK);
            }
        }
    }
}

/// How a tool whose point goes `own` way in its frame is turned, its tip pressed `into` the wood
/// by one facing `facing`: its handle leant over to the hand.
pub(crate) fn point_turn(own: DVec3, into: DVec3, facing: DVec3) -> DQuat {
    let level = facing.cross(-into) * LEANS_TO.0 + facing * LEANS_TO.1;
    let way = (into * STANDS_UP.0 - level * STANDS_UP.1).normalize();
    let frame = |way: DVec3, side: DVec3| {
        let side = side.reject_from(way).normalize();
        DMat3::from_cols(way, side, way.cross(side))
    };
    let own = frame(own, own.any_orthonormal_vector());
    DQuat::from_mat3(&(frame(way, facing) * own.transpose())).normalize()
}

/// How far round the handle of a tool turned `turn` the hand has it: over the wood, which it is
/// pressed `into`, and rolled onto its little finger's side, to the `right`. (From the way the arm
/// comes, as a blade has it, it turned over wherever the arm came along the handle.)
pub(crate) fn round_in_hand(turn: DQuat, into: DVec3, right: DVec3) -> f64 {
    let over = right * ROLLED.0 - into * ROLLED.1;
    creeer_math::det::atan2(over.dot(turn * DVec3::Z), over.dot(turn * DVec3::Y))
}

/// Where the point will touch the wood, before it does: a small cross about the place.
pub(super) fn cross(lines: &mut DebugLines, c: &Connection, lie: &Lie) {
    let on = |p: DVec3| lie.face(c, p).map(|p| p - lie.into * 0.0006);
    let aside = lie.along.cross(lie.into);
    for way in [lie.along, -lie.along, aside, -aside] {
        let ends = (on(lie.on + way * GAP), on(lie.on + way * ARM));
        if let (Some(a), Some(b)) = ends {
            let wide = way.cross(lie.into) * 0.0002;
            for k in -1..=1 {
                lines.line(a + wide * f64::from(k), b + wide * f64::from(k), COLOUR);
            }
        }
    }
}

#[cfg(test)]
#[path = "work_point_tests.rs"]
mod tests;
