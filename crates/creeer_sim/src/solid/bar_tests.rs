//! A bar among outlines (`bar.rs`), against the plain truth: whether two shapes overlap, tried at
//! many places on its way.

use super::super::{FaceSurface, SolidBase};
use super::*;
use creeer_math::det;

/// Numbers that look thrown, from 0 to 1.
struct Dice(u64);

impl Dice {
    fn throw(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        #[allow(clippy::cast_precision_loss)]
        let share = (self.0 >> 33) as f64 / f64::from(1_u32 << 31);
        share
    }

    fn off(&mut self, far: f64) -> DVec2 {
        DVec2::new(self.throw() - 0.5, self.throw() - 0.5) * (2.0 * far)
    }
}

fn turned(rad: f64) -> DVec2 {
    let (s, c) = det::sin_cos(rad);
    DVec2::new(c, s)
}

/// Thrown at thousands of outlines, it stops where it touches them and not before, never goes into
/// one, and is let out of what it is in the shortest way.
#[test]
fn a_bar_stops_where_it_touches() {
    let mut dice = Dice(7);
    let (mut met, mut missed) = (0, 0);
    for _ in 0..4000 {
        let points = (0..7).map(|_| dice.off(0.01)).collect();
        let Some(outline) = around(points).map(Outline) else {
            continue;
        };
        let round = [outline];
        let bar = Across {
            at: turned(dice.throw() * 7.0) * 0.035,
            out: turned(dice.throw() * 7.0),
            half: DVec2::new(0.0075, 0.0025),
        };
        let by = (dice.off(0.012) - bar.at) * 1.5;
        let at = |share: f64| Across {
            at: bar.at + by * share,
            ..bar
        };
        let stop = bar.meets(&round, by);
        let till = stop.map_or(1.0, |s| s.share);
        for k in 0..60 {
            let share = till * f64::from(k) / 60.0;
            assert!(
                round[0].holds(&at(share)).is_none(),
                "in it at {share} of {till}"
            );
        }
        if let Some(stop) = stop {
            met += 1;
            // (Unless it only just brushes by.)
            let w = round[0].within(&bar, by).expect("met");
            let on = at(till + 1e-5);
            let brushes = w.leaves - w.enters < 1e-3 || round[0].holds(&at(till + 1e-2)).is_none();
            assert!(
                brushes || round[0].holds(&on).is_some(),
                "stopped before it"
            );
            assert!(stop.normal.dot(by) < 0.0);
            // Let into it, it comes out again.
            let within = at(till + 0.1);
            if let Some((deep, out)) = round[0].holds(&within) {
                let gone = within.clears(&round, out, 1.0).expect("a way out");
                assert!((gone - deep).abs() < 1e-9, "{gone} m, not {deep}");
                assert!(within.meets(&round, out * 0.01).is_none(), "held in it");
                assert!(within.meets(&round, -out * 0.01).is_some(), "let deeper");
            }
        } else {
            missed += 1;
        }
    }
    println!("{met} met, {missed} passed by");
    assert!(met > 1500 && missed > 100);
}

/// A spike a millimetre thin is met wherever under the bar it stands; and what is beyond the
/// bar's ends is not there for it.
#[test]
fn the_thinnest_spike_is_met_and_nothing_past_the_ends() {
    let half = DVec3::new(0.0005, 0.02, 0.02);
    let surface = FaceSurface::CutWood;
    let spike = SolidBody::from_base(SolidBase::Box { half, surface }, "spruce_c24", 430.0, None);
    let mut seen = Seen {
        from: DVec3::new(0.0, 0.0, 0.03),
        along: DVec3::Y,
        x: DVec3::X,
        y: DVec3::Z,
        ends: (-0.1, 0.1),
    };
    for k in 0..150 {
        let at = DVec2::new(1e-4 * f64::from(k) - 0.0075, 0.0);
        let bar = Across {
            at,
            out: DVec2::NEG_Y,
            half: DVec2::new(0.0075, 0.0025),
        };
        let round = spike.outlines(&seen, 0.05);
        let stop = bar.meets(&round, DVec2::NEG_Y * 0.02).expect("the spike");
        assert!((stop.share * 0.02 - 0.0075).abs() < 1e-9, "{}", stop.share);
        assert!(stop.normal.y > 0.999);
    }
    seen.ends = (0.021, 0.1);
    assert!(spike.outlines(&seen, 0.05).is_empty());
}

/// Of an outline what is between two lines goes from where to where it does.
#[test]
fn an_outline_is_cut_between_two_lines() {
    let slope = Outline(vec![
        DVec2::ZERO,
        DVec2::new(4.0, 0.0),
        DVec2::new(0.0, 4.0),
    ]);
    let near = |a: Option<(f64, f64)>, b: (f64, f64)| {
        let a = a.expect("some of it");
        assert!(
            (a.0 - b.0).abs() < 1e-12 && (a.1 - b.1).abs() < 1e-12,
            "{a:?} {b:?}"
        );
    };
    near(slope.between((1.0, 2.0)), (0.0, 3.0));
    near(slope.over((3.0, 9.0)), (0.0, 1.0));
    assert!(slope.over((4.5, 9.0)).is_none());
}
