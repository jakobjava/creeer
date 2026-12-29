//! Rounds of the group's minimisation for one loose body alone (`minimise.rs`).
//!
//! Of a bench and what lies on it often a single light thing still moves in a tick: an end sawn off
//! tipped 35 mm beside the bench's leg, found its place in 22 rounds, and nothing else moved by as
//! much as the tolerance in any of them; each solved the whole bench. Such a body looks for its
//! place by itself, by its own six equations, the rest held where it is, and then all go on
//! together (ADR-0152; the literature's nonlinear elimination: Lanzkron, Rose and Wilkes 1996, Cai
//! and Li 2011). Where a step ends is still settled by a round of all of them.

use super::blocks::Block;
use super::coupled::Coupled;
use super::group::Member;
use super::line_search::downhill;
use creeer_math::glam::DVec3;

/// It moves alone if nothing else moved by more than this share of what it did in the last round.
const SHARE: f64 = 0.01;
/// It is there when it is this many tolerances off: the rest moves it by more.
const THERE: f64 = 10.0;
/// So many rounds alone a search has.
const ROUNDS: u32 = 24;

/// Which body, if any, moves alone now.
#[derive(Debug, Default)]
pub(super) struct Alone {
    pub body: Option<usize>,
    /// The rounds it had.
    pub rounds: u32,
}

impl Alone {
    /// After a round of all the members along `direction`, `remaining` tolerances short of its end.
    pub fn after_all(
        &mut self,
        coupled: Option<&Coupled>,
        (direction, offsets): (&[DVec3], &[usize]),
        remaining: f64,
    ) {
        let Some(coupled) = coupled.filter(|_| remaining > THERE && self.rounds < ROUNDS) else {
            return;
        };
        let far = |m: usize| {
            let end = offsets.get(m + 1).copied().unwrap_or(direction.len());
            (direction[offsets[m]..end].iter()).fold(0.0_f64, |far, d| far.max(d.length()))
        };
        let far: Vec<f64> = (0..offsets.len()).map(far).collect();
        self.body = (0..far.len())
            .max_by(|a, b| far[*a].total_cmp(&far[*b]))
            .filter(|&m| coupled.contains(m))
            .filter(|&m| (0..far.len()).all(|k| k == m || far[k] < SHARE * far[m]));
    }

    /// Whether, after a round of it alone, it is near enough its place for the others to go on too.
    pub fn there(&mut self, remaining: f64) -> bool {
        self.rounds += 1;
        remaining < THERE || self.rounds >= ROUNDS
    }

    /// The direction of its own round, by its own `matrix`; false if that is not down.
    pub fn descend(
        members: &mut [Member<'_>],
        (m, matrix): (usize, Option<&Block>),
        (residual, offsets): (&[DVec3], &[usize]),
        direction: &mut [DVec3],
    ) -> bool {
        let own = offsets[m]..offsets[m] + 2;
        direction.fill(DVec3::ZERO);
        direction[own.clone()].copy_from_slice(&residual[own.clone()]);
        let (s, v) = &mut members[m];
        v.precondition(s, &mut direction[own], matrix);
        downhill(residual, direction) > 0.0
    }
}
