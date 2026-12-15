//! Measured chamber formation (G3.2 live hook, research 6.1): geometry
//! read off built matter — a board solid's outline stations and spans, a
//! hollow piece's bore cross-section, a bag piece's mouth section and
//! skin volume. Nothing here names a build kind (LAWS 7): the caller
//! (the server registry) decides what touches what; this module only
//! measures what the matter is. Refusals are `None` (no chamber forms),
//! never a default: a missing board, a solid (bore-less) nozzle piece or
//! a non-slab solid simply does not measure. The measured-gear
//! precedent (`mech_world::measure_gear`) is the shape of this code:
//! derive numbers from the solid's own cells, refuse loudly on matter
//! that does not carry them. Units: m, m2, m3.

use super::Station;
use crate::items::Form;
use crate::solid::SolidBody;
use creeer_math::glam::DVec3;
use std::f64::consts::PI;

/// Discharge coefficient of a nozzle/mouth bore: a sharp-edged tube in
/// the researched 0.6-0.65 band (research 2.5, B.4). One stated value
/// for every measured bore (the orifice law's input, §5.5), not a
/// per-build fit.
pub const BORE_CD: f64 = 0.62;

/// Formation bounds (labelled v1 measurement gates, like the gear
/// measure's bore-band): a board slab is thin against its width, and a
/// chamber board spans at least this much (the researched hand
/// bellows are 0.6-0.9 m; the floor only refuses scraps).

/// Largest thickness/width ratio that still reads as a board slab.
const MAX_THICK_OVER_WIDTH: f64 = 0.35;
/// Smallest board span (m) that forms a chamber.
const MIN_BOARD_SPAN_M: f64 = 0.20;
/// Smallest board width (m) that forms a chamber.
const MIN_BOARD_WIDTH_M: f64 = 0.10;

/// One board solid measured as a chamber board: outline stations
/// (distance from the measured-minimum along end, width there), the
/// span and thickness, and which local axes carry along/width/thick
/// (the caller turns those into world frames from the body pose).
#[derive(Clone, Debug, PartialEq)]
pub struct BoardMeasure {
    pub stations: Vec<Station>,
    pub board_length_m: f64,
    pub thickness_m: f64,
    pub along_axis: usize,
    pub width_axis: usize,
    pub thickness_axis: usize,
    /// Bounds centre in solid-local coordinates (m).
    pub bounds_centre: DVec3,
}

fn axis_coord(v: DVec3, axis: usize) -> f64 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

/// Measures `solid` as a board slab, or `None` when it is not one
/// (empty, degenerate, or too thick/narrow to be a board). Stations
/// are sampled at five equal spans (the wedge law's sampling,
/// research 6.2): the width at a station is the outline width of the
/// solid's own cell vertices near that span, widening the window
/// until vertices are found and so interpolating a single-cell slab
/// exactly (its vertices live only at the ends).
pub fn measure_board(solid: &SolidBody) -> Option<BoardMeasure> {
    let cells = solid.cells();
    if cells.is_empty() {
        return None;
    }
    let (blo, bhi) = solid.bounds()?;
    let sizes = bhi - blo;
    let size = [sizes.x, sizes.y, sizes.z];
    if size.iter().any(|s| !(s.is_finite() && *s > 0.0)) {
        return None;
    }
    // Longest = along, shortest of the rest = thick, the remaining
    // index = width (first extremum wins, deterministic on ties).
    let mut along = 0usize;
    for i in 1..3 {
        if size[i] > size[along] {
            along = i;
        }
    }
    let mut thick = (along + 1) % 3;
    for i in 0..3 {
        if i != along && size[i] < size[thick] {
            thick = i;
        }
    }
    let width_axis = 3 - along - thick;
    let (len, wid, thi) = (size[along], size[width_axis], size[thick]);
    if len < MIN_BOARD_SPAN_M || wid < MIN_BOARD_WIDTH_M || thi > MAX_THICK_OVER_WIDTH * wid {
        return None;
    }
    // (along, width) of every cell vertex, relative to the bounds min.
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for cell in cells.iter() {
        for &v in &cell.vertices {
            pts.push((
                axis_coord(v, along) - axis_coord(blo, along),
                axis_coord(v, width_axis) - axis_coord(blo, width_axis),
            ));
        }
    }
    if pts.len() < 4 {
        return None;
    }
    let mut stations = Vec::with_capacity(5);
    for i in 0..5 {
        #[allow(clippy::cast_precision_loss)]
        let s = len * i as f64 / 4.0;
        let mut half = len / 8.0;
        let (mut wlo, mut whi) = (f64::INFINITY, f64::NEG_INFINITY);
        loop {
            for &(a, w) in &pts {
                if (a - s).abs() <= half {
                    wlo = wlo.min(w);
                    whi = whi.max(w);
                }
            }
            if whi >= wlo || half >= len / 2.0 {
                break;
            }
            half *= 2.0;
            wlo = f64::INFINITY;
            whi = f64::NEG_INFINITY;
        }
        if !(whi >= wlo && whi > wlo) {
            return None;
        }
        stations.push(Station {
            along_m: s,
            width_m: whi - wlo,
        });
    }
    Some(BoardMeasure {
        stations,
        board_length_m: len,
        thickness_m: thi,
        along_axis: along,
        width_axis,
        thickness_axis: thick,
        bounds_centre: (blo + bhi) * 0.5,
    })
}

/// The inside of a hollow block piece as edge lengths (m), longest
/// first — `None` for a solid piece or a wall that eats the inside.
fn inside_edges(form: &Form, wall: f64) -> Option<[f64; 3]> {
    let Form::Block { size } = form else {
        return None;
    };
    if !(wall > 0.0 && wall.is_finite()) {
        return None;
    }
    let inner = *size - DVec3::splat(2.0 * wall);
    if inner.to_array().iter().any(|e| !(e.is_finite() && *e > 0.0)) {
        return None;
    }
    let mut e = [inner.x, inner.y, inner.z];
    e.sort_by(|a, b| b.total_cmp(a));
    Some(e)
}

/// A hollow piece's bore cross-section (m2): the inside section across
/// its longest inside axis — the opening a tube of this piece presents
/// along its bore. `None` when the piece is not hollow (a solid piece
/// has no bore to measure; formation refuses, never invents one).
pub fn measure_bore_area_m2(form: &Form, wall: f64) -> Option<f64> {
    let e = inside_edges(form, wall)?;
    Some(e[1] * e[2])
}

/// A bag piece measured: the mouth section (m2, the inside section
/// across its longest inside axis, as [`measure_bore_area_m2`]) and
/// the dead volume (m3): the skin's own material volume (outer form
/// less inside) — at full close the folded skin is the air that
/// cannot be swept, of that order. `None` for a solid (bore-less)
/// piece: a bag is hollow matter by construction here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BagMeasure {
    pub dead_volume_m3: f64,
    pub mouth_area_m2: f64,
}

pub fn measure_bag(form: &Form, wall: f64) -> Option<BagMeasure> {
    let e = inside_edges(form, wall)?;
    let inside_vol = e.iter().product::<f64>();
    let dead = form.volume() - inside_vol;
    if !(dead.is_finite() && dead >= 0.0) {
        return None;
    }
    Some(BagMeasure {
        dead_volume_m3: dead,
        mouth_area_m2: e[1] * e[2],
    })
}

/// The circular-bore area a measured section matches (m2 → diameter
/// m), for callers that state bores by diameter (rig comparisons).
pub fn bore_diameter_m(area_m2: f64) -> f64 {
    (area_m2 / PI).sqrt() * 2.0
}
