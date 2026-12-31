//! What a blade at work is heard as (ADR-0037): the strokes told the server say when it is in the
//! wood and how far it went, so they are what sounds, and nothing does between them.

use super::*;
use creeer_net::entity::EntityId;
use creeer_net::message::Stroke;
use creeer_sim::carry;

/// With none told for so long (server's ticks: 0.13 s) the blade is still. (Drawn slowly, a hand
/// takes that long over the least that is told.)
const STILL_AFTER: f64 = 8.0;

/// A blade going through something: what of it is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Working {
    pub body: EntityId,
    /// Where it cuts, and the way it goes there (the world).
    pub at: DVec3,
    pub along: DVec3,
    /// How fast (m/s), and the force the hand spends on it (N).
    pub speed: f64,
    pub force: f64,
    /// How far apart its teeth are (0: a smooth edge) and how wide it cuts (m).
    pub pitch: f64,
    pub width: f64,
}

/// The last stroke told, and when (the server's tick), and how far it had gone in all.
#[derive(Clone, Copy, Debug)]
pub(super) struct Told {
    working: Working,
    when: f64,
    gone: f64,
}

/// How far a stroke went on from `before`, which had gone so far of the same one (m), and how far
/// it has gone in all.
fn went(blade: &Blade, stroke: &Stroke, before: f64) -> (f64, f64) {
    if blade.edge.pushed && stroke.narrow {
        // (One shaving: all of its way is told each time.)
        let gone = stroke.swept.length();
        return (if gone > before { gone - before } else { gone }, gone);
    }
    if let Some(bit) = blade.edge.bit {
        // (Its rim cuts, the hand goes round farther out.)
        return (stroke.travel * bit.radius / bit.throw.max(1e-6), 0.0);
    }
    (stroke.travel.max(stroke.swept.length()), 0.0)
}

impl At {
    /// What `stroke`, told `now`, is heard as, `last` having been told before it.
    pub(super) fn heard(&self, stroke: &Stroke, now: f64, last: Option<&Told>) -> Option<Told> {
        let blade = &self.blade;
        let edge = &blade.edge;
        // (A point only scratches, a palm rubs: no sound of those yet.)
        if blade.palm || self.point.is_some() {
            return None;
        }
        let last = last.filter(|l| now < l.when + STILL_AFTER);
        let (far, gone) = went(blade, stroke, last.map_or(0.0, |l| l.gone));
        let ticks = last.map_or(EVERY, |l| (now - l.when).max(1.0));
        let (pitch, kerf) = edge.teeth;
        let (force, width) = match edge.bit {
            Some(bit) => (carry::CRANKED_FORCE, bit.radius),
            None if edge.pushed => (carry::PUSHED_FORCE, edge.length),
            None if edge.wide > 0.0 && stroke.narrow => (carry::DRAWN_FORCE, edge.thick),
            None => (carry::DRAWN_FORCE, kerf),
        };
        Some(Told {
            working: Working {
                body: stroke.target.body?,
                at: stroke.target.at,
                along: stroke.swept.normalize_or(stroke.along),
                speed: far * f64::from(crate::TICK_RATE_HZ) / ticks,
                force,
                pitch,
                width,
            },
            when: now,
            gone,
        })
    }
}

impl WorkView {
    /// The blade at work now, to be heard.
    pub fn working(&self, now: f64) -> Option<Working> {
        let told = self.told.as_ref()?;
        (now < told.when + STILL_AFTER).then_some(told.working)
    }
}
