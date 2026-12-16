//! After a sever, no two pieces' physics hulls may claim the same matter (ADR-0117):
//! the remainder's merged hulls bulge over the notch the fragment came from.

use super::tests_hulls::bored_blank;
use super::*;
use creeer_physics::world::hull::Hull;
use creeer_physics::world::narrow;
use creeer_physics::world::shape::{Pose, Shape};
use std::sync::Arc;

/// The deepest overlap (m, positive) between hulls of different pieces, all in the parent frame.
pub(super) fn worst_overlap(pieces: &[SolidBody]) -> f64 {
    let hulls: Vec<Vec<Hull>> = pieces
        .iter()
        .map(|p| p.physics_hulls(DVec3::ZERO))
        .collect();
    worst_overlap_of(&hulls)
}

/// [`worst_overlap`] for already derived hull sets, one per piece.
pub(super) fn worst_overlap_of(hulls: &[Vec<Hull>]) -> f64 {
    let pose = Pose {
        position: DVec3::ZERO,
        rotation: creeer_math::glam::DQuat::IDENTITY,
    };
    let mut worst = 0.0f64;
    for i in 0..hulls.len() {
        for j in i + 1..hulls.len() {
            for a in &hulls[i] {
                for b in &hulls[j] {
                    let (sa, sb) = (
                        Shape::Hull(Arc::new(a.clone())),
                        Shape::Hull(Arc::new(b.clone())),
                    );
                    for raw in narrow::shapes((pose, &sa), (pose, &sb), 0.0) {
                        worst = worst.max(-raw.gap());
                    }
                }
            }
        }
    }
    worst
}

/// Four through-kerfs of half-length `h` square about `(cx, cy)`: a square chip parted from the block.
pub(super) fn pocket(blank: &mut SolidBody, cx: f64, cy: f64, h: f64) {
    for (nx, ny) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let normal = DVec3::new(nx, ny, 0.0);
        let along = DVec3::new(-ny, nx, 0.0);
        let centre = DVec3::new(cx + nx * h, cy + ny * h, 0.0);
        let _ = blank.apply(SolidCut::Plane {
            point: centre,
            normal,
            kerf: 0.0035,
            extent: Some(PlaneExtent {
                center: centre,
                along,
                half_along: h + 0.002,
                across: DVec3::Z,
                half_across: 0.3,
            }),
            surface: FaceSurface::CutWood,
        });
    }
}

#[test]
#[ignore = "diagnostic"]
fn sever_overlap_probe() {
    for (cx, cy, h) in [
        (0.1, 0.1, 0.03),
        (0.0, 0.0, 0.05),
        (-0.12, 0.05, 0.02),
        (0.15, -0.15, 0.06),
    ] {
        let mut blank = bored_blank();
        pocket(&mut blank, cx, cy, h);
        let parts = blank.components_with_law(None);
        let cells: Vec<usize> = parts.iter().map(|p| p.cells().len()).collect();
        let hulls: Vec<usize> = parts
            .iter()
            .map(|p| p.physics_hulls(DVec3::ZERO).len())
            .collect();
        eprintln!(
            "PROBE pocket {cx},{cy},{h}: cells {cells:?} hulls {hulls:?} worst overlap {:.6} m",
            worst_overlap(&parts)
        );
    }
}
