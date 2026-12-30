//! A knife's edge pushed through wood, seen along it (ADR-0160). The whole shaving is known as it
//! begins: it goes the way the hand pushes, a set depth under a smooth line that rests on what stands
//! highest there, so high places go first and what it leaves is smooth, whatever was there. It dives in
//! no steeper than it is held and comes out again where the hand stops. How far it goes, where and
//! which way is the hand's, and how thick it is held to take.

#[path = "profile.rs"]
pub mod profile;
#[path = "straight.rs"]
mod straight;

use super::{Across, Outline, reach};
use creeer_math::glam::DVec2;
use profile::Profile;
pub use straight::straightened;

/// It is laid out in steps so long (m), so many before it at the most and so many behind.
const STEP: f64 = 0.5e-3;
const BEFORE: usize = 240;
const BEHIND: usize = 40;
/// The line that rests on the high places bends in no tighter than this (m, a radius): tighter in a
/// hollow where it would take less than such a share of what it is to, all over its first part (m).
/// (It went over the hollow in the air.) And where the hand stops the edge comes up so (m).
const RESTS: [f64; 4] = [0.080, 0.040, 0.020, 0.010];
const TAKES: f64 = 0.4;
const FIRST: f64 = 0.010;
const COMES_UP: f64 = 0.010;
/// What rises by more than this (m) and more steeply than so (a slope) is a wall: there it ends.
/// (Asked of each step alone, a tooth's side met aslant was a ramp up to its top.)
const WALL: f64 = 2.5e-3;
const RAMP: f64 = 1.0;
/// It begins no farther than this over the wood it is set down on (m): resting on what stands high
/// farther on, it began 9 mm off the hand, in the middle of the tooth, and left a slit there.
const LIFTS: f64 = 1.0e-3;
/// So much shorter it is laid out until it does not (a share), but no shorter than this (m).
const SHORTER: f64 = 0.7;
const SHORT: f64 = 3.0e-3;
/// And what falls so by more than this is beside it, not its way on (m). It goes on over so much air (m), a saw's cut
/// or a notch, and so far past its end: over a wider gap it went on into the next tooth, and down a
/// side to the ground, away from the hand (the user, 2026-12-30: "the knife kinda slipped").
const FALLS_OFF: f64 = 1.5e-3;
const AIR: f64 = 6.0e-3;
/// It begins to dive gently, over so long (m).
const EASES: f64 = 2.0e-3;
/// How steeply an edge held for the thinnest shaving dives, and how much more for each metre thicker.
const DIVES: (f64, f64) = (0.05, 60.0);
/// Pushed no more squarely than this at a face (a sine) it goes the way it is pushed; else along it.
const ALONG: f64 = 0.7;
/// Not all of a face is wood where so much of it from here on is air (m).
const END: f64 = 1.5e-3;
/// And behind it where it falls away more steeply than this (a slope).
const FALLS: f64 = 1.2;

/// How an edge is held: how thick a shaving it is to take (m), and how steeply it dives (its slope).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Set {
    pub takes: f64,
    pub dives: f64,
}

impl Set {
    /// One to take shavings so thick (m): the steeper for it.
    pub fn to(takes: f64) -> Self {
        Self {
            takes,
            dives: DIVES.0 + DIVES.1 * takes,
        }
    }
}

/// A shaving laid out: where the edge goes from where it was set down.
#[derive(Clone, Debug)]
pub struct Shaving {
    from: DVec2,
    way: DVec2,
    /// The way out of the wood, square to that.
    pub out: DVec2,
    /// How far before `from` it comes in, at an end of the wood (m).
    before: f64,
    /// How high the edge is over `from` each step on, and how high the wood was (m; none: air).
    edge: Vec<f64>,
    wood: Vec<Option<f64>>,
}

impl Shaving {
    /// One begun at `p`, at `wood`'s surface or beside its end, pushed `toward`.
    pub fn of(wood: &Profile, p: DVec2, toward: DVec2, set: Set) -> Option<Self> {
        let toward = toward.try_normalize()?;
        let near = wood.nearest(p, 1.0e-3);
        let within = p + toward * STEP;
        let over = [toward.perp(), -toward.perp()].map(|out| (wood.over(within, out), out));
        let thin = if over[1].0 < over[0].0 {
            over[1]
        } else {
            over[0]
        };
        let (way, out) = match near {
            Some(s) if toward.dot(s.normal).abs() < ALONG => {
                let out = toward.perp() * toward.perp().dot(s.normal).signum();
                (toward, out)
            }
            // (At its end it goes in there, else along the face.)
            _ if thin.0 < WALL => (toward, thin.1),
            Some(s) => (toward.reject_from(s.normal).try_normalize()?, s.normal),
            None => (toward, thin.1),
        };
        let level = p.dot(out);
        let look = |on: f64, last: f64| {
            wood.high((way, out), way.dot(p) + on * STEP, last + WALL)
                .filter(|h| *h > level - 0.05)
        };
        // From where it is, on and back, up to what stands in its way.
        let run = |sign: f64, many: usize| {
            let (mut last, mut low, mut top) = (level, level, level);
            let mut found = Vec::new();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // twelve
            let (air, mut none) = ((AIR / STEP) as usize, 0);
            for k in 0..many {
                #[allow(clippy::cast_precision_loss)] // a few hundred
                let high = look(sign * k as f64, last);
                if high.is_some_and(|h| h > low + WALL) {
                    break;
                }
                let high = high.filter(|h| sign < 0.0 || *h > top - FALLS_OFF);
                none = if high.is_some() { 0 } else { none + 1 };
                if none > air {
                    break;
                }
                last = high.unwrap_or(last);
                low = last.min(low + RAMP * STEP);
                top = last.max(top - RAMP * STEP);
                found.push(high);
            }
            found
        };
        let (on, back) = (run(1.0, BEFORE), run(-1.0, BEHIND));
        // (That ends no farther than so in the air past it.)
        let mut wood = on;
        let last = wood.iter().rposition(Option::is_some)?;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // three
        let end = (END / STEP) as usize;
        // (Pushed off the wood, what lies farther on is another's.)
        let first = (wood.iter().position(Option::is_some)).filter(|k| *k <= end)?;
        // (Wood that falls away behind it is another side of the piece.)
        let ends = |(k, high): (usize, &Option<f64>)| {
            #[allow(clippy::cast_precision_loss)]
            let falls = FALLS * k as f64 * STEP;
            high.is_none_or(|h| h < level - falls)
        };
        let air = (back.iter().enumerate().take(end + 1).skip(1)).find(|(k, h)| ends((*k, *h)));
        let from_air = first > 0 || air.is_some();
        // (Set down a hair in from the end, it left that hair of wood standing, a skin.)
        #[allow(clippy::cast_precision_loss)]
        let before = air.map_or(0.0, |(k, _)| (k + 1) as f64 * STEP);
        let start = wood[first].unwrap_or(level);
        let laid = |wood: &[Option<f64>], tight: f64| -> Vec<f64> {
            let rests = rested(&back, wood, tight);
            (0..wood.len())
                .map(|k| {
                    #[allow(clippy::cast_precision_loss)]
                    let on = k as f64 * STEP;
                    let rests = rests[k.clamp(first, last.min(wood.len() - 1))];
                    let to = rests - set.takes;
                    // (Down with the wood, where that falls away before it.)
                    let dived = start.min(rests) - set.dives * on * on / (on + EASES);
                    if from_air { to } else { to.max(dived) }
                })
                .collect()
        };
        // How much of what it could it takes at first.
        let share = |edge: &[f64]| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // twenty
            let many = (FIRST / STEP) as usize;
            let (mut took, mut could) = (0.0, 0.0);
            for (k, (e, h)) in edge.iter().zip(&wood).enumerate().skip(first).take(many) {
                #[allow(clippy::cast_precision_loss)]
                let on = k as f64 * STEP;
                let most = if from_air {
                    set.takes
                } else {
                    set.takes.min(set.dives * on)
                };
                if let Some(h) = h {
                    (took, could) = (took + (h - e).clamp(0.0, most), could + most);
                }
            }
            took >= TAKES * could
        };
        let lifted = |edge: &[f64]| edge[first] > start + LIFTS;
        let mut edge = Vec::new();
        for tight in RESTS {
            edge = laid(&wood, tight);
            if share(&edge) && !lifted(&edge) {
                break;
            }
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        while lifted(&edge) {
            let many = (SHORTER * wood.len() as f64) as usize;
            if (many as f64) * STEP < SHORT + first as f64 * STEP {
                return None;
            }
            wood.truncate(many);
            edge = laid(&wood, RESTS[RESTS.len() - 1]);
        }
        for e in &mut edge {
            *e -= level;
        }
        for h in wood.iter_mut().flatten() {
            *h -= level;
        }
        Some(Self {
            from: p,
            way,
            out,
            before,
            edge,
            wood,
        })
    }

    /// How far it goes at the most (m).
    pub fn long(&self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let long = self.edge.len().saturating_sub(1) as f64 * STEP;
        long
    }

    fn place(&self, on: f64, high: f64) -> DVec2 {
        self.from + self.way * on + self.out * high
    }

    /// How high the edge is `on` (m), and how steeply it rises there.
    fn high(&self, on: f64) -> (f64, f64) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let k = ((on / STEP).max(0.0) as usize).min(self.edge.len().saturating_sub(2));
        let (a, b) = (
            self.edge[k],
            self.edge.get(k + 1).copied().unwrap_or(self.edge[k]),
        );
        #[allow(clippy::cast_precision_loss)]
        let share = (on / STEP - k as f64).clamp(0.0, 1.0);
        (a + (b - a) * share, (b - a) / STEP)
    }

    /// Where the edge is `on` (m), and the way it goes there.
    pub fn at(&self, on: f64) -> (DVec2, DVec2) {
        let on = on.clamp(0.0, self.long());
        let (high, slope) = self.high(on);
        (
            self.place(on, high),
            (self.way + self.out * slope).normalize(),
        )
    }

    /// How thick a shaving it takes `on` (m).
    pub fn thick(&self, on: f64) -> f64 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let k = ((on / STEP).max(0.0) as usize).min(self.wood.len() - 1);
        self.wood[k].map_or(0.0, |h| (h - self.high(on).0).max(0.0))
    }

    /// The way of the edge up to `far` (m), and out of the wood from there.
    pub fn path(&self, far: f64) -> Vec<DVec2> {
        let far = far.clamp(0.0, self.long());
        let mut path = Vec::new();
        if self.before > 0.0 && far > 0.0 {
            path.push(self.place(-self.before, self.high(0.0).0));
        }
        let mut on = 0.0;
        while on < far {
            path.push(self.place(on, self.high(on).0));
            on += STEP;
        }
        let (high, slope) = self.high(far);
        path.push(self.place(far, high));
        let mut up = 0.0;
        while far + up < self.long() && self.thick(far + up) > 0.0 {
            up += STEP;
            // (Never under its own way: begun steeply and let go, it dived on by itself, 17 mm.)
            let to = high + slope * up + 0.5 * up * up / COMES_UP;
            let to = to.max(self.high(far + up).0);
            path.push(self.place(far + up, to));
            let over = far + up;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let k = ((over / STEP) as usize).min(self.wood.len() - 1);
            if self.wood[k].is_none_or(|h| to >= h) {
                break;
            }
        }
        straightened(&path)
    }
}

/// Wood no farther than this over what a shaving found is its own (m).
const ITS_OWN: f64 = 0.2e-3;

impl Shaving {
    /// How high over each straight part of `path` the wood stands that it is laid out in (m). (All up
    /// to 6 mm over it was taken: in a gap no wider than that the next tooth too, up to 3.5 mm deep;
    /// the user, 2026-12-30: "the knife kinda slipped and made a big big cut".)
    pub fn stands(&self, path: &[DVec2]) -> Vec<f64> {
        let seen = |p: DVec2| ((p - self.from).dot(self.way), (p - self.from).dot(self.out));
        let over = |w: &[DVec2]| {
            let ((a, low), (b, high)) = (seen(w[0]), seen(w[1]));
            let slope = (high - low) / (b - a).max(1e-9);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let step = |on: f64| (on / STEP).max(0.0) as usize;
            (self.wood.iter().enumerate())
                .take(step(b) + 2)
                .skip(step(a))
                .filter_map(|(k, h)| {
                    #[allow(clippy::cast_precision_loss)]
                    let on = (k as f64 * STEP).clamp(a, b.max(a));
                    Some((*h)? - low - slope * (on - a))
                })
                .filter(|h| *h > 0.0)
                .map(|h| h + ITS_OWN)
                .fold(0.0, f64::max)
        };
        path.windows(2).map(over).collect()
    }
}

/// How high the smooth line is each step on, that rests on the wood: the lowest that a round thing
/// rolled over it leaves free.
fn rested(back: &[Option<f64>], on: &[Option<f64>], tight: f64) -> Vec<f64> {
    let wood: Vec<Option<f64>> = (back.iter().skip(1).rev().chain(on)).copied().collect();
    #[allow(clippy::cast_precision_loss)]
    let sags = |a: usize, b: usize| {
        let off = a.abs_diff(b) as f64 * STEP;
        off * off / (2.0 * tight)
    };
    let rolled: Vec<f64> = (0..wood.len())
        .map(|c| {
            (wood.iter().enumerate())
                .filter_map(|(q, h)| Some((*h)? - sags(q, c)))
                .fold(f64::NEG_INFINITY, f64::max)
        })
        .collect();
    let behind = back.len().saturating_sub(1);
    (0..on.len())
        .map(|k| {
            (rolled.iter().enumerate())
                .map(|(c, h)| h + sags(c, k + behind))
                .fold(f64::INFINITY, f64::min)
        })
        .collect()
}

impl Across {
    /// The edge itself, as it is felt while it is moved about: next to nothing.
    pub fn edge(at: DVec2) -> Self {
        Self {
            at,
            out: DVec2::Y,
            half: DVec2::splat(0.4e-3),
        }
    }
}

#[cfg(test)]
#[path = "glide_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "glide_gap_tests.rs"]
mod gap_tests;
