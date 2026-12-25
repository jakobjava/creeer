//! The parts of a line drawn with a point, from when they are told until the wood has them
//! (ADR-0134): drawn from here meanwhile, one and all. (Let go of after a third of a second, or
//! at the next line's beginning, a line vanished and came back; the user, 2026-12-25.)

use super::Gone;
use creeer_math::glam::DVec3;
use creeer_net::interp::Pose;
use creeer_render::DebugLines;
use creeer_sim::solid::Mark;

/// As dark as a line on the wood is drawn, and this wide each side (m).
const INK: [f32; 4] = [0.020, 0.012, 0.008, 1.0];
const WIDE: f64 = 0.3e-3;
/// How far beside a mark (m) a place on it is: as far as marks laid on in one are off their
/// parts (`solid::marks`), and a part told off its way.
const ON_IT: f64 = 0.7e-3;
/// And past a mark's end (m): less than is seen.
const PAST: f64 = 0.15e-3;
/// Not on the wood after so long (server's ticks: 5 s), it was refused.
const REFUSED: f64 = 300.0;

/// A part told: the way the point went, in the wood's own frame, and when it was told (tick).
#[derive(Clone, Debug)]
pub(super) struct Sent {
    line: Vec<Gone>,
    told: f64,
}

impl Sent {
    pub fn new(line: Vec<Gone>, told: f64) -> Self {
        Self { line, told }
    }

    pub fn line(&self) -> &[Gone] {
        &self.line
    }

    /// Whether `marks` on a face pressed `into` have it, wherever there was wood under it.
    fn is_on(&self, marks: &[Mark], into: DVec3) -> bool {
        let on = |p: DVec3| {
            marks.iter().rev().any(|m| {
                let (way, off) = ((m.b - m.a).reject_from(into), (p - m.a).reject_from(into));
                let (long, ahead) = (way.length(), way.normalize_or_zero());
                let along = off.dot(ahead);
                (off - ahead * along).length() < if long > 0.0 { ON_IT } else { PAST }
                    && (-PAST..=long + PAST).contains(&along)
            })
        };
        let wood: Vec<DVec3> = (self.line.iter())
            .filter(|g| g.wood)
            .map(|g| g.at)
            .collect();
        let Some(last) = wood.len().checked_sub(1) else {
            return true;
        };
        [last, 0, last / 2].into_iter().all(|k| on(wood[k]))
    }
}

/// Lets go of what of `sent` the wood has now.
pub(super) fn forget(sent: &mut Vec<Sent>, marks: &[Mark], into: DVec3, now: f64) {
    sent.retain(|s| now < s.told + REFUSED && !s.is_on(marks, into));
}

/// Draws `line` on a solid posed so, on its face pressed `into`.
pub(super) fn draw(lines: &mut DebugLines, line: &[Gone], pose: &Pose, into: DVec3) {
    let at = |g: &Gone| pose.position + pose.orientation * g.at - into * 0.0004;
    for two in line.windows(2).filter(|w| w[0].wood && w[1].wood) {
        let (a, b) = (at(&two[0]), at(&two[1]));
        let aside = (b - a).cross(into).normalize_or_zero() * WIDE;
        for k in -1..=1 {
            let off = aside * f64::from(k);
            lines.line(a + off, b + off, INK);
        }
    }
}

#[cfg(test)]
#[path = "work_sent_tests.rs"]
mod tests;
