//! The hole through a made thing that a shaft goes in (ADR-0166): found by feeling its wall from the
//! inside along each of the solid's own ways, wherever a hand bored it; its axis from its middles
//! near either face. What the thing is, is not asked: a cog, a wheel or a board has a hole or not.

use super::gear_bore::bore;
use crate::solid::{ConvexCell, SolidBody};
use creeer_math::glam::DVec3;

/// Its middles are felt so far to either side of the middle, of how thick it is there.
const FELT: f64 = 0.3;

/// A round hole right through a solid, in the solid's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    /// On its axis, half way between the solid's two faces (m).
    pub middle: DVec3,
    /// The way through it (unit).
    pub axis: DVec3,
    pub radius: f64,
    /// Half as thick as the solid is along it, and how far from it the solid reaches (m).
    pub half: f64,
    pub reach: f64,
}

impl Hole {
    /// The hole through the middle of `solid`, if there is a round one along one of its own ways.
    pub fn of(solid: &SolidBody) -> Option<Self> {
        let cells = solid.cells();
        let within = solid.mass_properties().1;
        [DVec3::Z, DVec3::Y, DVec3::X]
            .into_iter()
            .find_map(|axis| Self::along(&cells, within, axis))
            .filter(|h| {
                let deep = h.half + 0.01;
                let from = h.middle - h.axis * deep;
                solid.raycast(from, h.axis, 2.0 * deep).is_none()
            })
    }

    fn along(cells: &[ConvexCell], within: DVec3, axis: DVec3) -> Option<Self> {
        let corners = || cells.iter().flat_map(|c| &c.vertices);
        let thick = |axis: DVec3| {
            let along = corners().map(|p| (*p - within).dot(axis));
            along.fold((f64::MAX, f64::MIN), |(l, h), d| (l.min(d), h.max(d)))
        };
        let (lo, hi) = thick(axis);
        let middle = within + axis * (0.5 * (lo + hi));
        let off = axis * (FELT * (hi - lo));
        // (Bored by hand it goes through a little aslant: by its middles near either face.)
        let ends = [middle - off, middle + off].map(|at| bore(cells, at, axis));
        let [Ok(from), Ok(to)] = ends else {
            return None;
        };
        let axis = (to.middle - from.middle).try_normalize()?;
        let on = from.middle.midpoint(to.middle);
        let along = corners().map(|p| (*p - on).dot(axis));
        let (lo, hi) = along.fold((f64::MAX, f64::MIN), |(l, h), d| (l.min(d), h.max(d)));
        let reach = corners().map(|p| (*p - on).reject_from(axis).length());
        Some(Self {
            middle: on + axis * (0.5 * (lo + hi)),
            axis,
            radius: from.radius.min(to.radius),
            half: 0.5 * (hi - lo),
            reach: reach.fold(0.0, f64::max),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::{FaceSurface, SolidBase, SolidCut};
    use creeer_math::glam::DQuat;

    fn board(half: DVec3) -> SolidBody {
        let surface = FaceSurface::CutWood;
        SolidBody::from_base(
            SolidBase::Box { half, surface },
            "spruce_c24",
            420.0,
            Some(DVec3::X),
        )
    }

    fn bored(solid: &mut SolidBody, at: DVec3, axis: DVec3, deep: f64) {
        solid.apply(SolidCut::Bore {
            point: at - axis * 0.5 * deep,
            axis,
            radius: 0.0125,
            depth: deep,
            sides: 16,
            surface: FaceSurface::Split,
        });
    }

    /// Whichever way it goes through, a little aslant and off the middle, it is found as bored.
    #[test]
    fn a_hole_is_found_as_it_was_bored() {
        for (half, way) in [
            (DVec3::new(0.16, 0.16, 0.011), DVec3::Z),
            (DVec3::new(0.16, 0.011, 0.16), DVec3::Y),
            (DVec3::new(0.011, 0.16, 0.16), DVec3::X),
        ] {
            for aslant in [0.0, 0.03] {
                let tilt = DQuat::from_axis_angle(way.any_orthonormal_vector(), aslant);
                let axis = tilt * way;
                let at = way.any_orthonormal_vector() * 0.004;
                let mut solid = board(half);
                assert_eq!(Hole::of(&solid), None, "none is bored yet");
                bored(&mut solid, at, axis, 0.06);
                let hole = Hole::of(&solid).expect("a hole");
                let off = hole.axis.dot(axis).abs().clamp(0.0, 1.0);
                assert!(1.0 - off < 1e-5, "{way} {aslant}: along {}", hole.axis);
                let beside = (hole.middle - at).reject_from(axis).length();
                assert!(beside < 2e-4, "{way} {aslant}: {beside} m off");
                assert!((hole.radius - 0.0125).abs() < 2e-4, "{}", hole.radius);
                assert!((hole.half - 0.011).abs() < 0.006, "{}", hole.half);
                assert!(hole.reach > 0.22 && hole.reach < 0.24, "{}", hole.reach);
            }
        }
    }

    #[test]
    fn a_hole_not_bored_through_is_none() {
        for deep in [0.008, 0.016, 0.021] {
            let mut solid = board(DVec3::new(0.16, 0.16, 0.011));
            let top = DVec3::Z * 0.012;
            bored(&mut solid, top, DVec3::NEG_Z, 2.0 * (deep + 0.001));
            assert_eq!(Hole::of(&solid), None, "{deep} m deep");
        }
    }
}
