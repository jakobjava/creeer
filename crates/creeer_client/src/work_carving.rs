//! A knife held in the hand at a piece that stands (`work_held.rs`, ADR-0160), as a file is: its edge
//! is where the mouse has it and only the wood stops it. Near the wood it lies along that, facing the
//! way the hand goes. The button held and pushed on, it takes one shaving, laid out as it begins
//! (`solid::bar::glide`), as thick as the wheel has it tilted for; pushed on again it takes the next.

use super::*;
use creeer_sim::solid::bar::glide::profile::{Profile, Surface};

/// How thick a shaving it is tilted for, a notch of the wheel each (m), and which at first.
pub(super) const TAKES: [f64; 9] = [
    0.1e-3, 0.15e-3, 0.2e-3, 0.3e-3, 0.45e-3, 0.65e-3, 0.95e-3, 1.4e-3, 2.0e-3,
];
const FIRST: f64 = 3.0;
/// How far its back is raised off the wood for the thinnest and the thickest (rad: 8 and 30 degrees),
/// by how much more it is tried where there is no room for that, and how far at most.
const RAISED: (f64, f64) = (0.14, 0.52);
const RAISES: f64 = 0.17;
const RAISED_MOST: f64 = 2.3;
/// How fast it is turned in the hand (rad/s).
const TURNS: f64 = 14.0;
/// Wood this near it lies along (m); and it turns to face the way the hand has lately gone so far (m).
const ALONG_IT: f64 = 0.010;
/// A side of the piece no farther than this from where it is aimed at on its face is what it is brought to (m).
const AIMED: f64 = 0.045;
pub(super) const FACES: f64 = 2.5e-3;
/// Pushed so far it is known which way (m), with the wood no farther off than this it bites.
const SAYS: f64 = 1.2e-3;
const BITES: f64 = 3.0e-3;
/// It bites where the push began, if that is no farther back than this (m).
const BEGAN: f64 = 4.0e-3;
/// What it has just cut may still be drawn uncut: it is lifted out of that, no higher than this (m).
const LIFTS: f64 = 5.0e-3;
/// In anything else it comes out the shortest of so many ways round, no farther than this (m).
const WAYS: i32 = 24;
const ALL_THROUGH: f64 = 0.05;

/// How a knife is in the hand, seen along it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Knife {
    /// Half how thick the blade is and half how tall (m).
    half: DVec2,
    /// The way its back is from its edge, the way that faces along the wood, and the way out of that.
    back: DVec2,
    pub(super) way: DVec2,
    pub(super) out: DVec2,
    /// The way the hand has lately gone, and since the push began (m); where that was (the world).
    pub(super) went: DVec2,
    pub(super) pushed: DVec2,
    from: DVec3,
    /// The button is held, and since then a shaving was begun: it goes on the same way.
    held: bool,
    pub(super) begun: bool,
}

/// The wood round it, each piece by itself.
pub(super) fn pieces(round: Round) -> Vec<(EntityId, Profile)> {
    let mut found: Vec<(EntityId, Profile)> = Vec::new();
    for (id, of) in round.whose.into_iter().zip(round.of) {
        match found.last_mut().filter(|f| f.0 == id) {
            Some(f) => f.1.0.push(of),
            None => found.push((id, Profile(vec![of]))),
        }
    }
    found
}

/// The surface nearest to `p`, and whose it is.
pub(super) fn nearest(
    wood: &[(EntityId, Profile)],
    p: DVec2,
    within: f64,
) -> Option<(EntityId, Surface)> {
    let off = |s: &(EntityId, Surface)| (s.1.at - p).length();
    (wood.iter())
        .filter_map(|(id, of)| Some((*id, of.nearest(p, within)?)))
        .min_by(|a, b| off(a).total_cmp(&off(b)))
}

/// The way out for an edge that is in the wood, toward `out` if that is near, else the shortest. (Lifted
/// that one way only, in a piece that lay in the gap beside it, it stayed there however the hand went.)
fn out_of(bar: &Across, round: &[Outline], out: DVec2) -> DVec2 {
    let far = |way: DVec2, most: f64| Some((way, bar.clears(round, way, most)?));
    let round_it =
        (0..WAYS).map(|k| turned(out, std::f64::consts::TAU / f64::from(WAYS) * f64::from(k)));
    let least = far(out, LIFTS).or_else(|| {
        (round_it.filter_map(|way| far(way, ALL_THROUGH))).min_by(|a, b| a.1.total_cmp(&b.1))
    });
    least.map_or(DVec2::ZERO, |(way, far)| {
        way * if far > 0.0 { far + SKIN } else { 0.0 }
    })
}

impl Knife {
    /// The blade in hand: as thick and as tall as its piece there.
    fn of(c: &Connection, blade: &Blade) -> Self {
        let (tall, thick) = knock::sizes(c, &blade.edge);
        Self {
            half: DVec2::new(0.5 * thick, 0.5 * tall),
            back: DVec2::Y,
            way: DVec2::NEG_X,
            out: DVec2::Y,
            went: DVec2::ZERO,
            pushed: DVec2::ZERO,
            from: DVec3::ZERO,
            held: false,
            begun: false,
        }
    }

    /// Whether its blade would be in nothing, its edge at `at` and its back `back` from there.
    fn has_room(&self, round: &[Outline], at: DVec2, back: DVec2) -> bool {
        // (All but what of it is next to the edge.)
        let tall = 0.8 * self.half.y;
        let bar = Across {
            at: at + back * (2.0 * self.half.y - tall),
            out: back,
            half: DVec2::new((self.half.x - HAIR).max(HAIR), tall),
        };
        bar.clears(round, DVec2::Y, 0.0).is_some()
    }

    /// It turns in the hand toward how it is to lie: along the wood, raised as much as `takes` wants
    /// or as there is room for. Always over the side that is out of the wood.
    pub(super) fn turns(&mut self, dt: f64, round: &[Outline], at: DVec2, notch: usize) {
        #[allow(clippy::cast_precision_loss)] // nine
        let share = notch as f64 / (TAKES.len() - 1) as f64;
        let least = RAISED.0 + (RAISED.1 - RAISED.0) * share;
        let back = |raised: f64| {
            let (sin, cos) = det::sin_cos(raised);
            self.out * sin - self.way * cos
        };
        let ways = std::iter::successors(Some(least), |r| Some(r + RAISES))
            .take_while(|r| *r < RAISED_MOST)
            .map(back);
        let to = (ways.clone().find(|b| self.has_room(round, at, *b))).unwrap_or(back(least));
        let round_from_out = |v: DVec2| det::atan2(self.out.perp_dot(v), self.out.dot(v));
        let (now, to) = (round_from_out(self.back), round_from_out(to));
        let by = (to - now).clamp(-TURNS * dt, TURNS * dt);
        self.back = turned(self.back, by).normalize();
    }

    /// Which way along a surface it faces: the way the hand goes, till a push says so for good.
    fn faces(&mut self, normal: DVec2) {
        self.out = normal;
        let along = normal.perp();
        let hand = self.went.dot(along);
        let way = if self.begun || hand.abs() < FACES {
            self.way.dot(along)
        } else {
            hand
        };
        self.way = along * if way < 0.0 { -1.0 } else { 1.0 };
    }
}

impl Angle {
    /// Which of the thicknesses it is held for.
    pub(super) fn notch(&self) -> usize {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // nine
        let notch = (FIRST + self.thicker).round() as usize;
        notch.min(TAKES.len() - 1)
    }

    pub(super) fn thicker_by(&mut self, notches: f64) {
        #[allow(clippy::cast_precision_loss)] // nine
        let most = (TAKES.len() - 1) as f64 - FIRST;
        self.thicker = (self.thicker + notches).clamp(-FIRST, most);
    }
}

impl Held {
    /// A knife brought to the surface nearest to where it was aimed, facing down that or to the left.
    pub(super) fn carving(mut self, c: &Connection) -> Option<Self> {
        let mut k = Knife::of(c, &self.blade);
        let wood = pieces(self.feels(c, 0.0, AIMED));
        let (_, s) = nearest(&wood, DVec2::ZERO, AIMED)?;
        self.at += self.world(s.at + s.normal * OFF);
        k.way = (DVec2::NEG_Y + DVec2::NEG_X * 0.5).normalize();
        k.faces(s.normal);
        let round = self.feels(c, 0.0, NEAR);
        for _ in 0..20 {
            k.turns(1.0, &round.of, DVec2::ZERO, self.angle.notch());
        }
        self.knife = Some(k);
        Some(self)
    }

    /// The button pressed or let go.
    pub(super) fn press_knife(&mut self, held: bool) {
        if let Some(k) = &mut self.knife {
            (k.held, k.begun, k.pushed) = (held, false, DVec2::ZERO);
        }
    }

    /// How far the hand brings it in a frame.
    pub(super) fn comes_by(&mut self, dt: f64) -> DVec2 {
        let step = (self.goes * (FOLLOWS_HAND * dt).min(1.0)).clamp_length_max(MOVED * dt);
        self.goes -= step;
        step
    }

    /// A frame of it, no shaving under way: it goes with the hand and slides along what it meets. The
    /// wood it is at, if it is pushed on over that now: whose, where, and which way.
    pub(super) fn roams(&mut self, dt: f64, round: Round) -> Option<(EntityId, Surface, DVec2)> {
        let mut k = self.knife?;
        let step = self.comes_by(dt);
        let mut bar = Across::edge(DVec2::ZERO);
        bar.at += out_of(&bar, &round.of, k.out);
        self.slides(&mut bar, &round.of, step);
        k.went = (k.went * (1.0 - FORGETS * dt).max(0.0) + step).clamp_length_max(2.0 * FACES);
        if k.held {
            if k.pushed == DVec2::ZERO {
                k.from = self.at;
            }
            k.pushed += step;
            if k.begun && k.pushed.dot(k.way) < 0.0 {
                k.pushed = DVec2::ZERO; // (Drawn back, to push again.)
            }
        }
        let was = self.at;
        self.at += self.world(bar.at);
        let of = round.of.clone();
        let wood = pieces(round);
        let near = nearest(&wood, bar.at, ALONG_IT);
        if let Some((_, s)) = near {
            k.faces(s.normal);
        }
        k.turns(dt, &of, bar.at, self.angle.notch());
        self.knife = Some(k);
        let toward = k.pushed.try_normalize().filter(|_| {
            k.held && k.pushed.length() > SAYS && (!k.begun || k.pushed.dot(k.way) > 0.0)
        })?;
        // (From where the push began, if that was at the wood.)
        let off = k.from - was;
        let from = DVec2::new(off.dot(self.right), off.dot(self.up));
        let from = if (from - bar.at).length() < BEGAN {
            from
        } else {
            bar.at
        };
        let (body, s) = nearest(&wood, from, BITES).or(nearest(&wood, bar.at, BITES))?;
        Some((body, s, toward))
    }

    /// The tool's turn and where its grip is, for a knife.
    pub(super) fn knife_tool(&self, k: &Knife) -> (DQuat, DVec3) {
        let e = &self.blade.edge;
        let frame = |along: DVec3, out: DVec3| DMat3::from_cols(along, out, along.cross(out));
        let turn = frame(self.along, self.world(-k.back)) * frame(e.along, e.out).transpose();
        let turn = DQuat::from_mat3(&turn).normalize();
        (turn, self.at - turn * (e.at - self.blade.grip))
    }

    /// The way into the wood by it.
    pub(super) fn knife_into(&self, k: &Knife) -> DVec3 {
        self.world(-k.out)
    }
}
