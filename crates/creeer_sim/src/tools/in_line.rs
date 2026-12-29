//! A blade set in the end of its haft, in line with it (a knife, a chisel; ADR-0130): the haft
//! along +x from the origin, the blade on from it, its edge along the haft or across its end as
//! the row's edge is long; or teeth along it, a file's (ADR-0151).

use super::Recipe;
use crate::items::{Assembly, Edge, Form, Item, Part, Piece, WorkingEnd};
use creeer_math::glam::{DQuat, DVec3};

pub(super) fn in_line_item(
    row: &Recipe,
    haft_rho: f64,
    head_rho: f64,
    haft_mass: f64,
) -> Result<Item, String> {
    let size = DVec3::new(row.head_dims.0, row.head_dims.1, row.head_dims.2);
    let length = row.length - size.x;
    let radius = (haft_mass / (haft_rho * std::f64::consts::PI * length.max(1e-3))).sqrt();
    if !(length > 0.05 && (0.01..=0.03).contains(&radius)) {
        return Err(format!(
            "{}: a haft {length} m long and {radius} m round is no handle a hand closes on",
            row.name
        ));
    }
    let form = Form::Rod { radius, length };
    let haft = Piece::solid(&row.haft_material, haft_rho, form);
    let mut blade = Piece::solid(&row.head_material, head_rho, Form::Block { size });
    match (row.edge, row.teeth) {
        (Some((angle, edge)), _) => {
            blade.edge = Some(Edge {
                angle: angle.to_radians(),
                length: edge,
                radius: row.tip.max(1e-5),
            });
        }
        (None, Some((kerf, pitch, length))) => {
            blade.working = Some(WorkingEnd::Toothed {
                kerf,
                pitch,
                length,
                tip: row.tip,
            });
        }
        (None, None) => {
            return Err(format!("{}: set in line without edge or teeth", row.name));
        }
    }
    let part = |piece, x| Part {
        piece,
        at: DVec3::X * x,
        turn: DQuat::IDENTITY,
    };
    Ok(Item::Made(Box::new(Assembly {
        parts: vec![part(haft, 0.5 * length), part(blade, length + 0.5 * size.x)],
        bindings: Vec::new(),
        hold: row.hold_n,
    })))
}
