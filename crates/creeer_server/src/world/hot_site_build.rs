//! Building a hot site from discovered matter (G3.2 S2): bed lumps from
//! the bed bulk (the step-3 construction — born state from the row at the
//! bulk's temperature, equal lumps at the grain's sphere mass), the
//! hearth config measured from the solid (top area less the crucible
//! footprint radiates; wall conductance k·A/L through the solid at its
//! measured surface and smallest thickness), the charge pool from its
//! bulk. Split from `hot_site_discover.rs` for the 400-line limit.
//! `None` when the matter cannot form a site (a row, a curve or a
//! positive area missing) — data gaps refuse, never default.

use super::hot_site::HotSite;
use super::hot_site_data::ReductionTable;
use super::hot_site_discover::{Discovered, Vessel};
use creeer_sim::fuel::{FuelLump, equiv_radius};
use creeer_sim::hearth::{Heap, Hearth, HearthConfig, HearthLump};
use creeer_sim::heat_state::SolidHeat;
use creeer_sim::items::Form;
use creeer_sim::items::kit::Densities;
use creeer_sim::items::pool::LiquidPool;

/// Modelling resolution cap: the most fuel lumps one bed is discretised
/// into (a numerical choice like heat_state's two-node split, not material
/// data). A larger bed burns as fewer, larger lumps — the parcel law is
/// unchanged, the lump granularity coarsens.
const MAX_LUMPS: usize = 512;
/// Lump discretisation (kg) for a bed bulk carrying no grain size: the
/// fire step-3 rig's stated lump mass (50 g born-char lumps).
const GRADED_LUMP_KG: f64 = 0.05;
/// Universal air (step-3 rig values, research 5.3): ambient temperature
/// (the thermal reference), pressure, oxygen mole fraction (argon in N2).
const AMBIENT_K: f64 = 293.15;
const AMBIENT_PA: f64 = 101_325.0;
const OXYGEN_FRACTION: f64 = 0.21;

/// One bed's discretised lumps and the per-lump numbers the shaft
/// feeder reuses when it makes fresh base lumps (S4).
pub(super) struct BedLumps {
    pub(super) lumps: Vec<HearthLump>,
    pub(super) per_lump_kg: f64,
    pub(super) radius_m: f64,
    pub(super) radiation_area_m2: f64,
}

/// Equal lumps summing exactly to the bulk's mass (the step-3
/// construction): grain-sphere mass or the graded 50 g, capped.
pub(super) fn bed_lumps(
    bed_bulk: &creeer_sim::items::Bulk,
    bed_row: &creeer_materials::Material,
    exposed_m2: f64,
) -> Option<BedLumps> {
    let lump_kg = if bed_bulk.grain > 0.001 {
        let r = 0.5 * bed_bulk.grain;
        bed_row.density * 4.0 / 3.0 * std::f64::consts::PI * r * r * r
    } else {
        GRADED_LUMP_KG
    };
    let lump_kg = lump_kg.clamp(1e-9, f64::INFINITY);
    #[allow(clippy::cast_possible_truncation)]
    let count = ((bed_bulk.mass / lump_kg).ceil() as usize).clamp(1, MAX_LUMPS);
    #[allow(clippy::cast_precision_loss)]
    let per_lump_kg = bed_bulk.mass / count as f64;
    #[allow(clippy::cast_precision_loss)]
    let radiation_area_m2 = exposed_m2 / count as f64;
    let radius_m = equiv_radius(per_lump_kg, bed_row.density);
    let mut heat = SolidHeat::born(Some(bed_row));
    heat.surface_k = bed_bulk.temperature;
    heat.core_k = bed_bulk.temperature;
    if !heat.valid() {
        return None;
    }
    let lumps: Vec<HearthLump> = (0..count)
        .map(|_| HearthLump {
            lump: FuelLump::new(per_lump_kg, &heat, bed_row, radius_m),
            radius_m,
            radiation_area_m2,
            velocity_scale: 1.0,
        })
        .collect();
    Some(BedLumps {
        lumps,
        per_lump_kg,
        radius_m,
        radiation_area_m2,
    })
}

/// Builds a site from discovered matter `d` (see the module docs).
pub(super) fn build_hot_site(
    d: &Discovered,
    densities: &Densities,
    table: &creeer_materials::MaterialTable,
    reduction: Option<&ReductionTable>,
) -> Option<HotSite> {
    let bed_row = densities.material(&d.bed_row)?;
    let reaction = bed_row.reaction.clone()?;
    if !d.bed_bulk.temperature.is_finite() {
        return None;
    }
    let vessel = match &d.vessel {
        Some(v) => Some(vessel_link(v, densities, table, reduction)?),
        None => None,
    };
    let reducible = vessel.as_ref().is_some_and(|v| v.reducible);
    let exposed = d.top_area_m2 - vessel.as_ref().map_or(0.0, |v| v.footprint_m2);
    if exposed <= 0.0 || exposed.is_nan() {
        return None;
    }
    let built = bed_lumps(&d.bed_bulk, bed_row, exposed)?;
    let lumps = built.lumps;
    // Wall link: conduction through the hearth solid, k·A/L with the
    // solid row's conductivity at the bed temperature, its measured
    // surface and its smallest thickness as the path length.
    let solid_row = densities.material(&d.solid_row)?;
    let wall =
        solid_row.conductivity.at(d.bed_bulk.temperature) * d.surface_area_m2 / d.thickness_m;
    if !wall.is_finite() || wall < 0.0 {
        return None;
    }
    let cfg = HearthConfig {
        volume_m3: d.solid_volume_m3,
        ambient_k: AMBIENT_K,
        pressure_pa: AMBIENT_PA,
        oxygen_mole_fraction: OXYGEN_FRACTION,
        bed_cross_section_m2: d.top_area_m2,
        wall_conductance_w_per_k: wall,
    };
    let hearth = Hearth::new(cfg, lumps, reaction, bed_row.emissivity);
    // Reduction reads the stratified parcel's reducing top layer
    // (ADR-0065 step 3b, binding for S3); metal-row charges keep the
    // shipped 1-layer parcel bit-for-bit. The count 4 is ADR-0065's
    // evidenced working point (top-cell CO converges 2->4->8 with
    // diminishing increments; peak temperatures do not) — a stated
    // modelling constant until site layering is configurable
    // (future-improvements, Heat).
    let heap = loose_heap(d, bed_row, solid_row, exposed);
    let hearth = if let Some(heap) = &heap {
        // Its slabs, side by side (ADR-0127).
        hearth.with_layer_count(heap.slab_count(d.bed_bulk.mass))
    } else if reducible {
        hearth.with_layer_count(4)
    } else {
        hearth
    };
    let site = match vessel {
        Some(v) => HotSite::new(hearth, v.charge, v.exchange_m2, v.emissivity, 0.0),
        None => HotSite::bed_alone(hearth),
    }
    .with_heap(heap);
    Some(if reducible {
        site.with_reduction(reduction.expect("reducible implies a table").clone())
    } else {
        site
    })
}

/// The numbers a vessel in the fire gives its site.
struct VesselLink {
    charge: LiquidPool,
    footprint_m2: f64,
    exchange_m2: f64,
    emissivity: f64,
    /// Its charge names a reduction row's species (S3).
    reducible: bool,
}

fn vessel_link(
    v: &Vessel,
    densities: &Densities,
    table: &creeer_materials::MaterialTable,
    reduction: Option<&ReductionTable>,
) -> Option<VesselLink> {
    let emissivity = densities.material(&v.piece.material)?.emissivity;
    let Form::Block { size } = v.piece.form else {
        return None;
    };
    let footprint_m2 = size.x * size.y;
    let exchange_m2 = exchange_m2(v)?;
    if !(emissivity > 0.0 && exchange_m2 > 0.0) {
        return None;
    }
    let charge = LiquidPool::from_bulk(v.charge.clone());
    // S3: a charge carrying a reduction row's species is a species-named
    // ore charge — it forms a site on the sensible-enthalpy path (no
    // alloy curve exists for species constituents; S2 refused these).
    // Any other charge keeps the S2 rule (a buildable pool curve).
    let reducible = reduction
        .is_some_and(|t| (v.charge.composition.iter()).any(|(name, _)| t.row(name).is_some()));
    if !reducible {
        charge.alloy_enthalpy(table)?;
    }
    Some(VesselLink {
        charge,
        footprint_m2,
        exchange_m2,
        emissivity,
        reducible,
    })
}

/// What of the outside of vessel `v` faces the fire (m2): down among the coals all but its bottom,
/// which stands on the hearth; on top of the heap its bottom, and what its sides see of coals that
/// fall away from it at the angle they lie at: of a wall's half space (1 - sin a) / 2 (the view
/// from a wall onto a wide plane at its foot, Howell's catalogue C-3).
pub(super) fn exchange_m2(v: &Vessel) -> Option<f64> {
    let Form::Block { size } = v.piece.form else {
        return None;
    };
    Some(if v.on_heap {
        let (bottom, sides) = (size.x * size.z, 2.0 * size.y * (size.x + size.z));
        let (sin, _) = creeer_math::det::sin_cos(creeer_sim::items::bulk::REPOSE);
        bottom + sides * 0.5 * (1.0 - sin)
    } else {
        2.0 * (size.x * size.y + size.y * size.z + size.z * size.x) - size.x * size.y
    })
}

/// The bed as a loose heap (ADR-0127): only matter that has grains and gaps
/// between them lets air through. A bulk as dense as its solid has neither.
fn loose_heap(
    d: &Discovered,
    bed_row: &creeer_materials::Material,
    solid_row: &creeer_materials::Material,
    exposed_m2: f64,
) -> Option<Heap> {
    let voids = 1.0 - d.bed_bulk.bulk_density / bed_row.density;
    (d.bed_bulk.grain > 0.001 && voids > 0.01 && voids < 1.0).then(|| Heap {
        voids,
        bulk_density: d.bed_bulk.bulk_density,
        lump_m: d.bed_bulk.grain,
        repose_tan: super::hot_site_seat::repose_tan(),
        most_skin_m2: exposed_m2,
        floor_m2: d.top_area_m2,
        // At the air's temperature, so a reloaded fire has the same floor.
        floor_w_m2_k: solid_row.conductivity.at(AMBIENT_K) / d.thickness_m,
    })
}
