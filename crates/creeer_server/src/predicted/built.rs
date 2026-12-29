//! What is built near the avatar, in its prediction (ADR-0145): the members within reach, where
//! the newest snapshot has them, as fixed shapes, as the trunks are. Without them the player ran
//! through a bench here while the server's stood before it, and was drawn back out of it, or
//! held by nothing seen.

use super::nearby::{Placed, structures};
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::entity::{EntityId, Kind};
use creeer_net::snapshot::Snapshot;
use creeer_physics::world::shape::StaticShape;
use std::collections::BTreeMap;

/// How far from the avatar's centre a member may be and still count (m): its height and what it
/// runs in half a second.
const REACH: f64 = 3.5;

/// The members near `at`, as `snapshot` places what is built of `kinds`.
pub(super) fn near(
    snapshot: &Snapshot,
    kinds: &BTreeMap<EntityId, Kind>,
    at: DVec3,
) -> Vec<StaticShape> {
    let mut out = Vec::new();
    for placed in structures(snapshot, kinds) {
        members(&placed, at, &mut out);
    }
    out
}

fn members((p, q, frame, (lo, hi)): &Placed<'_>, at: DVec3, out: &mut Vec<StaticShape>) {
    let local = q.inverse() * (at - *p);
    let reach = DVec3::splat(REACH);
    if local.cmplt(*lo - reach).any() || local.cmpgt(*hi + reach).any() {
        return;
    }
    for (k, [a, b]) in frame.members.iter().enumerate() {
        let (Some(a), Some(b)) = (frame.nodes.get(*a as usize), frame.nodes.get(*b as usize))
        else {
            continue;
        };
        let (long, middle) = (*b - *a, 0.5 * (*a + *b));
        let length = long.length();
        let share = ((local - *a).dot(long) / long.length_squared().max(1e-12)).clamp(0.0, 1.0);
        if length < 1e-6 || (local - (*a + long * share)).length() > REACH {
            continue;
        }
        let along = long / length;
        let center = *p + *q * middle;
        if let Some(([hy, hz], y)) = frame.boxes.get(k).copied().flatten() {
            let y = (y - along * y.dot(along))
                .try_normalize()
                .unwrap_or_else(|| along.any_orthonormal_vector());
            let turn = DQuat::from_mat3(&DMat3::from_cols(along, y, along.cross(y)));
            out.push(StaticShape::Box {
                center,
                rotation: (*q * turn).normalize(),
                half: DVec3::new(0.5 * length, hy, hz),
            });
            continue;
        }
        // (A joint has no radius: nothing to meet.)
        let radius = frame.radii.get(k).copied().unwrap_or(frame.radius);
        if radius > 0.0 {
            out.push(StaticShape::Cylinder {
                center,
                rotation: (*q * DQuat::from_rotation_arc(DVec3::Z, along)).normalize(),
                radius,
                length,
            });
        }
    }
}
