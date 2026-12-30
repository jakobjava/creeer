//! The tool in hand as a thing to knock and push with (ADR-0154): with the other button held it cuts
//! nothing, but goes where the hand goes, aside and up and down, and stops at what it meets. How
//! fast it meets it and how hard it is pushed on is told (`Command::Knock`); what is too thin for
//! that breaks off, and where it will is drawn on it before it does.

use super::*;
use creeer_math::Frame64;
use creeer_net::entity::EntityId;
use creeer_net::message::{Knock, Part, Target};
use creeer_render::DebugLines;
use creeer_sim::carry;
use creeer_sim::items::kit::Densities;
use creeer_sim::solid::SolidBody;
use creeer_sim::solid::work::breaks;
use std::sync::OnceLock;

/// How closely it follows the hand (1/s) and how fast at most (m/s).
const FOLLOWS_HAND: f64 = 35.0;
const SWUNG: f64 = 2.5;
/// Pushed on so far past what stops it, the hand pushes with all it has aside (m); it gets no
/// farther ahead of the tool.
const PRESSES: f64 = 0.03;
/// So much harder it is told again (N), no oftener than this (server's ticks).
const HARDER: f64 = 20.0;
const TELLS: f64 = 3.0;
/// Its side is felt at so many places each way from its middle, no farther out than this (m), from
/// so high over its lower edge (m) up, in these parts of its height, but no higher than this (m); a
/// blade that is no file is about so thick (m).
const FELT: i32 = 14;
const OUT: f64 = 0.10;
const LOW: f64 = 0.6e-3;
const HIGH: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];
const HIGHEST: f64 = 0.06;
const THIN: f64 = 1.6e-3;
/// It stops so near what it meets (m).
const SKIN: f64 = 0.2e-3;

/// The hand with the tool free in it.
#[derive(Clone, Debug)]
pub(super) struct Knocks {
    /// Where the hand would have the blade, and how fast it goes aside (m/s, to the right).
    to: DVec3,
    speed: f64,
    /// What it is pushed against: how hard it was told (N), and when.
    met: Option<(f64, f64)>,
    /// The way it was going when it met it, if it is against something.
    side: DVec3,
    crack: Option<Crack>,
}

/// Where what it is pushed against will break, if it is pushed with all the hand has: the crack's
/// rim in the frame of its body, which weighs so much (kg).
#[derive(Clone, Debug)]
struct Crack {
    body: EntityId,
    weighs: f64,
    rim: Vec<Vec<DVec3>>,
}

impl Crack {
    /// None but of wood: what has no grain does not break by this law.
    fn of(c: &Connection, (body, at): (EntityId, DVec3), way: DVec3) -> Option<Self> {
        let (solid, pose) = (c.solids.get(&body)?, *c.poses_shared().get(&body)?);
        let law = laws()
            .law_for_solid(solid)
            .filter(|_| solid.grain.is_some());
        let own = pose.orientation.inverse();
        let hit = (own * (at - pose.position), own * way);
        let hand = (carry::ASIDE_FORCE, 0.0, 0.0);
        let snap = law.and_then(|law| breaks(solid, &law, hit, hand));
        Some(Self {
            body,
            weighs: solid.mass(),
            rim: snap.map_or_else(Vec::new, |s| s.rim),
        })
    }

    /// Whether it is still of what is there.
    fn holds(&self, c: &Connection, body: EntityId) -> bool {
        let now = c.solids.get(&body).map(SolidBody::mass);
        self.body == body && now.is_some_and(|m| (m - self.weighs).abs() < 1e-9)
    }
}

/// What things are made of, as the server has it.
pub(crate) fn laws() -> &'static Densities {
    static LAWS: OnceLock<Densities> = OnceLock::new();
    LAWS.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).unwrap_or_default())
}

/// How tall the blade in hand is, from its cutting `edge` to its back (m).
fn tall(c: &Connection, edge: &DrawnEdge) -> f64 {
    sizes(c, edge).0
}

/// How tall it is, and how thick (m).
pub(super) fn sizes(c: &Connection, edge: &DrawnEdge) -> (f64, f64) {
    let look = c.own_load().and_then(|id| c.items.get(&id));
    let parts = look.map_or(&[][..], |l| &l.parts);
    let off = |p: &Part| {
        let own = p.turn.conjugate() * (edge.at - p.at);
        (own - own.clamp(-p.half, p.half)).length()
    };
    (parts.iter())
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .map_or((HIGHEST, 2.0 * LOW), |p| {
            let size = |way: DVec3| 2.0 * (p.turn.conjugate() * way).abs().dot(p.half);
            let (tall, thick) = (size(edge.out), size(edge.along.cross(edge.out)));
            (tall.clamp(2.0 * LOW, HIGHEST), thick)
        })
}

impl WorkView {
    /// The crack that will be, over the wood.
    pub(super) fn draw_crack(&self, lines: &mut DebugLines, c: &Connection) {
        let crack = (self.at.as_ref()).and_then(|a| a.knocks.as_ref()?.crack.as_ref());
        let Some(crack) = crack else { return };
        let Some(pose) = c.poses_shared().get(&crack.body).copied() else {
            return;
        };
        for ring in &crack.rim {
            wood::ring(lines, &Frame64::new(pose.position, pose.orientation), ring);
        }
    }

    /// The other button pressed or let go: the tool is free in the hand while it is held.
    pub fn knock(&mut self, held: bool) {
        let free = held && self.may_knock();
        let Some(at) = &mut self.at else { return };
        if !free {
            at.knocks = None;
            return;
        }
        // (From where it is drawn.)
        at.lie.on += at.lie.into * (at.sunk - at.over);
        (at.sunk, at.over, at.held) = (0.0, 0.0, false);
        // (The hand in the middle of its reach, off what it is about to break.)
        at.meant = 0.0;
        at.kerf = Kerf::default();
        at.frees_file();
        at.knocks = Some(Knocks {
            to: at.lie.on,
            speed: 0.0,
            met: None,
            side: DVec3::ZERO,
            crack: None,
        });
    }

    /// Whether what is in hand is one to knock with (a point is not, nor the bare
    /// hand; a knife lies on its cheek and pares).
    pub fn may_knock(&self) -> bool {
        let knocks =
            |a: &At| !a.blade.is_point() && !a.blade.palm && !a.close() && !a.blade.edge.pushed;
        !self.leaving && self.at.as_ref().is_some_and(knocks)
    }

    /// Whether the tool is free in the hand.
    pub fn knocks(&self) -> bool {
        self.at.as_ref().is_some_and(|a| a.knocks.is_some())
    }
}

impl At {
    /// How far the blade can go `way` before it meets something, up to `far` (m), and what: in the
    /// middle of all that it bears on there.
    fn free(&self, c: &Connection, way: DVec3, far: f64) -> (f64, Option<(EntityId, DVec3)>) {
        let (along, into) = (self.lie.along, self.lie.into);
        let long = (0.5 * self.blade.edge.length).min(OUT);
        let half = 0.5 * self.blade.edge.wide.max(THIN);
        // (From its middle, which is never in the wood: its cheek may be, a hair, in a cut hardly
        // wider than itself, and from in there no wall was met; the saw went through the blank.)
        let (before, from) = if way.dot(into).abs() < 0.5 {
            let tall = tall(c, &self.blade.edge);
            (half + SKIN, HIGH.map(|h| -into * (LOW + h * (tall - LOW))))
        } else {
            let edge = along.cross(into) * (0.95 * half);
            (SKIN, [-1.0, -0.5, 0.0, 0.5, 1.0].map(|s| edge * s))
        };
        let places = (-FELT..=FELT).flat_map(|k| {
            let on = self.lie.on + along * (long * f64::from(k) / f64::from(FELT));
            from.map(|off| on + off)
        });
        let met: Vec<(EntityId, DVec3, f64)> = places
            .filter_map(|from| {
                let (id, p, _) = wood::cast(c, from, way, far + before)?;
                Some((id, p, (p - from).dot(way) - before))
            })
            .collect();
        let Some(first) = met.iter().min_by(|a, b| a.2.total_cmp(&b.2)) else {
            return (far, None);
        };
        // (Told at the foot of a fin it lay all along, a push had no lever and broke nothing.)
        let bears = || (met.iter()).filter(|m| m.0 == first.0 && m.2 < first.2 + SKIN);
        #[allow(clippy::cast_precision_loss)] // some hundred at most
        let middle = bears().map(|m| m.1).sum::<DVec3>() / bears().count() as f64;
        let off = |p: DVec3| (p - middle).length_squared();
        let at = bears().min_by(|a, b| off(a.1).total_cmp(&off(b.1)));
        (first.2.clamp(0.0, far), at.map(|m| (m.0, m.1)))
    }

    /// The blade's way aside, to the right: square to its sides, however it leans.
    fn aside(&self) -> DVec3 {
        let off = self.lie.along.cross(self.lie.into);
        off * off.dot(self.right()).signum()
    }

    /// The hand moved by so much, aside and down (m).
    pub(super) fn swings(&mut self, aside: f64, down: f64) {
        let by = self.aside() * aside + self.lie.into * down;
        if let Some(k) = &mut self.knocks {
            k.to += by;
        }
    }

    /// The tool goes with the hand for `dt`, as far as it can: what it knocks against, if it does.
    pub(super) fn swung(&mut self, dt: f64, c: &Connection) -> Option<Knock> {
        let mut k = self.knocks.take()?;
        let most = COMES_BACK * dt;
        self.place += (self.meant - self.place).clamp(-most, most);
        let (aside, into) = (self.aside(), self.lie.into);
        let wants = k.to - self.lie.on;
        let step = (wants * (FOLLOWS_HAND * dt).min(1.0)).clamp_length_max(SWUNG * dt);
        let within = |on: DVec3| reach::within(self.centre, self.centre.normalize(), on);
        if !within(self.lie.on + step) {
            k.to = self.lie.on;
            self.knocks = Some(k);
            return None;
        }
        let mut met = None;
        for way in [into, aside] {
            let by = step.dot(way);
            if by.abs() < 1e-7 {
                continue;
            }
            let way = way * by.signum();
            let (gone, what) = self.free(c, way, by.abs());
            self.lie.on += way * gone;
            if way.dot(into).abs() < 0.5 {
                met = what.map(|(id, p)| (id, p, way));
                if what.is_none() {
                    k.speed = by.abs() / dt.max(1e-4);
                }
            }
        }
        // (Swung from one wall of a cut to the other within a frame it meets another thing.)
        let side = met.map_or(DVec3::ZERO, |(.., way)| way);
        if side.dot(k.side) < 0.5 {
            (k.met, k.crack) = (None, None);
        }
        k.side = side;
        // (No farther ahead of the tool than a hand gives.)
        k.to = self.lie.on + (k.to - self.lie.on).clamp_length_max(1.5 * PRESSES);
        match met {
            Some((id, p, way)) if !k.crack.as_ref().is_some_and(|k| k.holds(c, id)) => {
                k.crack = Crack::of(c, (id, p), way);
            }
            _ => {}
        }
        let now = c.drawn_at();
        let told = met.and_then(|(id, p, way)| {
            let share = ((k.to - self.lie.on).dot(way) / PRESSES).clamp(0.0, 1.0);
            let force = share * carry::ASIDE_FORCE;
            let speed = match k.met {
                None => std::mem::take(&mut k.speed),
                Some((was, when)) => {
                    let most = share >= 1.0 && was < carry::ASIDE_FORCE;
                    if now < when + TELLS || (force < was + HARDER && !most) {
                        return None;
                    }
                    0.0
                }
            };
            k.met = Some((force, now));
            Some(Knock {
                target: Target {
                    body: Some(id),
                    at: p,
                    seen: now,
                },
                way,
                along: self.lie.along,
                speed,
                force,
            })
        });
        self.knocks = Some(k);
        told
    }
}
