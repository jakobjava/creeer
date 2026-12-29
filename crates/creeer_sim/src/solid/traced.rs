//! Lines that come off a drawn sheet onto what it lies on (ADR-0148): which solids are sheets,
//! what of their lines a palm is over, and how it is laid piece by piece without a line being
//! there twice.

use super::{MARK_SMUDGE, MAX_MARKS, Mark, SolidBody};
use creeer_math::glam::DVec3;

/// What passes a line or a point through to what is under it: at most this thick, and at least
/// this broad (m; ADR-0105).
const SHEET_THICK: f64 = 0.003;
const SHEET_BROAD: f64 = 0.02;
/// A line is given off in parts no longer than this (m): what of it the palm was over.
const PART: f64 = 0.003;
/// Two ends this near are one (m), and a line this near to another is that line: under half the
/// width it is drawn with.
const MEETS: f64 = 5e-5;
const SAME: f64 = 1.5e-4;

/// How far `p` is from the line from `a` to `b` (m).
fn off(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let long = b - a;
    let share = (p - a).dot(long) / long.length_squared().max(1e-18);
    (p - (a + long * share.clamp(0.0, 1.0))).length()
}

impl SolidBody {
    /// Whether it is a sheet: thin, and broad for that (a thin rod is none). Its shape alone.
    pub fn is_sheet(&self) -> bool {
        self.bounds().is_some_and(|(lo, hi)| {
            let mut size = (hi - lo).to_array();
            size.sort_by(f64::total_cmp);
            size[0] <= SHEET_THICK && size[1] >= SHEET_BROAD
        })
    }

    /// The parts of its lines (not of the smudges about them) within `wide` of a hand's middle gone from `from` to `to` (m, its
    /// own frame).
    pub fn lines_under(&self, (from, to): (DVec3, DVec3), wide: f64) -> Vec<Mark> {
        let near = |m: &&Mark| {
            let half = 0.5 * (m.b - m.a).length();
            m.style != MARK_SMUDGE && off(m.midpoint(), from, to) <= wide + half
        };
        let mut under = Vec::new();
        for m in self.marks.iter().filter(near) {
            let long = m.b - m.a;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // some hundred
            let many = ((long.length() / PART).ceil() as u32).max(1);
            for k in 0..many {
                let at = |k: u32| m.a + long * (f64::from(k) / f64::from(many));
                let (a, b) = (at(k), if k + 1 == many { m.b } else { at(k + 1) });
                if off((a + b) * 0.5, from, to) <= wide {
                    let style = m.style;
                    under.push(Mark { a, b, style });
                }
            }
        }
        under
    }

    /// Lays `part` of a line unless it is there, going on with the line it meets the end of.
    /// Returns which of its marks is new or has grown.
    pub fn lay_traced(&mut self, part: Mark) -> Option<usize> {
        let Mark { a, b, style } = part;
        if !a.is_finite() || !b.is_finite() {
            return None;
        }
        let dot = |m: &Mark| m.a == m.b;
        let there = |m: &Mark| {
            m.style == style
                && dot(m) == dot(&part)
                && off(a, m.a, m.b) < SAME
                && off(b, m.a, m.b) < SAME
        };
        if self.marks.iter().any(there) {
            return None;
        }
        if !dot(&part) {
            let grows = |m: &Mark| {
                let straight = |from: DVec3, to: DVec3, on: DVec3| {
                    let way = to - from;
                    way.dot(on - to) > 0.0 && off(to, from, on) < MEETS
                };
                if m.style != style || dot(m) {
                    return None;
                }
                [(a, b), (b, a)].into_iter().find_map(|(near, far)| {
                    if (m.b - near).length() < MEETS && straight(m.a, m.b, far) {
                        Some(Mark { b: far, ..*m })
                    } else if (m.a - near).length() < MEETS && straight(m.b, m.a, far) {
                        Some(Mark { a: far, ..*m })
                    } else {
                        None
                    }
                })
            };
            let grown = (self.marks.iter().enumerate()).find_map(|(i, m)| Some((i, grows(m)?)));
            if let Some((i, m)) = grown {
                self.marks[i] = m;
                return Some(i);
            }
        }
        (self.marks.len() < MAX_MARKS).then(|| {
            self.marks.push(part);
            self.marks.len() - 1
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{FaceSurface, MARK_LINE, MARK_PRICK, SolidBase};
    use super::*;

    fn of(half: DVec3) -> SolidBody {
        let surface = FaceSurface::CutWood;
        SolidBody::from_base(SolidBase::Box { half, surface }, "paper", 750.0, None)
    }

    fn line(a: (f64, f64), b: (f64, f64)) -> Mark {
        let at = |(x, y)| DVec3::new(x, y, 0.0005);
        let (a, b, style) = (at(a), at(b), MARK_LINE);
        Mark { a, b, style }
    }

    #[test]
    fn a_sheet_is_thin_and_broad() {
        assert!(of(DVec3::new(0.18, 0.18, 0.0005)).is_sheet());
        assert!(!of(DVec3::new(0.35, 0.06, 0.011)).is_sheet());
        assert!(!of(DVec3::new(0.1, 0.001, 0.001)).is_sheet());
    }

    /// Rubbed in patches, out of order and more than once, a line is one line in the end.
    #[test]
    fn a_line_rubbed_in_patches_is_one_line() {
        let mut sheet = of(DVec3::new(0.18, 0.18, 0.0005));
        let whole = line((-0.1, 0.0), (0.1, 0.0));
        sheet.marks.push(whole);
        let mut wood = of(DVec3::splat(0.2));
        for x in [-0.09, -0.05, -0.07, -0.02, 0.0, 0.03, 0.03, 0.08, 0.06] {
            let hand = DVec3::new(x, 0.02, 0.0005);
            for part in sheet.lines_under((hand, hand), 0.035) {
                wood.lay_traced(part);
            }
        }
        let long: f64 = wood.marks.iter().map(|m| (m.b - m.a).length()).sum();
        assert!((long - 0.2).abs() < 1e-3, "{long} m of 0.2 m");
        assert!(wood.marks.len() <= 2, "{:?}", wood.marks);
    }

    /// Only what the hand was over, and all of its way.
    #[test]
    fn only_what_the_hand_goes_over_is_given_off() {
        let mut sheet = of(DVec3::new(0.18, 0.18, 0.0005));
        sheet.marks.push(line((-0.15, 0.0), (0.15, 0.0)));
        sheet.marks.push(line((-0.15, 0.1), (0.15, 0.1)));
        let way = (DVec3::new(-0.05, 0.0, 0.0), DVec3::new(0.05, 0.0, 0.0));
        let under = sheet.lines_under(way, 0.04);
        let far = under.iter().map(|m| m.a.x.abs().max(m.b.x.abs()));
        assert!(under.iter().all(|m| m.a.y.abs() < 1e-12));
        assert!((far.fold(0.0, f64::max) - 0.09).abs() < 0.003);
    }

    /// Corners stay corners, a line of its own beside it stays one, and a prick is laid once.
    #[test]
    fn corners_and_pricks_stay_what_they_are() {
        let mut wood = of(DVec3::splat(0.2));
        assert_eq!(wood.lay_traced(line((0.0, 0.0), (0.003, 0.0))), Some(0));
        assert_eq!(wood.lay_traced(line((0.003, 0.0), (0.003, 0.003))), Some(1));
        assert_eq!(wood.lay_traced(line((0.0, 0.001), (0.003, 0.001))), Some(2));
        let mut dot = line((0.05, 0.05), (0.05, 0.05));
        dot.style = MARK_PRICK;
        assert_eq!(wood.lay_traced(dot), Some(3));
        assert_eq!(wood.lay_traced(dot), None);
        assert_eq!(wood.marks.len(), 4);
    }
}
