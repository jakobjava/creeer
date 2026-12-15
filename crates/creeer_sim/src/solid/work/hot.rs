//! Compaction (G3.2 S7, ADR-0056 addendum): the state change a hot dent
//! blow leaves behind, applied in [`super::apply_contact_hot`] after the
//! dent cut itself. Pore volume closes by the pack exponent against the
//! blow's mean plastic strain (the dent volume over the solid volume
//! before the blow); the closed volume that was trapped slag leaves as
//! shed mass; the cells shrink to the closed volume about their
//! centroid, and density/composition follow from the remaining masses —
//! so mass, volume and composition close by construction (the tests'
//! ledger reads them back from the solid's own fields). O(cells) per
//! blow: the cell rebuild below, bounded by the solid's cell count.

use crate::solid::{ConvexCell, Shape, SolidBody};
use creeer_materials::HotWork;
use creeer_math::det;
use creeer_math::glam::DVec3;

/// Compacts `solid` after a dent that removed `dent_m3` from it, under
/// its resolved `hot` data (resolved for this solid's composition before
/// the blow). Returns the shed mass per constituent (at most the trapped
/// phase), whether the solid reshaped, and the removed-volume equivalent
/// (at the pre-compaction density) of any sliver cell the shrink took
/// under the cell minimum: such a cell leaves as removed matter booked
/// in the caller's removed volume, so one sliver never stalls the whole
/// compaction (round-1 minor 4). No-op when the solid carries no pore
/// volume, the dent moved nothing, or every cell is a sliver.
pub(super) fn compact(
    solid: &mut SolidBody,
    hot: &HotWork,
    dent_m3: f64,
) -> (Vec<(String, f64)>, bool, f64) {
    let none = (Vec::new(), false, 0.0);
    if dent_m3.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) || hot.sound_density <= 0.0 {
        return none;
    }
    let (mass, vol) = (solid.mass(), solid.volume());
    if !(mass > 0.0 && vol > 0.0) {
        return none;
    }
    let matter_vol = mass / hot.sound_density;
    let pore_vol = (vol - matter_vol).max(0.0);
    if pore_vol <= 0.0 {
        return none;
    }
    // Mean plastic strain of the blow: dent volume over the volume it
    // struck (the post-dent volume plus what the dent took).
    let strain = dent_m3 / (vol + dent_m3);
    let pore_after = pore_vol * det::exp(-hot.compaction_k * strain);
    let closed = pore_vol - pore_after;
    if closed <= 0.0 {
        return none;
    }
    // Constituent masses (shares normalised; a single-material solid
    // carries its one material whole and sheds nothing).
    let shares: Vec<(String, f64)> = if solid.alloy.is_empty() {
        vec![(solid.material.clone(), 1.0)]
    } else {
        solid.alloy.clone()
    };
    let total_share: f64 = shares.iter().map(|(_, f)| f).sum();
    if total_share <= 0.0 {
        return none;
    }
    let mut masses: Vec<(String, f64)> = shares
        .iter()
        .map(|(n, f)| (n.clone(), mass * f / total_share))
        .collect();
    // Trapped-phase shed: the closed pore volume leaves as shed phase
    // first (slag-filled pockets squeeze out), capped by what is there.
    let (mut shed_kg, mut shed_vol) = (0.0, 0.0);
    if let Some(name) = &hot.shed
        && hot.shed_density > 0.0
        && let Some(slot) = masses.iter_mut().find(|(n, _)| n == name)
    {
        shed_vol = (slot.1 / hot.shed_density).min(closed);
        shed_kg = shed_vol * hot.shed_density;
        slot.1 -= shed_kg;
    }
    let mass_after = mass - shed_kg;
    let vol_after = (matter_vol - shed_vol + pore_after).max(0.0);
    if mass_after <= 0.0 || vol_after <= 0.0 {
        return none;
    }
    // Shrink the cells to the closed volume about their centroid. A cell
    // the shrink takes under the cell minimum will not rebuild: it
    // leaves as removed matter (booked below), never stalling the rest.
    let cells = solid.cells();
    let centre: DVec3 = cells.iter().map(|c| c.centroid * c.volume).sum::<DVec3>() / vol;
    let k = det::cbrt(vol_after / vol);
    let rho_pre = solid.density;
    let mut scaled: Vec<ConvexCell> = Vec::with_capacity(cells.len());
    let mut dropped_vol = 0.0;
    for cell in cells.iter() {
        let vertices: Vec<DVec3> = cell
            .vertices
            .iter()
            .map(|v| centre + (*v - centre) * k)
            .collect();
        let faces: Vec<_> = cell
            .faces
            .iter()
            .map(|f| crate::solid::ConvexFace {
                normal: f.normal,
                offset: f.normal.dot(centre) + (f.offset - f.normal.dot(centre)) * k,
                ring: f.ring.clone(),
                surface: f.surface,
            })
            .collect();
        match ConvexCell::from_mesh(vertices, faces) {
            Some(c) => scaled.push(c),
            None => dropped_vol += cell.volume * k * k * k,
        }
    }
    let actual_vol: f64 = scaled.iter().map(|c| c.volume).sum();
    // Dropped sliver mass at the scaled solid's density, returned as the
    // removed-volume equivalent at the pre-compaction density so the
    // caller's removed book (laid at that density) closes exactly.
    let dropped_mass = dropped_vol * mass_after / vol_after;
    if actual_vol <= 0.0 || dropped_mass >= mass_after {
        return none;
    }
    let dropped_equiv = if rho_pre > 0.0 {
        dropped_mass / rho_pre
    } else {
        0.0
    };
    solid.shape = Shape::Cells(scaled.into());
    for p in &mut solid.pith {
        *p = centre + (*p - centre) * k;
    }
    for m in &mut solid.marks {
        m.a = centre + (m.a - centre) * k;
        m.b = centre + (m.b - centre) * k;
    }
    // Density from the kept mass over the rebuilt volume: the mass book
    // then closes against the geometry exactly (kept + shed + dropped).
    solid.density = (mass_after - dropped_mass) / actual_vol;
    solid.prune_marks();
    if !solid.alloy.is_empty() {
        solid.alloy = masses
            .iter()
            .filter(|(_, m)| *m > 0.0)
            .map(|(n, m)| (n.clone(), m / mass_after))
            .collect();
    }
    let shed = match &hot.shed {
        Some(name) if shed_kg > 0.0 => vec![(name.clone(), shed_kg)],
        _ => Vec::new(),
    };
    (shed, true, dropped_equiv)
}
