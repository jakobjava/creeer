//! Parked hot sites and saved-hearth restore (fire step 9, research
//! section 5.6, LAWS 4): a live site no player is within the LOD
//! radius ([`creeer_sim::lod::ACTIVE`]) of steps at 1 Hz — the same
//! [`HotSite::step`](super::hot_site::HotSite::step) at dt = 1 s —
//! while an observed site steps at 10 Hz. The parked second is
//! accumulated from the 10 Hz calls' own dt and stepped when it
//! completes: real time at coarser resolution, never a catch-up of
//! unstepped wall-clock (the player's time-skip is sleep, hosted
//! elsewhere). Cold sites keep sleeping inside the step as before.
//! Discovery and write-back cadence are unchanged (the matter is
//! the truth; a stale site rebuilds from it at the next call).
//!
//! Restore: a loaded world holds [`SavedHearth`](creeer_sim::save::SavedHearth)s
//! pending by bed entity — populated at load and whenever discovery
//! drops a live entry (the site parked away with its island): the
//! dropped parcel is stashed, and persists through saves, until the
//! site wakes. When discovery builds (or rebuilds) that
//! bed's site, the saved parcel replaces the fresh one — only if
//! the persisted bed bulk still matches the snapshot's lump mass
//! and mean temperature bit for bit (matter moved since the save
//! means the snapshot is stale and rebuild-from-matter stands).

use super::ServerWorld;
use super::hot_site::SiteOutput;
use super::hot_site_registry::Entry;
use creeer_materials::MaterialTable;
use creeer_net::entity::EntityId;
use creeer_sim::hearth::Hearth;
use creeer_sim::lod;
use creeer_sim::save::SavedHearth;

/// The parked step (s): one coarse step per second beside the tick,
/// the same law at dt = 1 s (ADR-0020's measured-rate pattern —
/// the rate is probed from the full step, never a timer script).
pub(super) const PARKED_DT_S: f64 = 1.0;

impl Entry {
    /// Steps this site `dt` seconds (the 10 Hz island call): at
    /// 10 Hz when observed, or — parked — once the accumulated
    /// credit completes a parked second, stepped at the credit
    /// (1 s by construction of the calls). A parked call inside
    /// the second steps nothing and reports asleep (no write-back).
    pub(super) fn step_site(&mut self, dt: f64, table: &MaterialTable, parked: bool) -> SiteOutput {
        if !parked {
            // Step the banked parked remainder first (fix round 1,
            // minor 5): discarding it would lag every ACTIVE-boundary
            // crossing by up to a second of burn. The caller writes
            // back from the site state after both steps.
            let credit = self.parked_credit_s;
            self.parked_credit_s = 0.0;
            if credit > 0.0 {
                let _ = self.site.step(credit, table);
            }
            return self.site.step(dt, table);
        }
        self.parked_credit_s += dt;
        // The 1e-9 s guard only absorbs f64 accumulation of the
        // 0.1 s calls (ten of them sum a hair under 1); it is not
        // a physics constant.
        if self.parked_credit_s >= PARKED_DT_S - 1e-9 {
            let step_dt = self.parked_credit_s;
            self.parked_credit_s = 0.0;
            self.site.step(step_dt, table)
        } else {
            SiteOutput::asleep(
                self.site.bed_temperature_k(),
                self.site.hearth_gas_temperature_k(),
                self.site.charge_temperature_k(),
                self.site.gas_co_fraction(),
            )
        }
    }
}

impl ServerWorld {
    /// Whether site matter at `solid` is unobserved: no live avatar
    /// within [`lod::ACTIVE`] of its pose (the simulation-LOD
    /// radius the parked-island pass uses). No avatar at all is
    /// unobserved by the same rule.
    pub(super) fn site_parked(&self, solid: EntityId) -> bool {
        let Some((centre, _)) = self.pose(solid) else {
            return true;
        };
        for (id, player) in self.ids.iter().zip(&self.players) {
            if player.is_none() {
                continue;
            }
            let Some(i) = self.index(*id) else {
                continue;
            };
            let at = self.world.bodies[i].structure.position[0];
            if (at - centre).length() <= lod::ACTIVE {
                return false;
            }
        }
        true
    }
}

/// Applies a pending saved hearth to a freshly built site at `bed`
/// when the persisted bed bulk still matches it exactly (see the
/// module docs). Consumes the pending entry either way once the
/// bed matches; a row-less bed keeps its pending entry.
pub(super) fn apply_pending(
    pending: &mut Vec<SavedHearth>,
    bed: EntityId,
    site: &mut super::hot_site::HotSite,
    bed_mass: f64,
    bed_temp: f64,
    material: Option<&creeer_materials::Material>,
) {
    let Some(pos) = pending.iter().position(|h| h.bed == bed.0) else {
        return;
    };
    let Some(row) = material else { return };
    let saved = pending.remove(pos);
    let lump_mass: f64 = saved
        .state
        .lumps
        .iter()
        .map(|l| l.lump.virgin_kg + l.lump.water_kg + l.lump.char_kg + l.lump.ash_kg)
        .sum();
    #[allow(clippy::cast_precision_loss)] // lump count
    let mean_temp = if saved.state.lumps.is_empty() {
        f64::NAN
    } else {
        saved.state.lumps.iter().map(|l| l.lump.temp_k).sum::<f64>()
            / saved.state.lumps.len() as f64
    };
    #[allow(clippy::float_cmp)] // the stale guard is bit-exact by design
    let matches = lump_mass == bed_mass && mean_temp == bed_temp;
    if matches {
        let hearth = Hearth::from_snapshot(saved.state.clone(), row);
        site.restore_hearth(
            hearth,
            saved.airflow_m3_s,
            saved.exchange_area_m2,
            saved.crucible_emissivity,
        );
    }
}
