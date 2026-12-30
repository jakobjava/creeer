//! The shaving a knife held in the hand takes (`work_carving.rs`, ADR-0160): laid out as it bites, taken
//! as far as the hand goes along it, told to the server, and shown before it is begun.

use super::carving::{FACES, Knife, TAKES, nearest, pieces};
use super::*;
use crate::shaving_fx::Pushed;
use creeer_net::message::{Stroke, Target};
use creeer_sim::carry;
use creeer_sim::items::Edge;
use creeer_sim::solid::bar::glide::Shaving;
use creeer_sim::solid::bar::glide::profile::Surface;
use creeer_sim::solid::peel::Laid;

/// Pushed more squarely at a face than this it does not bite (the cosine).
const SQUARE: f64 = 0.5;
/// Nor where there is but so much to go before a wall (m): it began one after the other that was none.
const SHORT: f64 = 1.0e-3;
/// How soon it is on its way then (1/s); and it stays there pushed off the wood no more than so (a slope).
const COMES_TO: f64 = 12.0;
const SLANT: f64 = 0.8;
/// Pulled so far off the wood, or drawn back so far, the shaving is done (m); less is soon forgotten
/// (1/s).
const OFF_IT: f64 = 3.0e-3;
const BACK: f64 = 6.0e-3;
/// Felt from so far off, where it will bite is shown (m), in dashes so long (m).
const SHOWN: f64 = 0.012;
const DASH: f64 = 2.0e-3;
/// A shaving being taken.
#[derive(Clone, Debug)]
pub(in crate::work_view) struct Taking {
    shaving: Shaving,
    body: EntityId,
    /// Where it began, the way into the wood there (the world) and the way it was pushed.
    from: DVec3,
    into: DVec3,
    toward: DVec2,
    /// How far it has gone, how far the hand is back from there and how far off (m).
    gone: f64,
    back: f64,
    off: f64,
    /// The edge is so far from its way yet, as it bites (m, the world).
    yet: DVec3,
    /// How far was told (m); and nothing more comes.
    told: f64,
    ends: bool,
}

impl Held {
    /// The shaving it would take off `body` from `at` on, seen along it from where it is.
    fn would_take(
        &self,
        c: &Connection,
        body: EntityId,
        (at, toward): (DVec2, DVec2),
    ) -> Option<Shaving> {
        let (solid, pose) = (c.solids.get(&body)?, *c.poses_shared().get(&body)?);
        let own = pose.orientation.inverse();
        let half = 0.5 * self.blade.edge.length;
        let e = &self.blade.edge;
        let head = c.own_load().and_then(|id| c.items.get(&id))?.head.as_str();
        let laws = knock::laws();
        let law = laws.law_for_solid(solid)?;
        let edge = Edge {
            angle: e.keen.0,
            length: e.length,
            radius: e.keen.1,
        };
        let laid = Laid {
            seen: Seen {
                from: own * (self.at + self.world(at) - pose.position),
                along: own * self.along,
                x: own * self.right,
                y: own * self.up,
                ends: (-half, half),
            },
            edge: &edge,
            law: &law,
            friction: laws.friction_for_solid(head, solid).unwrap_or(0.0),
            force: carry::PUSHED_FORCE,
        };
        solid.shaving(&laid, (DVec2::ZERO, toward), TAKES[self.angle.notch()])
    }

    /// It bites: the shaving it begins.
    fn bites(
        &mut self,
        c: &Connection,
        (body, s, toward): (EntityId, Surface, DVec2),
        was: DVec3,
    ) -> Option<Taking> {
        // (The surface is told from where it was.)
        let now = std::mem::replace(&mut self.at, was);
        let shaving = self.would_take(c, body, (s.at, toward));
        let from = was + self.world(s.at);
        self.at = now;
        // (Pressed squarely on a face it does not bite.)
        let shaving = shaving.filter(|s| s.at(0.0).1.dot(toward) > SQUARE && s.long() > SHORT)?;
        let off = self.at - from;
        let gone = DVec2::new(off.dot(self.right), off.dot(self.up)).dot(shaving.at(0.0).1);
        let gone = gone.clamp(0.0, shaving.long());
        let begins = from + self.world(shaving.at(gone).0);
        if let Some(k) = &mut self.knife {
            (k.begun, k.pushed) = (true, DVec2::ZERO);
        }
        Some(Taking {
            gone,
            shaving,
            body,
            from,
            into: self.world(-s.normal),
            toward,
            back: 0.0,
            off: 0.0,
            yet: self.at - begins,
            told: 0.0,
            ends: false,
        })
    }

    /// How far the shaving goes if, going `on` farther, its edge meets another piece than it is taken
    /// off. (It went on through one that lay in the gap, and the edge was in the middle of that.)
    fn stops(&self, round: &Round, t: &Taking, on: f64) -> Option<f64> {
        let there = |gone: f64| {
            let off = t.from + self.world(t.shaving.at(gone).0) - self.at;
            DVec2::new(off.dot(self.right), off.dot(self.up))
        };
        let others = (round.whose.iter().zip(&round.of)).filter(|(whose, _)| **whose != t.body);
        let others: Vec<_> = others.map(|(_, of)| of.clone()).collect();
        let (from, to) = (there(t.gone), there((t.gone + on).min(t.shaving.long())));
        let met = Across::edge(from).meets(&others, to - from)?;
        Some(t.gone + (on * met.share - SKIN).max(0.0))
    }

    /// A frame of a shaving: the edge goes on along it as far as the hand does.
    fn takes(&mut self, dt: f64, round: &Round, t: &mut Taking) {
        let Some(mut k) = self.knife else { return };
        let step = self.comes_by(dt);
        let (_, way) = t.shaving.at(t.gone);
        let out = way.perp() * way.perp().dot(t.shaving.out).signum();
        let (on, off) = (step.dot(way), step.dot(out));
        t.back = (t.back - on).max(0.0);
        let on = if t.back > 0.0 { 0.0 } else { on.max(0.0) };
        let stops = self.stops(round, t, on);
        t.gone = stops.unwrap_or((t.gone + on).min(t.shaving.long()));
        // (Pushed on a little slantwise off the wood it follows that: it came off and bit again all along.)
        t.off = (t.off * (1.0 - FORGETS * dt).max(0.0) + off - SLANT * on.max(0.0)).max(0.0);
        let (at, way) = t.shaving.at((t.gone - t.back).max(0.0));
        let to = t.from + self.world(at);
        let was = self.at;
        t.yet *= (1.0 - COMES_TO * dt).max(0.0);
        self.at = to + t.yet;
        (k.way, k.out) = (way, way.perp() * way.perp().dot(t.shaving.out).signum());
        let gone = self.at - was;
        let at = DVec2::new(gone.dot(self.right), gone.dot(self.up));
        k.went = way * FACES;
        k.turns(dt, &round.of, at, self.angle.notch());
        self.knife = Some(k);
        let done = stops.is_some() || t.gone >= t.shaving.long();
        t.ends |= done || t.off > OFF_IT || t.back > BACK;
    }

    /// Where it would bite: its edge over the wood, and on the near face the way it would go.
    pub(super) fn draws_shaving(&self, k: &Knife, lines: &mut DebugLines, c: &Connection) {
        let wood = pieces(self.feels(c, 0.0, NEAR));
        let Some((body, s)) = nearest(&wood, DVec2::ZERO, SHOWN) else {
            return;
        };
        let into = self.world(-s.normal);
        let edge = Lie::over(Some(body), self.at, into, self.along);
        let from = self.at + self.world(s.at + s.normal * 1.0e-3);
        let over = |n: f64| {
            let (_, p, n) = wood::cast(c, from + self.along * (DASH * n), into, 4.0e-3)?;
            Some(p + n * wood::OFF)
        };
        #[allow(clippy::cast_possible_truncation)] // a hundred at most
        let many = (0.5 * self.blade.edge.length / DASH) as i32;
        for n in (-many..many).filter(|n| n.rem_euclid(6) < 3) {
            if let Some([a, b]) = wood::dash(over, n) {
                wood::draw(lines, a, b, &edge);
            }
        }
        let Some(t) = self.would_take(c, body, (s.at, k.way)) else {
            return;
        };
        let begins = self.at + self.world(s.at);
        let face = |n: f64| {
            let on = DASH * n;
            let p = begins + self.world(t.at(on).0) - self.along * 0.06;
            let (_, p, n) = wood::cast(c, p, self.along, 0.12).filter(|_| t.thick(on) > 0.0)?;
            Some(p + n * wood::OFF)
        };
        #[allow(clippy::cast_possible_truncation)] // some sixty
        let many = (t.long() / DASH) as i32;
        for n in (0..many).step_by(2) {
            if let Some([a, b]) = wood::dash(face, n) {
                let lie = Lie::over(Some(body), a, self.along, (b - a).normalize_or(into));
                wood::draw(lines, a, b, &lie);
            }
        }
    }
}

impl At {
    /// Whether it is a knife held so.
    pub(in crate::work_view) fn carves(&self) -> bool {
        self.file.as_ref().is_some_and(|f| f.knife.is_some())
    }

    /// A frame of a knife in the hand, and what is to be told of it.
    pub(in crate::work_view) fn carved(&mut self, dt: f64, c: &Connection) -> Option<Stroke> {
        let mut f = self.file?;
        let round = f.feels(c, 0.0, NEAR);
        let was = f.at;
        let mut tells = None;
        if let Some(mut t) = self.taking.take() {
            t.ends |= !self.held || !c.solids.contains_key(&t.body);
            if !t.ends {
                f.takes(dt, &round, &mut t);
            }
            let now = c.drawn_at();
            let due = now >= self.told + EVERY && t.gone > t.told + 0.5e-3;
            if due || (t.ends && t.gone > t.told) {
                (self.told, t.told) = (now, t.gone);
                tells = Some(Stroke {
                    target: Target {
                        body: Some(t.body),
                        at: t.from,
                        seen: now,
                    },
                    into: t.into,
                    along: f.along,
                    travel: TAKES[f.angle.notch()],
                    swept: f.world(t.toward) * t.gone,
                    narrow: true,
                });
            }
            f.on = Some(t.body);
            self.taking = Some(t).filter(|t| !t.ends);
        } else {
            let bites = f.roams(dt, round);
            if !reach::within(self.centre, self.centre.normalize(), f.at) {
                (f.at, f.goes) = (was, DVec2::ZERO);
            }
            self.taking = bites.and_then(|b| f.bites(c, b, was));
        }
        self.is_there(f);
        tells
    }

    /// The edge at work, as the shavings want it.
    pub(in crate::work_view) fn shaves(&self) -> Option<Pushed> {
        let (t, f) = (self.taking.as_ref()?, self.file.as_ref()?);
        let way = f.world(f.knife.as_ref()?.way);
        Some(Pushed {
            body: t.body,
            on: f.at,
            into: f.way_in(),
            way,
            takes: Some((
                t.shaving.thick(t.gone),
                f.along * (0.5 * f.blade.edge.length),
            )),
        })
    }
}
