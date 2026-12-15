//! A two-point-legged marking tool built from its recipe row (the
//! dividers row, research §4 step 5): two steel rod legs, each with a prick point, turning
//! on the hinge block at the grip. The tip opening is assembly geometry
//! (the legs' turns about the hinge axis at the origin), set by
//! `Assembly::set_marking_opening`; fresh from the recipe the legs are
//! closed (tips together, opening 0). Legs' mass is the row's
//! `mass − head` at the legs' density, the hinge's its block at the head's.

use super::Recipe;
use crate::items::{Assembly, Form, Item, Part, Piece, WorkingEnd};
use creeer_math::glam::{DQuat, DVec3};

/// Builds the divider assembly of `row` (see module doc).
pub(super) fn pair_legs_item(
    row: &Recipe,
    densities: &crate::items::kit::Densities,
    leg_len: f64,
    leg_r: f64,
) -> Result<Item, String> {
    if !(leg_len > 0.0 && leg_r > 0.0 && leg_len.is_finite() && leg_r.is_finite()) {
        return Err(format!(
            "{}: legs {leg_len} m by {leg_r} m are no legs",
            row.name
        ));
    }
    let leg_rho = densities
        .of(&row.haft_material)
        .ok_or_else(|| format!("{}: no material {}", row.name, row.haft_material))?;
    let hinge_rho = densities
        .of(&row.head_material)
        .ok_or_else(|| format!("{}: no material {}", row.name, row.head_material))?;
    let mut leg = Piece::solid(
        &row.haft_material,
        leg_rho,
        Form::Rod {
            radius: leg_r,
            length: leg_len,
        },
    );
    leg.working = Some(WorkingEnd::Point {
        tip: row.tip,
        mark: Some(crate::solid::marks::MARK_PRICK),
    });
    let hinge = Piece::solid(
        &row.head_material,
        hinge_rho,
        Form::Block {
            size: DVec3::new(row.head_dims.0, row.head_dims.1, row.head_dims.2),
        },
    );
    let centre = DVec3::X * (0.5 * leg_len);
    Ok(Item::Made(Box::new(Assembly {
        parts: vec![
            Part {
                piece: leg.clone(),
                at: centre,
                turn: DQuat::IDENTITY,
            },
            Part {
                piece: leg,
                at: centre,
                turn: DQuat::IDENTITY,
            },
            Part {
                piece: hinge,
                at: DVec3::ZERO,
                turn: DQuat::IDENTITY,
            },
        ],
        bindings: Vec::new(),
        hold: row.hold_n,
    })))
}
