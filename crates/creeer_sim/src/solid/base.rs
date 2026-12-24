//! The cells a recipe stands for (split from `mod.rs` for the line limit).

use super::{ConvexCell, DVec3, SolidBase, shapes};

pub(super) fn build_base_cells(base: &SolidBase) -> Vec<ConvexCell> {
    match base {
        SolidBase::Box { half, surface } => shapes::cell_box(DVec3::ZERO, *half, *surface)
            .into_iter()
            .collect(),
        SolidBase::CurvedStem {
            rings, sides, bark, ..
        } => rings
            .windows(2)
            .filter_map(|w| {
                shapes::cell_frustum(
                    w[0].center,
                    w[0].radius,
                    w[1].center,
                    w[1].radius,
                    *sides,
                    *bark,
                )
            })
            .collect(),
        SolidBase::Lump { half, surface } => {
            shapes::cell_lump(*half, *surface).into_iter().collect()
        }
    }
}
