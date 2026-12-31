//! Keeps the site registry to the matter found (split from
//! `hot_site_discover.rs`): an unchanged site is kept; one whose vessel was
//! filled, set in or lifted out is rebuilt around the same burning hearth
//! (ADR-0127); one whose bed was changed starts from the bed as it is. And
//! writes a stepped site back into its matter.

use super::hot_site_data::ReductionTable;
use super::hot_site_discover::{Discovered, charge_bulk_mut};
use super::hot_site_registry::Entry;
use super::*;
use creeer_sim::hearth::Hearth;
use creeer_sim::items::kit::Densities;
use creeer_sim::items::{Bulk, Item};
use creeer_sim::save::SavedHearth;

pub(super) fn sync(
    entries: &mut Vec<Entry>,
    pending: &mut Vec<SavedHearth>,
    discs: &[Discovered],
    densities: &Densities,
    reduction: Option<&ReductionTable>,
) {
    let mut old = std::mem::take(entries);
    for d in discs {
        // What the vessel holds may have no curve to melt or reduce by
        // (sand, wood): the bed burns on without it.
        let alone = d.vessel.as_ref().map(|_| Discovered {
            vessel: None,
            ..d.clone()
        });
        let kept = std::iter::once(d)
            .chain(alone.as_ref())
            .find_map(|d| keep_or_build(&mut old, pending, d, densities, reduction));
        entries.extend(kept);
    }
    // A site not found this pass leaves its hearth stashed: waking restores
    // it exactly if the bed still matches (`hot_site_parked.rs`).
    for e in old {
        let found = discs.iter().any(|d| d.bed == e.bed);
        if !found && !pending.iter().any(|h| h.bed == e.bed.0) {
            let (airflow, exchange, emissivity) = e.site.site_fields();
            pending.push(SavedHearth {
                bed: e.bed.0,
                airflow_m3_s: airflow,
                exchange_area_m2: exchange,
                crucible_emissivity: emissivity,
                state: e.site.hearth_snapshot(),
            });
        }
    }
}

fn keep_or_build(
    old: &mut Vec<Entry>,
    pending: &mut Vec<SavedHearth>,
    d: &Discovered,
    densities: &Densities,
    reduction: Option<&ReductionTable>,
) -> Option<Entry> {
    if let Some(i) = old.iter().position(|e| e.key() == d.key() && !e.stale(d)) {
        let mut kept = old.remove(i);
        // (Set down from the heap among the coals, or the other way.)
        if let Some(m2) = (d.vessel.as_ref()).and_then(super::hot_site_build::exchange_m2) {
            kept.site.exchange_area_m2 = m2;
        }
        return Some(kept);
    }
    let table = densities.materials();
    let mut site = super::hot_site_build::build_hot_site(d, densities, table, reduction)?;
    let row = densities.material(&d.bed_row)?;
    let (mass, temperature) = (d.bed_bulk.mass, d.bed_bulk.temperature);
    // Parked credit is the entry's clock, not site state: rebuilds keep it.
    let mut parked_credit_s = 0.0;
    if let Some(i) = old.iter().position(|e| e.bed == d.bed) {
        let was = old.remove(i);
        parked_credit_s = was.parked_credit_s;
        if !was.bed_moved(d) {
            let hearth = Hearth::from_snapshot(was.site.hearth_snapshot(), row);
            site.restore_hearth(hearth, was.site.airflow_m3_s());
        }
    }
    super::hot_site_parked::apply_pending(pending, d.bed, &mut site, mass, temperature, Some(row));
    Some(Entry {
        crucible: d.vessel.as_ref().map(|v| v.crucible),
        solid: d.solid,
        bed: d.bed,
        bed_row: d.bed_row.clone(),
        site,
        built_from: (mass, temperature),
        parked_credit_s,
    })
}

/// What one stepped site writes into its matter.
pub(super) struct Written {
    /// The vessel and its whole charge (reactions change its mass and
    /// composition too).
    vessel: Option<(EntityId, Bulk)>,
    bed: EntityId,
    bed_mass: f64,
    bed_temp: f64,
    bed_row: String,
}

impl Entry {
    /// The site's state as its matter should hold it, from now on the only
    /// bulk it answers to.
    pub(super) fn written(&mut self) -> Written {
        self.built_from = (f64::NAN, f64::NAN);
        Written {
            vessel: self.crucible.map(|c| (c, self.site.charge_bulk().clone())),
            bed: self.bed,
            bed_mass: self.site.bed_mass_kg(),
            bed_temp: self.site.bed_temperature_k(),
            bed_row: self.bed_row.clone(),
        }
    }
}

impl ServerWorld {
    pub(super) fn write_site_back(&mut self, w: Written, densities: &Densities) {
        if let Some((id, charge)) = w.vessel {
            if let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(&id)
                && let Some(b) = charge_bulk_mut(inside)
            {
                *b = charge;
            }
            self.weigh_again(id);
        }
        if let Some(Item::Bulk(b)) = self.items.bodies.get_mut(&w.bed)
            && let Some(row) = densities.material(&w.bed_row)
        {
            b.mass = w.bed_mass;
            b.temperature = w.bed_temp;
            b.specific_heat = row.specific_heat.at(w.bed_temp);
        }
        self.weigh_again(w.bed);
    }

    /// The body's solver mass follows its item's (the `change_container`
    /// invariant, items.rs).
    fn weigh_again(&mut self, id: EntityId) {
        if let Some(i) = self.index(id)
            && let Some(item) = self.items.bodies.get(&id)
        {
            let mass = item.mass();
            let body = &mut self.world.bodies[i];
            body.solver.set_mass(&mut body.structure, 0, mass);
        }
    }

    /// The bed `bid` where heat from outside reaches it: temperature (K) and
    /// heat capacity (J/K). A loose heap takes it at the side it is lit from
    /// (ADR-0127), any other bulk as a whole.
    pub(super) fn lit_face(&self, bid: EntityId, densities: &Densities) -> Option<(f64, f64)> {
        let Item::Bulk(bulk) = self.items.bodies.get(&bid)? else {
            return None;
        };
        if let Some(e) = self.hot.entries.iter().find(|e| e.bed == bid)
            && let Some(heap) = e.site.heap
        {
            return heap.lit_side_heat(&e.site.hearth);
        }
        let row = densities.material(super::hot_site_seat::dominant(bulk)?)?;
        let heat = bulk.mass * row.specific_heat.at(bulk.temperature);
        (heat.is_finite() && heat > 0.0).then_some((bulk.temperature, heat))
    }

    /// Books `q` J into bed `bid` at its [`Self::lit_face`], exactly once: a
    /// live site's lumps own the bulk's temperature, so they take it. `false`
    /// if nothing there could hold it.
    pub(super) fn heat_bed(&mut self, bid: EntityId, q: f64, densities: &Densities) -> bool {
        let Some((face_k, heat)) = self.lit_face(bid, densities) else {
            return false;
        };
        if let Some(e) = self.hot.entries.iter_mut().find(|e| e.bed == bid) {
            if let Some(heap) = e.site.heap {
                heap.light(&mut e.site.hearth, q);
                let w = e.written();
                self.write_site_back(w, densities);
                return true;
            }
            if !e.site.sleeping() {
                return e.site.warm_bed(q);
            }
        }
        if let Some(Item::Bulk(b)) = self.items.bodies.get_mut(&bid) {
            b.temperature = face_k + q / heat;
            if let Some(row) =
                super::hot_site_seat::dominant(b).and_then(|name| densities.material(name))
            {
                b.specific_heat = row.specific_heat.at(b.temperature);
            }
        }
        true
    }
}
