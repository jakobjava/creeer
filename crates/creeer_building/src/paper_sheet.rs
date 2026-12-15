//! Pattern → paper sheet (research `g3-drafting-jig` §3.3, §4 step 5):
//! one radial outline as a flat sheet of bast-fibre paper — a square
//! blank a margin past the pattern's outermost point, the pattern's full
//! contour as the sheet's printed line. Pure geometry: the server makes
//! the sheet's solid (its material is pack data) and lays the contour as
//! marks on it, so the printed line is matter a player can align a lay
//! by, prick through, trim and carry — never a client-only ghost.

use crate::radial_pattern::RadialPattern;
use creeer_math::det;
use creeer_math::glam::DVec3;

/// The printed sheet's thickness (m): 1 mm bast-fibre sheet (the kit's
/// bast strip is 1.5 mm; a printed sheet is thinner card).
pub const PAPER_THICKNESS_M: f64 = 0.001;
/// Blank margin (m) past the pattern's outermost point on every side:
/// paper to hold the sheet flat by and to trim away.
pub const PAPER_MARGIN_M: f64 = 0.04;

/// One printed sheet's geometry (m): half extents of the square blank
/// (x = y, z half the thickness) and the pattern's closed contour in
/// sheet-local metres, centred on the pattern centre.
#[derive(Clone, Debug, PartialEq)]
pub struct PaperSheet {
    pub half: DVec3,
    pub contour: Vec<[f64; 2]>,
}

/// The sheet `pattern` prints as, or why it cannot print: the pattern
/// must validate (sane radii, bounded contour) and its full contour must
/// be a simple closed polygon — a self-crossing outline has no sheet.
pub fn paper_sheet(pattern: &RadialPattern) -> Result<PaperSheet, String> {
    pattern.validate()?;
    let contour = pattern.full_contour();
    if contour.len() < 3 {
        return Err("pattern has no contour to print".into());
    }
    if !pattern.contour_is_simple() {
        return Err("pattern contour crosses itself; it cannot print whole".into());
    }
    let outer = contour
        .iter()
        .map(|p| det::hypot(p[0], p[1]))
        .fold(0.0f64, f64::max);
    let half_xy = outer + PAPER_MARGIN_M;
    Ok(PaperSheet {
        half: DVec3::new(half_xy, half_xy, 0.5 * PAPER_THICKNESS_M),
        contour,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gear_pattern_prints_a_square_sheet_a_margin_past_its_tips() {
        let pattern = RadialPattern::gear_guide(12);
        let sheet = paper_sheet(&pattern).expect("prints");
        let outer = pattern.outer_radius();
        assert!((sheet.half.x - (outer + PAPER_MARGIN_M)).abs() < 1e-12);
        assert_eq!(sheet.half.x, sheet.half.y);
        assert_eq!(sheet.half.z, 0.5 * PAPER_THICKNESS_M);
        assert_eq!(sheet.contour, pattern.full_contour());
    }

    #[test]
    fn a_self_crossing_or_empty_pattern_refuses_to_print() {
        let mut bowtie = RadialPattern::cam_guide(0.09, 0.34);
        bowtie.sector_points.swap(1, 5);
        assert!(paper_sheet(&bowtie).is_err(), "crossed contour refuses");
        let mut blank = RadialPattern::gear_guide(12);
        blank.sector_points.clear();
        assert!(paper_sheet(&blank).is_err(), "no points, no sheet");
    }
}
