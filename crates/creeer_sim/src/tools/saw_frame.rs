//! A closed framed toothed-tool assembly built from its recipe row (`teeth:
//! Some((kerf, pitch, blade_len))`, LAWS 4 & 7): three wooden frame bars
//! meeting at overlapped corners plus the tensioned blade strip spanning
//! between the bottom of the two uprights.
//!
//! Frame coordinates match `people.rs::in_hand`, which maps assembly
//! `(X, Y, Z)` to hand grip frame `(Z, X, Y)`:
//! - origin `(0, 0, 0)`: middle of the rear handle upright (where the hand closes);
//! - `+X`: upright / top of the bow arch (`-X`: blade teeth below the hand);
//! - `+Y`: forward from the rear upright (`0`) to the front nose cheek (`blade_len`);
//! - `+Z`: across the blade's thickness.

use super::Recipe;
use crate::items::{Assembly, Form, Item, Part, Piece, WorkingEnd};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use std::f64::consts::{FRAC_PI_2, PI};

/// Clearance from the grip axis (`x = 0`) down to the top edge of the blade (m).
const GRIP_TO_BLADE_TOP: f64 = 0.070;
/// Material overlap where the blade bottom and top stretcher seat into the uprights (m).
const BLADE_SEAT: f64 = 0.002;
const CORNER_OVERLAP: f64 = 0.010;
/// Top corner heights above the grip axis (`+X`, m): taller at the rear upright,
/// sloping gently toward the front nose cheek.
const REAR_TOP: f64 = 0.165;
const FRONT_TOP: f64 = 0.125;
/// Ratio of the slim bow arch & nose cheek radius to the thicker rear handle grip.
const BOW_RATIO: f64 = 0.42;
/// Upper bound on the rear handle grip radius (m): comfortable for a closed hand.
const MAX_GRIP_R: f64 = 0.028;

/// Builds the connected 4-part framed assembly of a toothed `row`.
pub(super) fn saw_frame_item(
    row: &Recipe,
    haft_rho: f64,
    head_rho: f64,
    haft_mass: f64,
    teeth: (f64, f64, f64),
) -> Result<Item, String> {
    let (kerf, pitch, blade_len) = teeth;
    if !(blade_len > 0.0 && blade_len.is_finite()) {
        return Err(format!(
            "{}: blade length {blade_len} m is no blade",
            row.name
        ));
    }
    let blade_h = row.head_dims.1;
    let blade_x = -GRIP_TO_BLADE_TOP - 0.5 * blade_h;
    let bot = blade_x - 0.5 * blade_h - BLADE_SEAT;
    let rear_len = REAR_TOP - bot;
    let front_len = FRONT_TOP - bot;
    let (x0, y0) = (REAR_TOP - CORNER_OVERLAP, 0.0);
    let (x1, y1) = (FRONT_TOP - CORNER_OVERLAP, blade_len);
    let (dx, dy) = (x1 - x0, y1 - y0);
    let top_len = (dx * dx + dy * dy).sqrt();
    let bow_len = front_len + top_len;
    let eff_len = rear_len + bow_len * BOW_RATIO * BOW_RATIO;
    let mut rear_r = (haft_mass / (haft_rho * PI * eff_len)).sqrt();
    let bow_r = if rear_r > MAX_GRIP_R {
        rear_r = MAX_GRIP_R;
        let rear_mass = haft_rho * PI * rear_r * rear_r * rear_len;
        let rem = haft_mass - rear_mass;
        if !(rem > 0.0 && rem.is_finite()) {
            return Err(format!("{}: frame mass cannot span the bow", row.name));
        }
        (rem / (haft_rho * PI * bow_len)).sqrt()
    } else {
        rear_r * BOW_RATIO
    };
    if !(0.01..=0.03).contains(&rear_r) {
        return Err(format!(
            "{}: a frame handle {} m round is no handle a hand closes on",
            row.name, rear_r
        ));
    }
    let bar = |radius: f64, length: f64| {
        Piece::solid(&row.haft_material, haft_rho, Form::Rod { radius, length })
    };
    let size = DVec3::new(row.head_dims.0, row.head_dims.1, row.head_dims.2);
    let mut blade = Piece::solid(&row.head_material, head_rho, Form::Block { size });
    blade.working = Some(WorkingEnd::Toothed {
        kerf,
        pitch,
        length: blade_len,
        tip: row.tip,
    });
    Ok(Item::Made(Box::new(Assembly {
        parts: vec![
            Part {
                piece: bar(rear_r, rear_len),
                at: DVec3::new(0.5 * (bot + REAR_TOP), 0.0, 0.0),
                turn: DQuat::IDENTITY,
            },
            Part {
                piece: bar(bow_r, front_len),
                at: DVec3::new(0.5 * (bot + FRONT_TOP), blade_len, 0.0),
                turn: DQuat::IDENTITY,
            },
            Part {
                piece: bar(bow_r, top_len),
                at: DVec3::new(0.5 * (x0 + x1), 0.5 * (y0 + y1), 0.0),
                turn: DQuat::from_rotation_z(det::atan2(dy, dx)),
            },
            Part {
                piece: blade,
                at: DVec3::new(blade_x, 0.5 * blade_len, 0.0),
                turn: DQuat::from_rotation_z(FRAC_PI_2),
            },
        ],
        bindings: Vec::new(),
        hold: row.hold_n,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_data::Data;

    #[test]
    fn toothed_saws_build_connected_bladed_frames() {
        let data = Data::base();
        let densities = crate::items::kit::Densities::from_data(&data).expect("densities");
        let mut seen_saws = 0usize;
        for tool in Recipe::all(&data).expect("tools") {
            let Some((_, _, blade_len)) = tool.teeth else {
                continue;
            };
            // (A file's teeth are on a bar in line with its handle, no frame.)
            if tool.in_line {
                continue;
            }
            seen_saws += 1;
            let crate::items::Item::Made(made) = tool.item(&densities).expect("item") else {
                panic!("{}: made", tool.name);
            };
            assert!(
                made.parts.len() >= 4,
                "{}: {} parts",
                tool.name,
                made.parts.len()
            );
            assert_eq!(
                made.grip_offset(),
                creeer_math::glam::DVec3::ZERO,
                "{}: grip",
                tool.name
            );
            let boxes: Vec<_> = made
                .parts
                .iter()
                .map(|p| (p.at - p.half(), p.at + p.half()))
                .collect();
            let touches =
                |a: (creeer_math::glam::DVec3, creeer_math::glam::DVec3),
                 b: (creeer_math::glam::DVec3, creeer_math::glam::DVec3)| {
                    (0..3).all(|k| a.1[k] >= b.0[k] - 1e-9 && b.1[k] >= a.0[k] - 1e-9)
                };
            let (mut visited, mut stack) = (vec![false; boxes.len()], vec![0usize]);
            visited[0] = true;
            while let Some(u) = stack.pop() {
                for v in 0..boxes.len() {
                    if !visited[v] && touches(boxes[u], boxes[v]) {
                        visited[v] = true;
                        stack.push(v);
                    }
                }
            }
            assert!(
                visited.iter().all(|&ok| ok),
                "{}: disconnected part",
                tool.name
            );
            let ext = made.parts[made.swinging().head].piece.form.extents();
            assert!(
                ext[0] >= 0.95 * blade_len,
                "{}: blade len {}",
                tool.name,
                ext[0]
            );
            assert!(ext[2] <= 0.005, "{}: blade thick {}", tool.name, ext[2]);
        }
        assert_eq!(seen_saws, 4);
    }
}
