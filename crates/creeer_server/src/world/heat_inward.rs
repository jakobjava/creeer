//! Internal conduction live (G3.2 step 3, docs/adr/0065 step-1 deferral): the
//! friction work booked into a solid's surface shell (`friction_heat.rs`)
//! migrates inward after the pair that slid separates, and keeps migrating
//! while the solid rests far from any hot site - loose bodies outside hot
//! sites included - the trace the brief asks for. One cached [`Lump`] per
//! solid, rebuilt only when the solid's matter or its heat state moved
//! outside the lump (a friction booking, a cut, a sever): the lump is
//! stepped beside the tick and synced back, so the solid spec - and therefore
//! every save and replication - always carries the conducted state (never a
//! stale cache: load builds from the saved state).
//!
//! Conservative by construction: the lump carries only the shell/core
//! conduction link (zero conductance to the air, no surroundings), so no
//! joule leaves the solid here - the network ledger closes inside the step
//! and `sync_into` preserves enthalpy (law 3). No ambient sink exists on
//! this path; cooling to air is step 2+'s hearth work, not friction heat's.
//! Duplicate integration is avoided by skipping matter the live enclosures
//! already step (their fuel solids sync heat back at 1 Hz) and by stepping
//! each cached lump once per tick.
//!
//! While the sliding pair still touches, the dissipated work stays in the
//! surfaces where the contact put it (the pair's own hot-site work owns that
//! matter); inward migration starts once the pair separates - and a body
//! sliding against the ground, or resting loose outside any hot site, has no
//! solid partner to close the gate, so its inward migration runs live.
//!
//! The crate's island sleep would freeze a slowly equilibrating lump at
//! whatever gradient it last saw (nothing outside the lump ever changes to
//! wake it), so each stepped lump wakes its island first (`Lump::wake`):
//! the last joule keeps migrating however small its rate.

use super::*;
use creeer_net::entity::EntityId;
use creeer_sim::heat_state::{AmbientLink, Lump, SolidHeat};

/// Bitwise-equal temperatures: the conduction link's flow is k*A/L*(Ts-Tc),
/// exactly zero when they are (however hot the solid is).
fn same_k(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits()
}

/// One solid's cached lump and the state it was rebuilt from.
#[derive(Debug)]
struct Entry {
    revision: u32,
    material: String,
    synced: SolidHeat,
    lump: Lump,
}

/// The per-entity cache of conduction lumps and the sliding pairs that
/// booked heat into them. The lump cache is runtime only; the sliding-pair
/// gate's partners ride the save (`HTID`, additive under save 38) so a hot pair that
/// still touches after a load keeps its dissipated work in the surfaces
/// until the pair separates.
#[derive(Debug, Default)]
pub(crate) struct Inward {
    lumps: std::collections::BTreeMap<EntityId, Entry>,
    /// Solids that slid this tick (gate: heat stays in the surfaces while
    /// the contact that made it is active).
    slid: std::collections::BTreeSet<EntityId>,
    /// Solid partners a solid slid against since it last equilibrated.
    partners: std::collections::BTreeMap<EntityId, Vec<EntityId>>,
    /// Lump rebuilds made (a cache hit steps the cached lump instead; this
    /// counts rebuilds so a test can prove the hot path reuses, not churns).
    pub(crate) rebuilds: usize,
}

impl Inward {
    /// One tick begins: no solid slid yet.
    pub(crate) fn begin_tick(&mut self) {
        self.slid.clear();
    }

    /// `id` slid against `other` (a solid) this tick.
    pub(crate) fn record_pair(&mut self, id: EntityId, other: EntityId) {
        self.slid.insert(id);
        self.slid.insert(other);
        let entry = self.partners.entry(id).or_default();
        if !entry.contains(&other) {
            entry.push(other);
        }
        let entry = self.partners.entry(other).or_default();
        if !entry.contains(&id) {
            entry.push(id);
        }
    }

    /// `id` slid against matter that is not a solid partner this tick.
    pub(crate) fn record_slid(&mut self, id: EntityId) {
        self.slid.insert(id);
    }

    /// The gate's partners as save pairs (solid id, partner ids): every
    /// solid that slid against solids since it last equilibrated.
    pub(crate) fn partners_saved(&self) -> Vec<(u32, Vec<u32>)> {
        self.partners
            .iter()
            .map(|(id, vec)| (id.0, vec.iter().map(|p| p.0).collect()))
            .collect()
    }

    /// Restores the gate's partners after a load (the cache rebuilds from
    /// the saved heat state itself, never from this).
    pub(crate) fn restore_partners(&mut self, pairs: Vec<(u32, Vec<u32>)>) {
        self.partners = pairs
            .into_iter()
            .map(|(id, vec)| (EntityId(id), vec.into_iter().map(EntityId).collect()))
            .collect();
    }
}

impl ServerWorld {
    /// Steps every in-world solid's internal conduction by `dt` seconds.
    pub(crate) fn conduct_inward(&mut self, dt: f64) {
        let Some(densities) = self.items.densities.clone() else {
            return;
        };
        // Cache entries for solids gone from the world (severed matter
        // replaced, entities deleted) would leak; drop them up front.
        self.heat_live
            .inward
            .lumps
            .retain(|id, _| self.solids.bodies.contains_key(id));
        self.heat_live
            .inward
            .partners
            .retain(|id, _| self.solids.bodies.contains_key(id));
        // Equilibrated bit for bit first, before any lookup: the conduction
        // link's flow is k*A/L*(Ts-Tc), exactly zero when they are (however
        // hot the solid is), so these bodies cost the bitwise compare alone -
        // never the lump build, the touch scan or the step. A cold world of
        // resting solids pays one pass of compares and nothing else.
        let hot: Vec<EntityId> = self
            .solids
            .bodies
            .iter()
            .filter(|(_, s)| !same_k(s.heat.surface_k, s.heat.core_k))
            .map(|(id, _)| *id)
            .collect();
        // Equilibrated bodies that ever slid still drop their partner list
        // (the gate below reads it only for hot bodies, but the list must not
        // outlive the gradient it gates); only solids that slid are touched.
        let partner_ids: Vec<EntityId> = self.heat_live.inward.partners.keys().copied().collect();
        for id in partner_ids {
            let Some(s) = self.solids.bodies.get(&id) else {
                continue;
            };
            if !same_k(s.heat.surface_k, s.heat.core_k) {
                continue;
            }
            let root = self.solids.piece_pose.get(&id).map_or(id, |(r, _, _)| *r);
            if self.index(root).is_none() {
                continue;
            }
            if densities.material(&s.material).is_none() {
                continue;
            }
            if s.mass() <= 0.0 {
                continue;
            }
            self.heat_live.inward.partners.remove(&id);
        }
        if hot.is_empty() {
            return;
        }
        // Live enclosures step their own fuel lumps and sync heat back; matter
        // they actually sync is not ours to integrate twice
        // (`heat_live_enclosure.rs`). A fuel solid no enclosure syncs back
        // (a lone lump outside any pile, its registry empty or its centre
        // unmatched) is loose matter outside hot sites and keeps its inward
        // migration here.
        let synced: std::collections::BTreeSet<EntityId> =
            self.enclosure_synced_entities().into_iter().collect();
        // No ambient link exists on this lump, so gravity never enters a
        // link; the network still wants a value for natural convection that
        // this path never builds.
        let gravity = 0.0;
        for id in hot {
            if synced.contains(&id) {
                continue;
            }
            let Some(solid) = self.solids.bodies.get(&id) else {
                continue;
            };
            // Parked far away with its island: frozen with it, bit for bit
            // (ADR-0019); heat resumes when the island comes back.
            let root = self.solids.piece_pose.get(&id).map_or(id, |(r, _, _)| *r);
            if self.index(root).is_none() {
                continue;
            }
            let Some(material) = densities.material(&solid.material) else {
                continue;
            };
            if solid.mass() <= 0.0 {
                continue;
            }
            // The sliding pair's contact still holds the dissipated work in the
            // surfaces (`friction_heat.rs` booked it there); inward migration
            // starts once the pair separates. While any solid it slid against
            // still touches, the gate stays closed.
            if self.heat_live.inward.slid.contains(&id) {
                continue;
            }
            if let (Some(partners), Some(i)) = (
                self.heat_live.inward.partners.get(&id).cloned(),
                self.index(id),
            ) {
                let margin = self.heat_live.defaults.contact_margin_m;
                let touches: Vec<EntityId> = self
                    .world
                    .touching(i, margin)
                    .iter()
                    .filter_map(|t| t.other.map(|(b, _)| b))
                    .filter_map(|b| self.ids().get(b).copied())
                    .collect();
                if partners.iter().any(|p| touches.contains(p)) {
                    continue;
                }
            }
            let cache = &mut self.heat_live.inward.lumps;
            let hit = cache.get(&id).is_some_and(|e| {
                e.revision == solid.revision
                    && e.material == solid.material
                    && e.synced == solid.heat
            });
            let mut entry = if hit {
                cache.remove(&id).expect("checked")
            } else {
                self.heat_live.inward.rebuilds += 1;
                let lump = Lump::from_solid(
                    solid,
                    material,
                    creeer_sim::heat_state::AMBIENT_K,
                    creeer_sim::heat_state::AMBIENT_K,
                    super::AMBIENT_PA,
                    gravity,
                    AmbientLink::Conductance(0.0),
                );
                Entry {
                    revision: solid.revision,
                    material: solid.material.clone(),
                    synced: solid.heat,
                    lump,
                }
            };
            // A two-node lump already equilibrated bit for bit has nothing to
            // step (the conduction link's flow is k*A/L*(Ts-Tc), exactly zero
            // when they are); a one-node lump holds one temperature by
            // construction, so its node pair is trivially equal - but its
            // stored gradient still waits to be collapsed by the sync below,
            // so only the step is skipped, never the write-back.
            let equilibrated =
                entry.lump.two_node() && same_k(entry.lump.surface_k(), entry.lump.core_k());
            if !equilibrated {
                // Wake the island first: nothing outside the lump changes while the
                // solid rests far from any hot site, so the crate's sleep would
                // freeze the last joule's migration at whatever gradient it last
                // saw (measured: a 0.2 K gradient frozen for thousands of ticks).
                entry.lump.wake();
                entry.lump.conduction_step(dt);
            }
            let Some(solid) = self.solids.bodies.get_mut(&id) else {
                cache.insert(id, entry);
                continue;
            };
            entry.lump.sync_into(solid);
            entry.synced = solid.heat;
            cache.insert(id, entry);
        }
    }
}

#[cfg(test)]
#[path = "heat_inward_tests.rs"]
mod heat_inward_tests;

#[cfg(test)]
#[path = "heat_inward_tests2.rs"]
mod heat_inward_tests2;
