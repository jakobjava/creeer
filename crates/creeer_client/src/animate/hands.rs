//! The fingers (G1.4b, ADR-0027 decision 2): three bones a digit in the skin, posed from each
//! hand's frame. The ragdoll's hand is one segment; its digits are drawn only.
//!
//! - **Relaxed** as measured: fifteen men's hands hanging relaxed at their sides, the forearm
//!   neutral (Lee, Mo, Hwang, Wang and Jung, "Relaxed hand postures", Vicon, 26 markers): the
//!   fingers' knuckle (MCP), middle (PIP) and last (DIP) joints bent index 28.4°, 25.5°, 13.1°;
//!   middle 32.8°, 30.1°, 12.7°; ring 24.7°, 34.5°, 11.7°; little 16.6°, 32.1°, 15.6°; the
//!   thumb's knuckle 46.1° and last joint 8.5° (its base not measured: as modelled). The
//!   fingers together (the model's are spread as Blender Studio's base mesh is).
//! - **Gripping** a handle: each bone turned in from the knuckle out until it meets the handle
//!   (a cylinder as thick as the handle and the finger's half thickness), as a hand closes on
//!   what it holds; the thumb round the other side.

use creeer_art::model_skin::Bone;
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones::{DIGITS, finger_bone};

/// The relaxed hand's joints, by digit from the thumb, from the hand out (degrees).
const RELAXED: [[f64; 3]; 5] = [
    [0.0, 46.1, 8.5],
    [28.4, 25.5, 13.1],
    [32.8, 30.1, 12.7],
    [24.7, 34.5, 11.7],
    [16.6, 32.1, 15.6],
];
/// The most each joint bends gripping (rad): a knuckle and the fingers' joints about a right
/// angle and a little more, their range.
const MOST: [f64; 3] = [1.75, 1.9, 1.4];
/// A finger's half thickness in its glove (m): what lies between its bones and a handle.
const FINGER: f64 = 0.011;
/// The steps a hand closes in (each joint bends at most a 400th of its range a step).
const CLOSING: u16 = 400;
/// The last bone's length, over the middle one's: its tip lies past its head by this share
/// of the middle bone (Hamilton and Dunsmuir: the middle joint to the last 1.3 times the last
/// to the tip).
const DISTAL: f64 = 1.3;

/// One digit at rest: each bone's head, its direction and the axis it bends about (positive
/// towards the palm), and the turn about the palm's normal that lays it beside the middle
/// finger.
#[derive(Clone, Debug)]
struct Digit {
    heads: [DVec3; 3],
    axes: [DVec3; 3],
    together: DQuat,
}

/// One hand at rest: its segment, its digits from the thumb, its palm's normal (out of the
/// palm) and where a handle lies across it.
#[derive(Clone, Debug)]
struct Hand {
    segment: usize,
    digits: [Digit; 5],
    thumb: thumb::Thumb,
    palm: DVec3,
    across: DVec3,
    knuckles: DVec3,
    down: DVec3,
    /// The wrist joint (the hand's bone's head).
    wrist: DVec3,
}

/// A hand's bends (rad): each finger's joints from the hand out, from the index; the thumb's
/// base, spread out before the palm and brought across it (`hands_thumb.rs`), and its joints.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bends {
    fingers: [[f64; 3]; 4],
    base: [f64; 2],
    thumb: [f64; 2],
}

impl Bends {
    /// Every joint straight.
    const OPEN: Self = Self {
        fingers: [[0.0; 3]; 4],
        base: [0.0; 2],
        thumb: [0.0; 2],
    };

    /// Relaxed, as measured.
    fn relaxed() -> Self {
        let r = RELAXED.map(|d| d.map(f64::to_radians));
        Self {
            fingers: [r[1], r[2], r[3], r[4]],
            base: [0.0; 2],
            thumb: [r[0][1], r[0][2]],
        }
    }
}

/// How a hand is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hold {
    /// Relaxed, as measured.
    Relaxed,
    /// Open: every joint straight, the fingers together (laid flat on what they hold).
    Open,
    /// Closed on a handle of this radius (m) across the palm.
    Grip(f64),
    /// Closed on a handle of this radius (m) that lies slantwise in the fist, from the heel of the
    /// palm out over the index finger's root (`hands_slant.rs`).
    Slant(f64),
    /// A thin handle of this radius (m) held as a pencil is (`hands_pinch.rs`).
    Pinch(f64),
    /// Closed on the surface of what it holds (`hands_fit.rs`): each digit's bends.
    Fitted(Bends),
}

/// Both hands' digits at rest, from the model's bones.
#[derive(Clone, Debug)]
pub struct Hands {
    hands: [Hand; 2],
    /// The grips worked out so far: by side and radius.
    grips: std::cell::RefCell<Vec<((usize, u64), Bends)>>,
}

impl Hands {
    /// The hands of a model whose bones are `bones` (the right hand's segment 5, the left's
    /// 11); none if it has no finger bones.
    pub fn new(bones: &[Bone]) -> Option<Self> {
        let head = |name: &str| {
            let b = bones.iter().find(|b| b.name == name)?;
            Some(DVec3::from(b.head.map(f64::from)))
        };
        let side = |tag: char, segment: usize, outward: f64| -> Option<Hand> {
            let heads: Vec<[DVec3; 3]> = DIGITS
                .iter()
                .map(|d| Some([1, 2, 3].map(|k| head(&finger_bone(d, k, tag)))))
                .map(|h| h.and_then(|h| Some([h[0]?, h[1]?, h[2]?])))
                .collect::<Option<_>>()?;
            let wrist = head(if tag == 'R' { "hand.R" } else { "hand.L" })?;
            // The palm's normal, out of it: across the knuckles and down the hand, turned to
            // face the body's middle (the palms are to the thighs at rest).
            let across = (heads[1][0] - heads[4][0]).normalize();
            let down = (heads[2][0] - wrist).normalize();
            let mut palm = across.cross(down).normalize();
            if palm.x * outward > 0.0 {
                palm = -palm;
            }
            let along = |h: &[DVec3; 3]| [(h[1] - h[0]).normalize(), (h[2] - h[1]).normalize()];
            let middle = along(&heads[2])[0];
            let digits = std::array::from_fn(|k| {
                let h = heads[k];
                let [d0, d1] = along(&h);
                // The fingers bend into the palm (the thumb: `hands_thumb.rs`).
                let towards = palm;
                let flat = |d: DVec3| (d - palm * d.dot(palm)).normalize();
                let together = if k == 0 {
                    DQuat::IDENTITY
                } else {
                    DQuat::from_rotation_arc(flat(d0), flat(middle))
                };
                let axis = |d: DVec3| d.cross(towards).normalize();
                Digit {
                    heads: h,
                    // The first bone bends about its axis laid beside the middle finger; the
                    // others about their own, carried by it.
                    axes: [together * axis(d0), axis(d1), axis(d1)],
                    together,
                }
            });
            let knuckles = (1..5).map(|k| heads[k][0]).sum::<DVec3>() / 4.0;
            Some(Hand {
                segment,
                digits,
                thumb: thumb::Thumb::new(heads[0], palm, across),
                palm,
                across,
                knuckles,
                down,
                wrist,
            })
        };
        Some(Self {
            hands: [side('R', 5, -1.0)?, side('L', 11, 1.0)?],
            grips: std::cell::RefCell::default(),
        })
    }

    /// The finger bones' frames (`bones::finger_bones`' order) for the segments' `segments`
    /// (the ragdoll's order), the hands held `hold` (right, left).
    pub fn pose(&self, segments: &[Frame64], hold: [Hold; 2]) -> Vec<Frame64> {
        let mut out = Vec::with_capacity(30);
        for (side, (hand, hold)) in self.hands.iter().zip(hold).enumerate() {
            let base = segments[hand.segment];
            let bends = match hold {
                Hold::Relaxed => Bends::relaxed(),
                Hold::Open => Bends::OPEN,
                Hold::Grip(radius) => self.gripping(side, radius),
                Hold::Slant(radius) => {
                    // (A radius is never less than nothing.)
                    self.cached(side, (-radius).to_bits(), |hand| hand.slanting(radius))
                }
                Hold::Pinch(radius) => {
                    self.cached(side, !radius.to_bits(), |hand| hand.pinching(radius))
                }
                Hold::Fitted(bends) => bends,
            };
            let thumb = hand.thumb.turns(bends.base, bends.thumb);
            out.extend(hand.digits[0].turned(base, thumb));
            for (digit, bends) in hand.digits[1..].iter().zip(bends.fingers) {
                out.extend(digit.bones(base, bends));
            }
        }
        out
    }

    /// Where a tool whose handle is `radius` (m) round lies held in hand `side` (0 the right),
    /// in the model's frame at rest: its origin on the handle's axis amid the fingers, its +y
    /// along the handle out past the index finger's side, its +z (its working end) towards the
    /// fingertips.
    pub fn grip(&self, side: usize, radius: f64) -> Frame64 {
        let hand = &self.hands[side];
        let y = hand.across;
        let z = (hand.down - y * hand.down.dot(y)).normalize();
        let x = y.cross(z);
        let turn = DQuat::from_mat3(&creeer_math::glam::DMat3::from_cols(x, y, z));
        Frame64::new(hand.handle(radius), turn)
    }

    /// Hand `side`'s bends gripping a handle of `radius` (m).
    fn gripping(&self, side: usize, radius: f64) -> Bends {
        self.cached(side, radius.to_bits(), |hand| {
            let fingers = [1, 2, 3, 4].map(|k| hand.wrapped(k, radius));
            let (centre, along) = (hand.handle(radius), hand.across);
            let apart = |p: DVec3| (p - centre).reject_from(along).length() - radius;
            Bends::new(fingers, hand.thumb_on(&apart, &hand.laid(&fingers)))
        })
    }

    /// Hand `side`'s bends held as `key` says (a handle's radius's bits; pinched, their
    /// opposites), worked
    /// out by `close` once (the closing takes a few hundred steps a finger).
    fn cached(&self, side: usize, key: u64, close: impl Fn(&Hand) -> Bends) -> Bends {
        let key = (side, key);
        let mut cache = self.grips.borrow_mut();
        if let Some(bends) = cache.iter().find(|(k, _)| *k == key) {
            return bends.1;
        }
        let bends = close(&self.hands[side]);
        cache.push((key, bends));
        bends
    }
}

impl Digit {
    /// Its last bone's length (m), from its head to the tip.
    fn tip(&self) -> f64 {
        (self.heads[2] - self.heads[1]).length() / DISTAL
    }

    /// Its bones' frames on the hand's `base`, bent `bends` (rad) from the hand out.
    fn bones(&self, base: Frame64, bends: [f64; 3]) -> [Frame64; 3] {
        let mut turns = [0, 1, 2].map(|j| DQuat::from_axis_angle(self.axes[j], bends[j]));
        turns[0] = (turns[0] * self.together).normalize();
        self.turned(base, turns)
    }

    /// Its bones' frames on the hand's `base`, each turned `turns` with those before it.
    fn turned(&self, base: Frame64, turns: [DQuat; 3]) -> [Frame64; 3] {
        let mut parent = base;
        std::array::from_fn(|j| {
            let turn = turns[j].normalize();
            let h = self.heads[j];
            parent = parent * Frame64::new(h - turn * h, turn);
            parent
        })
    }

    /// Where its bones' heads and tip lie bent `bends`, in the hand's rest frame.
    fn points(&self, bends: [f64; 3], tip: f64) -> [DVec3; 4] {
        let frames = self.bones(Frame64::IDENTITY, bends);
        let last = self.heads[2] - self.heads[1];
        [
            frames[0].transform_point(self.heads[0]),
            frames[1].transform_point(self.heads[1]),
            frames[2].transform_point(self.heads[2]),
            frames[2].transform_point(self.heads[2] + last.normalize() * tip),
        ]
    }
}

impl Hand {
    /// Where a handle of `radius` (m) lies held, in the hand's rest frame: against the palm,
    /// across it, a radius back from the knuckles (the fingers bent round its far side).
    fn handle(&self, radius: f64) -> DVec3 {
        self.knuckles - self.down * radius + self.palm * (radius + FINGER)
    }

    /// The bends of digit `k` closed on a handle of `radius` (m) across the palm.
    fn wrapped(&self, k: usize, radius: f64) -> [f64; 3] {
        let centre = self.handle(radius);
        let reach = radius + FINGER;
        self.closed(k, |p, i| {
            distance_to_line(p[i], p[i + 1], centre, self.across) <= reach
        })
    }

    /// The fingers' joints and tips, bent `fingers`.
    fn laid(&self, fingers: &[[f64; 3]; 4]) -> [[DVec3; 4]; 4] {
        std::array::from_fn(|k| {
            let digit = &self.digits[k + 1];
            digit.points(fingers[k], digit.tip())
        })
    }

    /// The bends of digit `k` closed as a hand closes: its joints bending together, each in
    /// proportion to its range, until a bone meets what it holds (`meets`, given the digit's
    /// points and the bone's index); that bone's joint and those before it stop there, and the
    /// joints beyond go on (the closing of grasp planners such as GraspIt's).
    fn closed(&self, k: usize, meets: impl Fn(&[DVec3; 4], usize) -> bool) -> [f64; 3] {
        let digit = &self.digits[k];
        let tip = digit.tip();
        let meets = |b: &[f64; 3], i: usize| meets(&digit.points(*b, tip), i);
        let mut bends = [0.0; 3];
        let mut moving = 0;
        for step in 1..=CLOSING {
            if moving == 3 {
                break;
            }
            #[allow(clippy::cast_precision_loss)]
            let s = f64::from(step) / f64::from(CLOSING);
            let mut next = bends;
            for j in moving..3 {
                next[j] = MOST[j] * s;
            }
            match (moving..3).find(|&i| meets(&next, i)) {
                Some(i) => moving = i + 1,
                None => bends = next,
            }
        }
        bends
    }
}

/// How near two segments come (m; Ericson, Real-Time Collision Detection, 5.1.9).
fn segment_distance(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> f64 {
    let (u, v, r) = (b - a, d - c, a - c);
    let (uu, vv) = (u.length_squared().max(1e-12), v.length_squared().max(1e-12));
    let (uv, ur, vr) = (u.dot(v), u.dot(r), v.dot(r));
    let across = uu * vv - uv * uv;
    let s = if across > 1e-12 * uu * vv {
        ((uv * vr - ur * vv) / across).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = ((uv * s + vr) / vv).clamp(0.0, 1.0);
    let s = ((uv * t - ur) / uu).clamp(0.0, 1.0);
    (a + u * s - (c + v * t)).length()
}

/// How near the segment from `a` to `b` comes to the line through `c` along `axis`.
fn distance_to_line(a: DVec3, b: DVec3, c: DVec3, axis: DVec3) -> f64 {
    let flat = |p: DVec3| {
        let q = p - c;
        q - axis * q.dot(axis)
    };
    let (a, b) = (flat(a), flat(b));
    let ab = b - a;
    let x = (-a.dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
    (a + ab * x).length()
}

#[path = "hands_fit.rs"]
mod fit;
#[path = "hands_pinch.rs"]
mod pinch;
#[path = "hands_rest.rs"]
mod rest;
#[path = "hands_slant.rs"]
mod slant;
#[path = "hands_thumb.rs"]
mod thumb;
pub use rest::HandShape;

#[cfg(test)]
#[path = "hands_tests.rs"]
mod tests;
