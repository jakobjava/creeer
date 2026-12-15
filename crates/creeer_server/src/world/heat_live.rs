//! Live heat hooks (G3.2 live-hook task, research 6.2/5.5): the
//! nozzle flow a chamber books is routed into the hot site its
//! nozzle physically joins. Hand assemblies book through the hands
//! path (`world/chamber.rs`); shaft chambers book per tick through
//! `ChamberFlow` records (`mech_world`, step 6) — both accumulate
//! moles here between the site's 10 Hz steps and replace the site's
//! stated airflow for exactly those steps (m3/s at ambient
//! conditions, the quantity `HotSite::step` consumes). The persisted
//! airflow stays the unjoined default: routing derives each step
//! and restores the default after (save HOTS round-trips the
//! default, never a routed value). Unjoined nozzle flow vents to
//! ambient (booked, never routed). One chamber reaches at most one
//! site per step (the first joined entry in discovery order).
//!
//! Join rule (stated in ADR-0065 live-hook addendum): the nozzle
//! piece body touches the site's bed bulk body — centre distance
//! within the sum of bounding radii plus the resting-contact band
//! (`heat_live_form::bodies_touch`, the enclosure registry's contact
//! form). Proximity alone is not a join; a joined nozzle in mid-air
//! routes nothing. Ambient conversion: moles at 101325 Pa /
//! 293.15 K (the world's stated air, `hot_site_build`), the same
//! constants the step-8 scene converts with.

use super::hot_site_parked::PARKED_DT_S;
use super::*;
use creeer_net::entity::EntityId;
use creeer_sim::enclosure::EnclosureRegistry;
use creeer_sim::mech_world::ChamberFlow;
use std::collections::BTreeMap;

/// Ambient air (K): the thermal reference every hearth states.
pub(super) const AMBIENT_K: f64 = 293.15;
/// Ambient pressure (Pa).
pub(super) const AMBIENT_PA: f64 = 101_325.0;
/// Resting-contact band (m) for touch rules: the hot-site seat
/// rule's stated measurement tolerance (`hot_site_seat.rs`).
pub(super) const CONTACT_BAND_M: f64 = 0.03;

/// Live-hook derived state: shaft routing pending moles/bindings,
/// cumulative routed/vented books, and the live enclosure registry
/// with its matter-change key (see `heat_live_enclosure.rs`).
/// Runtime only — formation and routing re-derive from matter each
/// tick/load; nothing here persists (save 36 stands).
#[derive(Debug, Default)]
pub(super) struct HeatLive {
    /// Shaft-chamber nozzle moles booked since the last hot step.
    pub(super) shaft_pending_mol: BTreeMap<u32, f64>,
    /// Shaft assembly id -> nozzle piece entity (bound when the
    /// assembly is mounted; see `bind_shaft_nozzle`).
    pub(super) shaft_nozzle: BTreeMap<u32, EntityId>,
    /// Cumulative shaft nozzle moles routed into sites (mol).
    pub(super) shaft_routed_mol: f64,
    /// Cumulative shaft nozzle moles vented unjoined (mol).
    pub(super) shaft_vented_mol: f64,
    /// The live enclosure registry (rebuilt from matter on change).
    pub(super) enclosures: EnclosureRegistry,
    /// Matter-change key of the last enclosure rebuild (entity,
    /// revision, quantised centre, kind flag 0=fuel 1=cover).
    pub(super) enclosure_key: Vec<(EntityId, u32, i64, i64, i64, u8)>,
    /// Fuel entity -> centre at rebuild (heat sync-back matching).
    pub(super) enclosure_centres: BTreeMap<EntityId, creeer_math::glam::DVec3>,
    /// Parked-style credit (s) toward the next 1 s enclosure step.
    pub(super) enclosure_credit_s: f64,
}

impl ServerWorld {
    /// Whether `id` is matter a formed chamber assembly stands on
    /// (its nozzle or bag piece): formed chamber matter stays a
    /// body while formed (the hot-site matter precedent in
    /// `lay_resting`).
    pub(super) fn chamber_matter(&self, id: EntityId) -> bool {
        self.chambers.iter().any(|a| {
            a.formed
                && (a.nozzle == Some(id)
                    || a.bag == Some(id)
                    || a.load == Some(id)
                    || a.flap == Some(id))
        })
    }

    /// Reservoir transfer + weight step (after `chambers_after`):
    /// each linked pump's booked nozzle delta transfers into its
    /// reservoir chamber's mole book, then every reservoir stage
    /// steps the force-balance law under its board+load weight
    /// bias (the step-6 series composition, hand-driven pump).
    /// Reservoir boards' poses are not air-driven in v1 (the
    /// chamber state is abstract, as in step 6's rig; ADR limit).
    pub(super) fn chambers_reservoir_after(&mut self) {
        let mut transfers: Vec<(EntityId, f64)> = Vec::new();
        for slot in 0..self.chambers.len() {
            let Some(target) = self.chambers[slot].transfer_target else {
                continue;
            };
            let out = self.chambers[slot].chamber.nozzle_out_mol;
            let delta = out - self.chambers[slot].last_tick_out_mol;
            self.chambers[slot].last_tick_out_mol = out;
            if delta < 0.0 && self.chambers[slot].flap.is_some() {
                // Flap sealed: the backflow the pump booked against
                // reservoir pressure never happened (it draws through
                // the pump inlet instead) — take those moles back
                // out of the pump book so the ledgers stay honest.
                self.chambers[slot].chamber.book_transfer_mol(delta);
            } else {
                transfers.push((target, delta));
            }
        }
        for (target, mol) in transfers {
            if let Some(r) = self.chambers.iter_mut().find(|a| a.free_board == target) {
                r.chamber.book_transfer_mol(mol);
            }
        }
        let reservoirs: Vec<EntityId> = self
            .chambers
            .iter()
            .filter_map(|a| a.transfer_target)
            .collect();
        for free in reservoirs {
            let Some(slot) = self.chambers.iter().position(|a| a.free_board == free) else {
                continue;
            };
            let bias = self.assembly_bias(&self.chambers[slot])
                - self.chambers[slot].load_mass_kg * 9.806_65 * 0.5;
            let (drive, amb) = (
                self.chambers[slot].chamber.drive_m(),
                self.chambers[slot].ambient_pressure_pa,
            );
            self.chambers[slot].chamber.step(
                DT,
                &creeer_sim::chamber::ChamberDrive {
                    target_drive_m: drive,
                    target_velocity_m_s: 0.0,
                    grip_stiffness_n_per_m: 0.0,
                    grip_damping_n_s_per_m: 0.0,
                    grip_force_cap_n: 1e30,
                    bias_n: bias,
                    downstream_gauge_pa: 0.0,
                    ambient_pressure_pa: amb,
                },
            );
        }
    }

    /// Binds a shaft chamber assembly's nozzle piece (the join the
    /// routing reads next to the hand path's formed assemblies).
    /// Shaft *formation* from crank matter is deferred (ADR
    /// live-hook addendum): assemblies mount through
    /// `MechWorld::mount_shaft_chamber` as today, and the mounter
    /// states which piece is its nozzle — the flow itself is never
    /// stated, it is booked by the chamber law per tick.
    #[allow(dead_code)] // shaft-showcase/test callers; no production mounter yet
    pub(super) fn bind_shaft_nozzle(&mut self, assembly: u32, nozzle: EntityId) {
        self.heat_live.shaft_nozzle.insert(assembly, nozzle);
    }

    /// Consumes one mech tick's chamber records (called in
    /// `mech_before` right after the mech step): per assembly the
    /// reservoir stage's nozzle book when a reservoir record is
    /// present (the pump stage fed the reservoir, not the site),
    /// else the pump stage's. Moles accumulate pending the next
    /// hot step's routing.
    pub(super) fn consume_chamber_flows(&mut self, flows: &[ChamberFlow]) {
        let mut chosen: BTreeMap<u32, f64> = BTreeMap::new();
        for f in flows {
            if f.reservoir {
                chosen.insert(f.assembly, f.nozzle_mol);
            } else {
                chosen.entry(f.assembly).or_insert(f.nozzle_mol);
            }
        }
        for (asm, mol) in chosen {
            *self.heat_live.shaft_pending_mol.entry(asm).or_default() += mol;
        }
    }

    /// The first hot-site entry whose bed the nozzle piece touches
    /// (the join rule in the module docs), if any.
    fn joined_entry(&self, nozzle: EntityId) -> Option<usize> {
        self.hot
            .entries
            .iter()
            .position(|e| self.bodies_touch(nozzle, e.bed))
    }

    /// The step this entry will take in this hot call (mirrors
    /// `Entry::step_site`'s parked partition): its total stepped
    /// duration, or `None` when a parked entry banks the call.
    fn entry_step_plan(&self, idx: usize, dt: f64) -> Option<f64> {
        let e = &self.hot.entries[idx];
        if self.site_parked(e.solid) {
            let total = e.parked_credit_s + dt;
            (total >= PARKED_DT_S - 1e-9).then_some(total)
        } else {
            Some(dt + e.parked_credit_s)
        }
    }

    /// Computes this hot call's routed airflow per entry (`Some(q)`
    /// m3/s at ambient only for entries a joined chamber feeds this
    /// step — including q = 0 while joined but unpumped), consuming
    /// the moles those entries step. Unjoined flow vents (booked);
    /// flow for entries that bank this call stays booked in the
    /// chambers/pending until their stepping call.
    pub(super) fn routed_airflows(&mut self, dt: f64) -> Vec<Option<f64>> {
        let n = self.hot.entries.len();
        let plans: Vec<Option<f64>> = (0..n).map(|i| self.entry_step_plan(i, dt)).collect();
        let mut acc: BTreeMap<usize, f64> = BTreeMap::new();
        let mut joined = vec![false; n];
        // Hand assemblies: delta of the cumulative nozzle book.
        for slot in 0..self.chambers.len() {
            let Some(nozzle) = self.chambers[slot].nozzle else {
                continue;
            };
            let out_mol = self.chambers[slot].chamber.nozzle_out_mol;
            if self.chambers[slot].transfer_target.is_some() {
                // Linked pump: its moles went to the reservoir
                // (booked there); advance the consumption book only.
                self.chambers[slot].last_routed_out_mol = out_mol;
                continue;
            }
            let delta = out_mol - self.chambers[slot].last_routed_out_mol;
            match self.joined_entry(nozzle) {
                Some(ei) if plans[ei].is_some() => {
                    self.chambers[slot].last_routed_out_mol = out_mol;
                    self.chambers[slot].routed_mol += delta;
                    *acc.entry(ei).or_default() += delta;
                    joined[ei] = true;
                }
                Some(_) => {}
                None => {
                    self.chambers[slot].last_routed_out_mol = out_mol;
                    self.chambers[slot].vented_mol += delta;
                }
            }
        }
        // Shaft assemblies: pending moles consumed per joined entry.
        let pending: Vec<(u32, f64)> = self
            .heat_live
            .shaft_pending_mol
            .iter()
            .map(|(k, v)| (*k, *v))
            .collect();
        for (asm, mol) in pending {
            let hit = self
                .heat_live
                .shaft_nozzle
                .get(&asm)
                .and_then(|nz| self.joined_entry(*nz));
            match hit {
                Some(ei) if plans[ei].is_some() => {
                    self.heat_live.shaft_pending_mol.remove(&asm);
                    self.heat_live.shaft_routed_mol += mol;
                    *acc.entry(ei).or_default() += mol;
                    joined[ei] = true;
                }
                Some(_) => {}
                None => {
                    self.heat_live.shaft_pending_mol.remove(&asm);
                    self.heat_live.shaft_vented_mol += mol;
                }
            }
        }
        let m3_per_mol = creeer_materials::species::R * AMBIENT_K / AMBIENT_PA;
        (0..n)
            .map(|i| {
                if joined[i] {
                    let mol = acc.get(&i).copied().unwrap_or(0.0);
                    let step_dt = plans[i].expect("joined entries step");
                    Some((mol * m3_per_mol / step_dt).max(0.0))
                } else {
                    None
                }
            })
            .collect()
    }
}
