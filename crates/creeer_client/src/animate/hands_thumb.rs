//! The thumb (ADR-0128, decision 4). Its base, the saddle joint at the wrist, does most of its
//! work: it spreads the thumb out before the palm, brings it across, and rolls it as it comes so
//! its pad faces the fingers: 53° of bending and 17° of roll over its whole range (Cooney, Lucca,
//! Chao and Linscheid 1981), and of spreading 42° (theirs) to 60° (clinical norms, from the palm). Its two joints beyond bend across the palm,
//! the way the skin is made to: the thumb is widest across that way, its pad facing it.
//!
//! Closing on something, the base is set in the place, of those it reaches, from which the
//! thumb comes down with its pad on the surface or over the fingers already closed on it,
//! nothing passing through anything, and as near its ease as that allows.

use super::{Bends, DISTAL, FINGER, Hand, RELAXED, segment_distance};
use creeer_math::glam::{DQuat, DVec3};

/// How far the base spreads out before the palm and back beside it, and comes across the palm
/// and away from it, from where it is modelled at ease (rad): 57° and 53° in all. At ease it lies
/// 2 cm before the palm's skin already: half its spread is back into the palm's plane, where it
/// lies with the hand flat on something broad.
const SPREAD: (f64, f64) = (-0.47, 0.52);
const ACROSS: (f64, f64) = (-0.52, 0.40);
/// Its roll over the whole way across (rad: 17°).
const ROLL: f64 = 0.30;
/// The most its knuckle and last joint bend (rad): 60° and 80° (of the 88° it can).
pub(super) const MOST: [f64; 2] = [1.05, 1.40];
/// The places tried each way, and the steps it closes in.
const TRIED: u32 = 8;
const STEPS: u32 = 28;
/// The places along a bone that are held against what it closes on.
const ALONG: [f64; 3] = [0.35, 0.7, 1.0];

/// A thumb at rest: its bones' heads, its first two bones' ways, and the axes its base spreads
/// and comes across about and its joints bend about.
#[derive(Clone, Copy, Debug)]
pub(super) struct Thumb {
    heads: [DVec3; 3],
    ways: [DVec3; 2],
    spread: DVec3,
    across: DVec3,
    bend: DVec3,
    /// Which way about its first bone brings its pad to face the fingers.
    roll: f64,
}

impl Thumb {
    /// The thumb of a hand whose palm faces `palm`, `across` it from the little finger to the
    /// index.
    pub(super) fn new(heads: [DVec3; 3], palm: DVec3, across: DVec3) -> Self {
        let ways = [
            (heads[1] - heads[0]).normalize(),
            (heads[2] - heads[1]).normalize(),
        ];
        let about = |way: DVec3, to: DVec3| way.cross(to.reject_from(way)).normalize();
        // The pad faces across the palm; rolled in, it turns towards the palm.
        let pad = (-across).reject_from(ways[0]).normalize();
        let roll = ways[0].cross(pad).dot(-palm).signum();
        Self {
            heads,
            ways,
            spread: about(ways[0], palm),
            across: about(ways[0], -across),
            bend: about(ways[1], -across),
            roll,
        }
    }

    /// Its base's turn, spread `s` and brought across `a` (rad).
    fn base(&self, [s, a]: [f64; 2]) -> DQuat {
        let roll = self.roll * ROLL * a / (ACROSS.1 - ACROSS.0);
        DQuat::from_axis_angle(self.across, a)
            * DQuat::from_axis_angle(self.spread, s)
            * DQuat::from_axis_angle(self.ways[0], roll)
    }

    /// Its bones' turns, each with the ones before it, its base at `base` and its joints bent
    /// `bends`.
    pub(super) fn turns(&self, base: [f64; 2], bends: [f64; 2]) -> [DQuat; 3] {
        let b = self.base(base);
        [
            b,
            DQuat::from_axis_angle(self.bend, bends[0]),
            DQuat::from_axis_angle(self.bend, bends[1]),
        ]
    }

    /// Its last bone's length to the tip (m).
    fn tip(&self) -> f64 {
        (self.heads[2] - self.heads[1]).length() / DISTAL
    }

    /// Its joints and tip, and the way its pad faces, so posed.
    fn points(&self, base: [f64; 2], bends: [f64; 2]) -> ([DVec3; 4], DVec3) {
        let [b, k, l] = self.turns(base, bends);
        let one = b * (self.heads[1] - self.heads[0]);
        let (bk, bkl) = (b * k, b * k * l);
        let p1 = self.heads[0] + one;
        let p2 = p1 + bk * (self.heads[2] - self.heads[1]);
        let p3 = p2 + bkl * (self.ways[1] * self.tip());
        (
            [self.heads[0], p1, p2, p3],
            bkl * self.bend.cross(self.ways[1]),
        )
    }
}

impl Hand {
    /// The thumb closed on a surface (`apart`: how far a point is from it, m) and over the
    /// fingers closed on it, `fingers` each one's joints and tip: its base and its bends.
    pub(super) fn thumb_on(
        &self,
        apart: &dyn Fn(DVec3) -> f64,
        fingers: &[[DVec3; 4]; 4],
    ) -> ([f64; 2], [f64; 2]) {
        let thumb = &self.thumb;
        // How clear a bone is of the surface and of the fingers (m, negative within).
        let clear = |a: DVec3, b: DVec3| {
            let surface = (ALONG.iter())
                .map(|&t| apart(a.lerp(b, t)))
                .fold(f64::MAX, f64::min)
                - FINGER;
            let finger = (fingers.iter())
                .flat_map(|f| [(f[0], f[1]), (f[1], f[2]), (f[2], f[3])])
                .map(|(c, d)| segment_distance(a, b, c, d))
                .fold(f64::MAX, f64::min)
                - 2.0 * FINGER;
            surface.min(finger)
        };
        // How far the pad is from what it faces, and how squarely it does.
        let pad = |p: &[DVec3; 4], faces: DVec3| {
            let at = p[2].lerp(p[3], 0.7);
            let gap = clear(at, at + (p[3] - at) * 0.01);
            let nearer = clear(at + faces * 0.006, at + faces * 0.006 + (p[3] - at) * 0.01);
            (gap.max(0.0), ((gap - nearer) / 0.006).clamp(-1.0, 1.0))
        };
        let ease = [RELAXED[0][1].to_radians(), RELAXED[0][2].to_radians()];
        let mut best = (f64::MAX, ([0.0; 2], ease));
        let between =
            |(lo, hi): (f64, f64), k: u32| lo + (hi - lo) * f64::from(k) / f64::from(TRIED - 1);
        for (i, j) in (0..TRIED).flat_map(|i| (0..TRIED).map(move |j| (i, j))) {
            let base = [between(SPREAD, i), between(ACROSS, j)];
            let (p, _) = thumb.points(base, [0.0; 2]);
            // Straight, how far it is in what it holds (the root lies in the palm's flesh).
            let deep = (-clear(p[0].lerp(p[1], 0.5), p[1]))
                .max(-clear(p[1], p[2]))
                .max(-clear(p[2], p[3]))
                .max(0.0);
            let bends = if deep > 0.0 {
                [0.0; 2]
            } else {
                thumb.closed(base, &clear)
            };
            let (p, faces) = thumb.points(base, bends);
            let (gap, square) = pad(&p, faces);
            let strain: f64 = [
                base[0] / 0.6,
                base[1] / 0.6,
                (bends[0] - 0.35) / 0.8,
                (bends[1] - 0.35) / 0.9,
            ]
            .map(|x| x * x)
            .iter()
            .sum();
            // Pressing back towards the palm, against it and the fingers, as far as the thing has
            // a side to press on so: over a stick, not laid beside it.
            let at = p[2].lerp(p[3], 0.7);
            let back = (apart(at + self.palm * 0.006) - apart(at)) / 0.006;
            let cost = 400.0 * deep
                + 60.0 * gap.min(0.03)
                + 0.8 * (1.0 - square)
                + 0.8 * (1.0 - back)
                + 0.35 * strain;
            if cost < best.0 {
                best = (cost, (base, bends));
            }
        }
        best.1
    }
}

impl Thumb {
    /// Its joints bent together until a bone meets something (`clear` of it by none): that
    /// joint and the one before stop there.
    fn closed(&self, base: [f64; 2], clear: &dyn Fn(DVec3, DVec3) -> f64) -> [f64; 2] {
        let mut bends = [0.0; 2];
        let mut moving = 0;
        for step in 1..=STEPS {
            let s = f64::from(step) / f64::from(STEPS);
            let mut next = bends;
            for j in moving..2 {
                next[j] = MOST[j] * s;
            }
            let (p, _) = self.points(base, next);
            match (moving..2).find(|&j| clear(p[j + 1], p[j + 2]) <= 0.0) {
                Some(1) => break,
                Some(_) => moving = 1,
                None => bends = next,
            }
        }
        bends
    }
}

impl Bends {
    /// A hand's bends: each finger's joints from the hand out, the thumb's base and joints.
    pub(super) fn new(fingers: [[f64; 3]; 4], (base, bends): ([f64; 2], [f64; 2])) -> Self {
        Self {
            fingers,
            base,
            thumb: bends,
        }
    }
}
