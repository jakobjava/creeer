//! Foliage hung on a born branch solid (`solid_view`'s sibling, split for the
//! 400-line rule): clusters posed with the branch body, in the branch's own
//! tree's leaf material.

use crate::physics_sandbox::PhysicsSnapshot;
use crate::tree_draw::{Foliage, Mass, lod_for_distance};
use creeer_math::glam::{DQuat, DVec3};

/// Hangs two foliage clusters on a born branch solid: at 55% and 80% of its pith arc,
/// sized by the branch left beyond the point (the standing crown's hang law), posed
/// with the branch body so the leaves move with the wood they grew on.
#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_branch_foliage(
    out: &mut PhysicsSnapshot,
    pose_pos: DVec3,
    pose_turn: DQuat,
    pith_local: &[DVec3],
    seed: u64,
    species_idx: u16,
    variation: f32,
    mass: Mass,
    eye: DVec3,
) {
    if pith_local.len() < 2 {
        return;
    }
    let arc: Vec<f64> = {
        let mut acc = vec![0.0];
        for w in pith_local.windows(2) {
            acc.push(acc.last().copied().unwrap_or(0.0) + (w[1] - w[0]).length());
        }
        acc
    };
    let total = acc_total(&arc);
    if total <= 0.0 {
        return;
    }
    for frac in [0.55, 0.8] {
        let target = frac * total;
        let mut point = *pith_local.last().expect("pith");
        let mut tangent = pith_local[1] - pith_local[0];
        for (i, w) in pith_local.windows(2).enumerate() {
            let seg = (w[1] - w[0]).length();
            if target <= arc[i] + seg {
                let t = if seg > 0.0 {
                    ((target - arc[i]) / seg).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                point = w[0].lerp(w[1], t);
                tangent = w[1] - w[0];
                break;
            }
        }
        let centre = pose_pos + pose_turn * point;
        let up = centre.normalize();
        let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
        let tangent_world = pose_turn * tangent;
        let yaw = creeer_math::det::atan2(tangent_world.dot(east), tangent_world.dot(north));
        let turn = DQuat::from_rotation_arc(DVec3::Y, up) * DQuat::from_rotation_y(yaw);
        let left = total * (1.0 - frac);
        out.foliage.push(Foliage {
            centre,
            turn,
            half: DVec3::new(0.50 * left, 0.38 * left, 0.46 * left).max(DVec3::splat(0.26)),
            mass,
            species: species_idx,
            lod: lod_for_distance((centre - eye).length()),
            seed,
            variation,
        });
    }
}

fn acc_total(arc: &[f64]) -> f64 {
    arc.last().copied().unwrap_or(0.0)
}


#[cfg(test)]
#[path = "solid_foliage_tests.rs"]
mod tests;
