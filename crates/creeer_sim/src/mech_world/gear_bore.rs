//! The bore of a cut wheel, felt from the inside: where matter begins all round (ADR-0100).

use super::gear_link::GearMeasureError;
use super::gear_measure::percentile;
use crate::solid::ConvexCell;
use creeer_math::det;
use creeer_math::glam::DVec3;
use std::f64::consts::TAU;

/// So many ways all round it is felt, each time from the middle found before: roughly, until that is
/// found, and then finely.
const TIMES: [u16; 4] = [36, 36, 36, 360];
/// No more of its wall than this may be missing in one stretch (deg).
const OPEN: usize = 40;
/// So round it is (m, the mean square's root).
const ROUND: f64 = 1e-3;

/// So much wider a cell is felt than it is (m).
const SEAM: f64 = 1e-9;

/// A round hole: its middle and its radius.
pub(super) struct Bore {
    pub middle: DVec3,
    pub radius: f64,
}

/// The bore along `axis` in which `within` lies. Only what one could touch counts: the cells of a
/// piece much cut meet behind its walls, and by their corners a true circle was millimetres off.
pub(super) fn bore(
    cells: &[ConvexCell],
    within: DVec3,
    axis: DVec3,
) -> Result<Bore, GearMeasureError> {
    let u = axis.any_orthonormal_vector();
    let v = axis.cross(u);
    let mut middle = within;
    let mut found = None;
    for ways in TIMES {
        if cells.iter().any(|c| holds(c, middle)) {
            return Err(GearMeasureError::NoBore);
        }
        let felt: Vec<Option<(f64, f64)>> = (0..ways)
            .map(|k| {
                let (sin, cos) = det::sin_cos(TAU * f64::from(k) / f64::from(ways));
                let far = nearest(cells, middle, u * cos + v * sin)?;
                Some((far * cos, far * sin))
            })
            .collect();
        let open = longest_gap(&felt) * 360 / felt.len();
        if open > OPEN {
            return Err(GearMeasureError::BoreOpen { open_deg: open });
        }
        let wall: Vec<(f64, f64)> = felt.into_iter().flatten().collect();
        let (x, y) = circle(&wall).ok_or(GearMeasureError::NoBore)?;
        middle += u * x + v * y;
        found = Some((wall, (x, y)));
    }
    let (wall, (x, y)) = found.ok_or(GearMeasureError::NoBore)?;
    let mut far: Vec<f64> = wall.iter().map(|p| det::hypot(p.0 - x, p.1 - y)).collect();
    far.sort_by(f64::total_cmp);
    #[allow(clippy::cast_precision_loss)] // a few hundred
    let many = far.len() as f64;
    let mean = far.iter().sum::<f64>() / many;
    let off = (far.iter().map(|r| (r - mean) * (r - mean)).sum::<f64>() / many).sqrt();
    if off > ROUND {
        return Err(GearMeasureError::BoreNotRound { residual_m: off });
    }
    // (A bit's hole is cut as a figure of many sides, its corners on the circle it stands for.)
    let radius = percentile(&far, 0.95);
    Ok(Bore { middle, radius })
}

/// Whether a place is in a cell's matter.
fn holds(cell: &ConvexCell, at: DVec3) -> bool {
    cell.faces.iter().all(|f| f.normal.dot(at) < f.offset)
}

/// How far from `from` the first matter is that way.
fn nearest(cells: &[ConvexCell], from: DVec3, way: DVec3) -> Option<f64> {
    let hit = |c: &ConvexCell| {
        let (mut near, mut far) = (0.0f64, f64::INFINITY);
        for f in &c.faces {
            // (Between two cells that meet there is no way through.)
            let gap = f.offset - f.normal.dot(from) + SEAM;
            let toward = f.normal.dot(way);
            if toward > 1e-12 {
                far = far.min(gap / toward);
            } else if toward < -1e-12 {
                near = near.max(gap / toward);
            } else if gap < 0.0 {
                return None;
            }
        }
        (near < far).then_some(near)
    };
    cells.iter().filter_map(hit).min_by(f64::total_cmp)
}

/// The most ways one after the other, round and round, that met nothing.
fn longest_gap(felt: &[Option<(f64, f64)>]) -> usize {
    let (mut most, mut run) = (0, 0);
    for p in felt.iter().chain(felt) {
        run = if p.is_none() { run + 1 } else { 0 };
        most = most.max(run);
    }
    most.min(felt.len())
}

/// The middle of the circle nearest `points` (Kasa's fit: 2ax + 2by + c = x² + y² by least squares,
/// taken from the points' own middle, where it is two equations).
fn circle(points: &[(f64, f64)]) -> Option<(f64, f64)> {
    #[allow(clippy::cast_precision_loss)] // a few hundred
    let many = points.len() as f64;
    let sum = points
        .iter()
        .fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
    let mid = (sum.0 / many, sum.1 / many);
    let (mut xx, mut xy, mut yy, mut xr, mut yr) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for p in points {
        let (x, y) = (p.0 - mid.0, p.1 - mid.1);
        let r = x * x + y * y;
        (xx, xy, yy) = (xx + x * x, xy + x * y, yy + y * y);
        (xr, yr) = (xr + x * r, yr + y * r);
    }
    let whole = 2.0 * (xx * yy - xy * xy);
    let at = (
        (xr * yy - yr * xy) / whole + mid.0,
        (yr * xx - xr * xy) / whole + mid.1,
    );
    (at.0.is_finite() && at.1.is_finite()).then_some(at)
}
