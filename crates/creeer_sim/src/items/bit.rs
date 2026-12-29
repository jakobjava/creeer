//! What a crank turns (ADR-0157): a bit, and where the hands have it.

use super::{Assembly, Form, WorkingEnd};
use creeer_math::glam::DVec3;

/// How far off a bit's axis a grip is a crank's at the least (m), and what is on that axis.
const CRANKED: f64 = 0.03;
const ON: f64 = 1.0e-3;

/// A bit on a crank, in its assembly's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bit {
    /// Its foremost point, and the way it goes in (unit).
    pub tip: DVec3,
    pub way: DVec3,
    /// How far out it cuts, and how far a turn takes it in (m).
    pub radius: f64,
    pub pitch: f64,
    /// How far its screw goes before what cuts; and how far behind its tip what it is leant on is (m).
    pub lead: f64,
    pub back: f64,
    /// How far from its axis the hand goes round (m).
    pub throw: f64,
}

impl Assembly {
    /// Its bit, if it has one that its grip goes round.
    pub fn bit(&self) -> Option<Bit> {
        let (head, radius, pitch) = self.parts.iter().find_map(|p| match p.piece.working {
            Some(WorkingEnd::Auger { radius, pitch }) => Some((p, radius, pitch)),
            _ => None,
        })?;
        let way = head.turn * DVec3::X;
        let half = |p: &super::Part| p.half().dot(way.abs());
        let throw = (self.grip_offset() - head.at).reject_from(way).length();
        if throw < CRANKED || matches!(head.piece.form, Form::Ball { .. }) {
            return None;
        }
        let ends = (self.parts.iter())
            .map(|p| (p.at - head.at, half(p)))
            .filter(|(off, _)| off.reject_from(way).length() < ON)
            .map(|(off, half)| (off.dot(way) - half, off.dot(way) + half));
        let (back, tip) = ends.fold((0.0_f64, 0.0_f64), |(lo, hi), (a, b)| {
            (lo.min(a), hi.max(b))
        });
        Some(Bit {
            tip: head.at + way * tip,
            way,
            radius,
            pitch,
            lead: tip - half(head),
            back: tip - back,
            throw,
        })
    }
}

/// A bit's flat bar is twisted once around in so many times its width.
const TWISTED: f64 = 2.2;

impl super::Piece {
    /// How often it is twisted over its length (turns): a bar that bores, else not.
    pub fn twist(&self) -> f64 {
        match (self.form, self.working) {
            (Form::Block { size }, Some(WorkingEnd::Auger { radius, .. }))
                if size.x > 2.0 * size.y =>
            {
                size.x / (TWISTED * 2.0 * radius)
            }
            _ => 0.0,
        }
    }
}
