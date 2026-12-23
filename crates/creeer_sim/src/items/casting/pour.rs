//! Pouring one melt into another, and when a filling front stops (`casting.rs`).

use super::super::pool::{LiquidPool, temperature_at_enthalpy};
use super::alloy_curve;
use creeer_materials::{AlloyTable, MaterialTable};

/// Pours `other` into `dst` on the alloy curves (both enthalpies read,
/// merged, landed at the summed joules — the S6 book, never the S1
/// weighted sharp merge). True iff merged; false (dst untouched) when a
/// curve or any positive mass is missing: the merged curve is probed
/// before the bulks move, so false never follows a merge. No production
/// caller yet (item 10; the module doc records the deferral).
pub fn merge_pour(
    dst: &mut LiquidPool,
    other: &LiquidPool,
    table: &MaterialTable,
    alloys: &AlloyTable,
) -> bool {
    let total_mass = dst.mass() + other.mass();
    if total_mass <= 0.0 || total_mass.is_nan() {
        return false;
    }
    let (Some(cd), Some(cs)) = (
        alloy_curve(dst, table, alloys),
        alloy_curve(other, table, alloys),
    ) else {
        return false;
    };
    // Probe the merged composition's curve before touching dst.
    let mut probe = dst.bulk().clone();
    probe.merge(other.bulk());
    if alloy_curve(&LiquidPool::from_bulk(probe), table, alloys).is_none() {
        return false;
    }
    let total_j =
        dst.mass() * cd.at(dst.temperature_k()) + other.mass() * cs.at(other.temperature_k());
    dst.bulk_mut().merge(other.bulk());
    let Some(cm) = alloy_curve(dst, table, alloys) else {
        return true; // probed above: merged, landed cp-weighted by Bulk::merge
    };
    let temperature = temperature_at_enthalpy(&cm, total_j / dst.mass(), dst.bulk().temperature);
    LiquidPool::set_on(dst.bulk_mut(), &cm, temperature);
    true
}

/// Whether a filling front can no longer advance (misrun, T4): the pool's
/// temperature is below its alloy liquidus with solid fraction above the
/// family's misrun share (pack data, flagged estimate). No family, no
/// curve: no refusal is invented — the caller keeps filling.
pub fn fill_refused(pool: &LiquidPool, table: &MaterialTable, alloys: &AlloyTable) -> bool {
    let Some(curve) = alloy_curve(pool, table, alloys) else {
        return false;
    };
    let Some((_, liquidus)) = curve.melting() else {
        return false;
    };
    let Some(share) = alloys.misrun_fraction(&pool.bulk().composition) else {
        return false;
    };
    pool.temperature_k() < liquidus && curve.fraction_solid(curve.at(pool.temperature_k())) > share
}
