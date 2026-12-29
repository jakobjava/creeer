//! The wood in the way of a blade that is as wide as it is long (ADR-0158): all that is under its
//! face, cut out of the cells exactly, so that a stroke is charged for just what it takes.

use super::super::clip::{CRUMB_VOL, SplitHalf, split_fine};
use super::super::{ConvexCell, FaceSurface, SolidBody};
use creeer_math::glam::DVec3;

/// A face pressed on wood, in the solid's own frame: the middle of it, the way it is pressed and
/// the way it runs (unit, square to each other), and half its length and width (m).
#[derive(Clone, Copy, Debug)]
pub struct Pressed {
    pub on: DVec3,
    pub into: DVec3,
    pub along: DVec3,
    pub half: (f64, f64),
}

/// The wood under a face, from `top` (m from the face's middle, the way it is pressed) on down.
#[derive(Clone, Debug)]
pub struct Column {
    under: Vec<ConvexCell>,
    face: Pressed,
    pub top: f64,
    /// Where the farthest of it ends (m).
    pub low: f64,
}

/// What of `cell` is not past any of `planes`.
fn within(cell: &ConvexCell, planes: &[(DVec3, f64)]) -> Option<ConvexCell> {
    let mut left = cell.clone();
    for (n, d) in planes {
        match split_fine(&left, *n, *d, FaceSurface::CutWood).0 {
            SplitHalf::Cell(c) => left = c,
            SplitHalf::Empty | SplitHalf::Culled => return None,
        }
    }
    Some(left)
}

impl SolidBody {
    /// The wood under `face`, from `behind` it (m) on: none if there is none.
    pub fn column(&self, face: &Pressed, behind: f64) -> Option<Column> {
        let Pressed {
            on,
            into,
            along,
            half,
        } = *face;
        let aside = along.cross(into);
        let sides = [
            (along, half.0),
            (-along, half.0),
            (aside, half.1),
            (-aside, half.1),
            (-into, behind),
        ]
        .map(|(n, far)| (n, n.dot(on) + far));
        let cells = self.cells();
        let near = |c: &&ConvexCell| {
            let (middle, size) = (
                0.5 * (c.bounds.0 + c.bounds.1),
                0.5 * (c.bounds.1 - c.bounds.0),
            );
            sides
                .iter()
                .all(|(n, d)| n.dot(middle) - size.dot(n.abs()) < *d)
        };
        let under: Vec<_> = (cells.iter().filter(near))
            .filter_map(|c| within(c, &sides))
            .collect();
        let deep = under
            .iter()
            .flat_map(|c| &c.vertices)
            .map(|v| (*v - on).dot(into));
        let (top, low) = deep.fold((f64::MAX, f64::MIN), |(t, l), d| (t.min(d), l.max(d)));
        (top < low).then_some(Column {
            under,
            face: *face,
            top,
            low,
        })
    }
}

impl Column {
    /// What of it is no deeper than `depth` below its top.
    fn down_to(&self, depth: f64) -> impl Iterator<Item = ConvexCell> {
        let into = self.face.into;
        let plane = [(into, into.dot(self.face.on) + self.top + depth)];
        self.under.iter().filter_map(move |c| within(c, &plane))
    }

    /// How much of it that is (m3).
    pub fn volume(&self, depth: f64) -> f64 {
        self.down_to(depth).map(|c| c.volume).sum()
    }

    /// How deep `volume` (m3) of it goes: what stands high is taken first, all else from there on
    /// down as it is come to.
    pub fn goes(&self, volume: f64) -> f64 {
        let left = self.low - self.top;
        if self.volume(left) <= volume {
            return left;
        }
        // (No less than if there were wood under all of the face: from there it is closed in on.)
        let (mut under, mut over) = ((0.0, -volume), (left, f64::INFINITY));
        let face = 4.0 * self.face.half.0 * self.face.half.1;
        let mut at = (volume / face).min(0.5 * left);
        for _ in 0..24 {
            let off = self.volume(at) - volume;
            if off.abs() < 1e-3 * volume {
                return at;
            }
            if off < 0.0 {
                under = (at, off);
            } else {
                over = (at, off);
            }
            let line = if over.1.is_finite() {
                under.0 - under.1 * (over.0 - under.0) / (over.1 - under.1)
            } else {
                4.0 * at
            };
            let span = over.0 - under.0;
            at = line.clamp(under.0 + 0.1 * span, under.0 + 0.9 * span);
        }
        under.0
    }

    /// How deep the least of it goes that is cut off at all: less is no cell, and stays where it is.
    pub fn least(&self) -> f64 {
        self.goes(2.0 * CRUMB_VOL)
    }

    /// Of what is taken down to `depth`: a place in it, and where along the blade there is any
    /// (its middle, m along from the face's, and half as long).
    pub fn taken(&self, depth: f64) -> Option<(DVec3, (f64, f64))> {
        let Pressed { on, along, .. } = self.face;
        let parts: Vec<ConvexCell> = self.down_to(depth).collect();
        let most = (parts.iter()).max_by(|a, b| a.volume.total_cmp(&b.volume))?;
        let far = parts
            .iter()
            .flat_map(|c| &c.vertices)
            .map(|v| (*v - on).dot(along));
        let (lo, hi) = far.fold((f64::MAX, f64::MIN), |(l, h), d| (l.min(d), h.max(d)));
        Some((most.centroid, (0.5 * (lo + hi), 0.5 * (hi - lo))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::{PlaneExtent, SolidBase, SolidCut};

    /// Two steps under a face: the higher is taken first, then both, and what was asked for is what
    /// is gone.
    #[test]
    fn it_goes_as_deep_as_its_volume() {
        let surface = FaceSurface::CutWood;
        let half = DVec3::new(0.05, 0.015, 0.02);
        let mut wood = SolidBody::from_base(SolidBase::Box { half, surface }, "w", 430.0, None);
        // (Right of the middle its top is 4 mm lower.)
        let at = DVec3::new(0.025 + 0.001, 0.0, 0.018);
        wood.apply(SolidCut::Kerf {
            point: at,
            normal: DVec3::X,
            kerf: 0.05,
            extent: PlaneExtent {
                center: at,
                along: DVec3::Z,
                half_along: 0.002,
                across: DVec3::Y,
                half_across: 0.02,
            },
            surface,
        });
        let face = Pressed {
            on: DVec3::new(0.0, 0.0, 0.021),
            into: DVec3::NEG_Z,
            along: DVec3::Y,
            half: (0.1, 0.006),
        };
        let column = wood.column(&face, 0.005).expect("wood");
        assert!((column.top - 0.001).abs() < 1e-9 && (column.low - 0.041).abs() < 1e-9);
        // (7 mm of the high side are under it, 30 mm long.)
        for (volume, deep) in [
            (7.0 * 30.0 * 2.0e-9, 0.002),
            (7.0 * 30.0 * 4e-9 + 12.0 * 30.0 * 1e-9, 0.005),
        ] {
            let goes = column.goes(volume);
            assert!((goes - deep).abs() < 1e-5, "{goes} m, not {deep}");
            assert!((column.volume(goes) / volume - 1.0).abs() < 2e-3);
        }
        assert!((column.goes(1.0) - 0.04).abs() < 1e-9, "all of it");
        let (_, (middle, half)) = column.taken(0.001).expect("some");
        assert!(middle.abs() < 1e-9 && (half - 0.015).abs() < 1e-9);
    }
}
