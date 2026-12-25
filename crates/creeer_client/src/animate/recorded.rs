//! The upper body's movement as a person was recorded making it (`data/motion/gait.ron`, made by
//! `art/motion/gait_curves.py`; ADR-0141): how the chest turns against the hips, and when the arms
//! swing, bend and hang loose over a stride. How far they swing is measured (`upper.rs`).

use creeer_math::det;
use serde::Deserialize;
use std::f64::consts::TAU;
use std::sync::OnceLock;

/// An angle over the stride: its mean and three waves (cosine, sine) of the phase.
#[derive(Clone, Copy, Debug, Deserialize)]
struct Curve {
    mean: f64,
    waves: [(f64, f64); 3],
}

impl Curve {
    fn at(&self, phase: f64) -> f64 {
        let mut k = 0.0;
        self.waves.iter().fold(self.mean, |sum, (cos, sin)| {
            k += TAU * phase;
            sum + cos * det::cos(k) + sin * det::sin(k)
        })
    }

    /// This one `share` of the way to `other`, off its mean only.
    fn moves(&self, other: &Self, share: f64, phase: f64) -> f64 {
        let off = |c: &Self| c.at(phase) - c.mean;
        off(self) + (off(other) - off(self)) * share
    }

    fn mixed(&self, other: &Self, share: f64, phase: f64) -> f64 {
        let (a, b) = (self.at(phase), other.at(phase));
        a + (b - a) * share
    }
}

/// A gait's curves (degrees; `swing` and `elbow` from −1 to 1).
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Curves {
    turn: Curve,
    lean: Curve,
    out: Curve,
    inward: Curve,
    wrist: Curve,
    swing: Curve,
    elbow: Curve,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Gaits {
    walk: Curves,
    run: Curves,
}

/// How much of the recorded run's chest is taken: it was acted, ±44° against the hips; a runner's
/// is some 15° (an estimate: what the counter-swing of legs at a run asks of the trunk).
const RUN_CHEST: f64 = 0.35;

fn gaits() -> &'static Gaits {
    static GAITS: OnceLock<Gaits> = OnceLock::new();
    GAITS.get_or_init(|| {
        ron::from_str(include_str!("../../../../data/motion/gait.ron"))
            .expect("data/motion/gait.ron")
    })
}

/// An arm at a phase (degrees): where in its swing and its elbow's bend it is (−1 to 1), how far
/// out from the body it has moved off its middle, how far the forearm is turned inward, and how
/// far the loose hand trails ahead of or behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Arm {
    pub swing: f64,
    pub elbow: f64,
    pub out: f64,
    pub inward: f64,
    pub wrist: f64,
}

/// The arm of `side` (0: the right) at `phase` of the stride (0: the right foot lands), `running`
/// (0 to 1) of the way from a walk to a run.
pub(super) fn arm(side: usize, phase: f64, running: f64) -> Arm {
    let Gaits { walk, run } = gaits();
    let phase = if side == 0 { phase } else { phase + 0.5 };
    let mixed = |of: fn(&Curves) -> &Curve| of(walk).mixed(of(run), running, phase);
    let moves = |of: fn(&Curves) -> &Curve| of(walk).moves(of(run), running, phase);
    Arm {
        swing: mixed(|c| &c.swing),
        elbow: mixed(|c| &c.elbow),
        out: moves(|c| &c.out),
        inward: mixed(|c| &c.inward),
        wrist: moves(|c| &c.wrist),
    }
}

/// How the chest is turned against the hips at `phase` (degrees): to its left, and leaning to its
/// right.
pub(super) fn chest(phase: f64, running: f64) -> [f64; 2] {
    let Gaits { walk, run } = gaits();
    let of = |curve: fn(&Curves) -> &Curve| {
        let (a, b) = (curve(walk).at(phase), RUN_CHEST * curve(run).at(phase));
        a + (b - a) * running
    };
    [of(|c| &c.turn), of(|c| &c.lean)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recorded_stride_closes_and_its_sides_are_alike() {
        for running in [0.0, 0.5, 1.0] {
            for k in 0..20 {
                let phase = f64::from(k) / 20.0;
                let (a, b) = (arm(0, phase, running), arm(1, phase + 0.5, running));
                for (a, b) in [
                    (a.swing, b.swing),
                    (a.elbow, b.elbow),
                    (a.inward, b.inward),
                    (a.wrist, b.wrist),
                ] {
                    assert!((a - b).abs() < 1e-9, "{running} {phase}: {a} {b}");
                }
                assert!(a.swing.abs() < 1.05 && a.elbow.abs() < 1.05);
                // Half a stride on the chest is turned as far the other way.
                let (now, then) = (chest(phase, running), chest(phase + 0.5, running));
                assert!((now[0] + then[0]).abs() < 1e-9 && now[0].abs() < 16.0);
            }
        }
    }

    /// The arm swings against its own side's leg, and what is further out follows later: the
    /// shoulder, the elbow, the hand.
    #[test]
    fn the_arm_follows_from_the_shoulder_out() {
        let most = |of: fn(Arm) -> f64| {
            let (mut best, mut at) = (f64::MIN, 0.0);
            for k in 0..200 {
                let phase = f64::from(k) / 200.0;
                let v = of(arm(0, phase, 0.0));
                if v > best {
                    (best, at) = (v, phase);
                }
            }
            at
        };
        let (shoulder, elbow, hand) = (most(|a| a.swing), most(|a| a.elbow), most(|a| a.wrist));
        assert!((0.45..0.6).contains(&shoulder), "{shoulder}");
        assert!(
            shoulder < elbow && elbow < hand && hand < 0.8,
            "{elbow} {hand}"
        );
    }
}
