//! How carved pieces glow, told to whoever sees them as it changes (ADR-0169): their heat rides
//! with their shape, which is only told anew when they are cut, so a cloth that burned from end to
//! end was black on the screen.

use super::ServerWorld;
use super::laid::shown;
use creeer_net::entity::{EntityId, Glow};
use creeer_net::message::{Heat, Hollow};
use creeer_sim::hearth::Heap;
use creeer_sim::heat_state::AMBIENT_K;
use creeer_sim::items::Bulk;
use std::collections::BTreeMap;

/// How the vessels and the glowing heaps were last told to look.
pub(super) type Vessels = BTreeMap<EntityId, (Hollow, Heat)>;

/// How each piece that glows was last told to, and which side each heap was lit from (a unit
/// vector in its own x and z). (Not saved: a heap loaded alight burns on from its own x.)
#[derive(Debug, Default)]
pub(super) struct Glows {
    told: BTreeMap<EntityId, Glow>,
    lit: BTreeMap<EntityId, [f64; 2]>,
}

/// How hot the glowing front of an ember is (K: `ignition_ember.rs` burns it at that).
pub(super) const FRONT_K: f64 = 1050.0;
/// The steps the share of it that glows is told in (%).
const STEP: f64 = 2.0;

impl ServerWorld {
    /// How the solid `id` glows, if it does. An ember not yet hot all through has the heat it holds
    /// in as much of it as that heats to the front's temperature: a spot, and more of it with time.
    pub(super) fn glow(&self, id: EntityId) -> Option<Glow> {
        let surface = self.solids.bodies.get(&id)?.heat.surface_k;
        let (kelvin, share) = if self.embers.get(&id).is_some_and(|e| e.caught) && surface < FRONT_K
        {
            let held = (surface - AMBIENT_K) / (FRONT_K - AMBIENT_K);
            let share = (held * 100.0 / STEP).round() * STEP;
            (FRONT_K, share.clamp(STEP, 100.0))
        } else {
            (shown(surface), 100.0)
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // both in range
        (kelvin > 0.0).then(|| Glow {
            kelvin: kelvin.min(6000.0) as u16,
            share: share as u8,
        })
    }

    /// Has every piece told again that glows otherwise than last told.
    pub(crate) fn tell_glows(&mut self) {
        let now: BTreeMap<EntityId, Glow> = (self.solids.bodies.keys())
            .filter_map(|id| Some((*id, self.glow(*id)?)))
            .collect();
        let gone = self.glows.told.keys().filter(|id| !now.contains_key(id));
        let new = now
            .iter()
            .filter(|(id, g)| self.glows.told.get(id) != Some(g));
        let told: Vec<EntityId> = gone.chain(new.map(|(id, _)| id)).copied().collect();
        self.in_other_hands.extend(told);
        self.glows.told = now;
        let heaps = &self.items.bodies;
        self.glows.lit.retain(|id, _| heaps.contains_key(id));
    }

    /// The heap `bed` is being lit by `ember`: until it glows, its fire starts at that side.
    pub(super) fn lit_by(&mut self, bed: EntityId, ember: EntityId) {
        let (Some((p, q)), Some((at, _))) = (self.pose(bed), self.pose(ember)) else {
            return;
        };
        let to = q.inverse() * (at - p);
        let off = creeer_math::det::hypot(to.x, to.z);
        if off > 1e-6 {
            self.glows.lit.insert(bed, [to.x / off, to.z / off]);
        }
    }

    /// How the heap `id` of `bulk` glows: as its fire stands in it, slab by slab from the side it
    /// was lit at, or all alike if it is not one that burns.
    pub(super) fn heat_look(&self, id: EntityId, bulk: &Bulk) -> Heat {
        let burning = (self.hot.entries.iter()).find(|e| e.bed == id && e.site.heap.is_some());
        let across = burning.map_or_else(
            || vec![bulk.temperature],
            |e| Heap::across_k(&e.site.hearth),
        );
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped
        let slabs: Vec<u16> = (across.iter())
            .map(|k| shown((k / 20.0).round() * 20.0).min(6000.0) as u16)
            .collect();
        if slabs.iter().all(|k| *k == 0) {
            return Heat::default();
        }
        let from = self.glows.lit.get(&id).copied().unwrap_or([1.0, 0.0]);
        Heat { slabs, from }
    }
}

#[cfg(test)]
mod tests {
    use super::super::ServerWorld;
    use creeer_net::entity::Glow;

    /// A piece is told as it comes to glow and as it is cold again, and not between: its shape,
    /// told with the heat it had, stays as it is.
    #[test]
    fn a_piece_is_told_as_it_glows_and_as_it_is_cold_again() {
        let mut w: ServerWorld = super::super::tests::world();
        let steel = w.prepare_forge_preview().striker;
        let at = |w: &mut ServerWorld, kelvin: f64| {
            w.solids
                .bodies
                .get_mut(&steel)
                .expect("the steel")
                .heat
                .surface_k = kelvin;
            w.tell_glows();
            w.take_in_other_hands()
                .contains(&steel)
                .then(|| w.glow(steel))
        };
        assert_eq!(at(&mut w, 400.0), None, "nothing is seen of 400 K");
        let red = Glow {
            kelvin: 900,
            share: 100,
        };
        assert_eq!(at(&mut w, 900.0), Some(Some(red)));
        assert_eq!(at(&mut w, 902.0), None, "no other colour");
        assert_eq!(at(&mut w, 500.0), Some(None), "it glows no more");
    }
}
