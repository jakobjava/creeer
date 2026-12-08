//! Pure stock-extraction and piece-formatting helpers for `world/lumber.rs`.

use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::LumberOp;
use creeer_sim::items::{Form, Piece};
use creeer_sim::woodworking::{Operation, Stock};

pub(super) struct StockInfo {
    pub(super) stock: Stock,
    pub(super) pos: DVec3,
    pub(super) along: DVec3,
    pub(super) up: DVec3,
    pub(super) side: DVec3,
    pub(super) is_tree: bool,
}

pub(super) fn net_to_op(op: LumberOp) -> Operation {
    match op {
        LumberOp::Rive => Operation::Rive,
        LumberOp::Hew => Operation::Hew,
        LumberOp::Shave => Operation::Shave,
        LumberOp::Slab => Operation::Slab,
    }
}

pub(super) fn op_verb(op: Operation) -> &'static str {
    match op {
        Operation::Rive => "riving planks",
        Operation::Hew => "hewing beam",
        Operation::Shave => "shaving shaft",
        Operation::Slab => "cutting cog-slabs",
    }
}

/// Converts a wooden item `piece` and its orientation `turn` into `(Stock, world_long_axis)`.
pub(super) fn piece_stock(piece: &Piece, turn: DQuat) -> Result<(Stock, DVec3), String> {
    let (stock, axis) = match piece.form {
        Form::Rod { radius, length } => (
            Stock::Log {
                length,
                radius,
                mass: piece.mass(),
                material: piece.material.clone(),
                density: piece.density,
            },
            DVec3::X,
        ),
        Form::Block { size } => {
            let mut dims = [size.x, size.y, size.z];
            dims.sort_by(|a, b| b.total_cmp(a));
            let axis = if size.x >= size.y && size.x >= size.z {
                DVec3::X
            } else if size.y >= size.z {
                DVec3::Y
            } else {
                DVec3::Z
            };
            (
                Stock::Beam {
                    size: dims,
                    mass: piece.mass(),
                    material: piece.material.clone(),
                    density: piece.density,
                },
                axis,
            )
        }
        _ => return Err("cannot work that wooden shape".into()),
    };
    Ok((stock, (turn * axis).normalize_or(DVec3::X)))
}

/// Human-readable dimensions for one produced lumber piece.
pub(super) fn describe_piece(p: &Piece, op: Operation) -> String {
    match (op, p.form) {
        (Operation::Rive, Form::Block { size }) => format!(
            "plank ({:.2}m x {:.0}x{:.0}mm)",
            size.x,
            size.z * 1e3,
            size.y * 1e3
        ),
        (Operation::Hew, Form::Block { size }) => format!(
            "hewn beam ({:.2}m x {:.0}x{:.0}mm)",
            size.x,
            size.y * 1e3,
            size.z * 1e3
        ),
        (Operation::Slab, Form::Block { size }) => format!(
            "cog-slab ({:.2}m x {:.0}x{:.0}mm)",
            size.x,
            size.z * 1e3,
            size.y * 1e3
        ),
        (Operation::Shave, Form::Rod { radius, length }) => {
            format!("round shaft ({length:.2}m, Ø{:.0}mm)", radius * 2e3)
        }
        _ => format!("timber ({:.1} kg)", p.mass()),
    }
}
