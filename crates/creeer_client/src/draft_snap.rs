//! Blueprint slot occupancy detection, ray/point snapping, and physical hold snapping (ADR-0044).

use crate::draft_site::Drafting;
use creeer_building::draft::WorldSlot;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::Kind;
use creeer_server::client::Connection;

/// Maximum distance from a surface hit or view ray to a blueprint slot segment to snap (m).
pub const SNAP_RADIUS: f64 = 0.35;
/// Maximum distance from a held loose timber centre to a blueprint slot segment to snap (m).
pub const HOLD_SNAP_RADIUS: f64 = 0.30;

/// Snapped 3D pose returned to [`crate::builder::Builder`] or [`crate::holding::Holding`].
#[derive(Clone, Debug)]
pub struct BlueprintSnap {
    pub slot_id: (usize, usize),
    pub centre: DVec3,
    pub turn: DQuat,
    pub note: String,
}

impl Drafting {
    /// Snaps a kinematic [`crate::builder::Placement`] to the nearest unfilled blueprint slot
    /// along the view ray (or near `hit_point`), updating `self.highlighted`.
    #[allow(clippy::too_many_arguments)]
    pub fn snap_builder(
        &mut self,
        camera: &creeer_render::Camera,
        hit_point: Option<DVec3>,
        eye: DVec3,
        max_reach: f64,
        (local_long, part_len, edge, slide): (DVec3, f64, bool, f64),
        shape: &creeer_net::entity::Shape,
        connection: &Connection,
    ) -> Option<crate::builder::Placement> {
        let align = if slide > 0.02 {
            1
        } else if slide < -0.02 {
            -1
        } else {
            0
        };
        let snap = self.find_snap_ray(
            (camera.position, camera.forward()),
            hit_point,
            max_reach,
            part_len,
            connection,
            align,
        )?;
        self.highlighted = Some(snap.slot_id);
        let turn = crate::builder_draw::orient_along(
            local_long,
            snap.turn * DVec3::X,
            snap.turn * DVec3::Y,
            edge,
        );
        Some(crate::builder::Placement {
            centre: snap.centre,
            turn,
            shape: shape.clone(),
            valid: (snap.centre - eye).length() <= max_reach,
            span: None,
            note: Some(snap.note),
        })
    }

    /// Finds the nearest unfilled blueprint slot hit by a view ray (even in mid-air against sky,
    /// e.g. elevated handrails or braces) or near `hit_point`, within `max_reach`.
    pub fn find_snap_ray(
        &self,
        (ray_origin, ray_dir): (DVec3, DVec3),
        hit_point: Option<DVec3>,
        max_reach: f64,
        part_len: f64,
        connection: &Connection,
        align_mode: i32,
    ) -> Option<BlueprintSnap> {
        let staked = self.staked.as_ref().filter(|s| s.snapping)?;
        let sheet = staked
            .active_sheet
            .filter(|&i| i < self.pad.folio.sheets.len());
        let slots = self.pad.folio.world_slots(staked.origin, sheet);

        let mut best: Option<(f64, DVec3, WorldSlot)> = None;
        for s in slots {
            if slot_filled(&s, connection) {
                continue;
            }
            let (ray_t, seg_pt, d_ray) = ray_to_segment(ray_origin, ray_dir, s.start, s.end);
            let mut score = if ray_t > 0.15 && ray_t <= max_reach && d_ray <= SNAP_RADIUS {
                Some((d_ray, seg_pt))
            } else {
                None
            };
            if let Some(hp) = hit_point {
                let d_hit = point_to_seg3(hp, s.start, s.end);
                if d_hit <= SNAP_RADIUS && score.is_none_or(|(dr, _)| d_hit < dr) {
                    score = Some((d_hit, hp));
                }
            }
            if let Some((d, ref_pt)) = score
                && best.as_ref().is_none_or(|(bd, ..)| d < *bd)
            {
                best = Some((d, ref_pt, s));
            }
        }
        let (_, ref_pt, slot) = best?;
        Some(build_snap(slot, ref_pt, part_len, align_mode))
    }

    /// Softly snaps a physically held timber's target pose `(centre, turn)` when close to an
    /// unfilled blueprint slot. Returns the snapped `(centre, turn, slot_id)` if within range.
    pub fn snap_hold(
        &self,
        centre: DVec3,
        turn: DQuat,
        local_long: DVec3,
        part_len: f64,
        connection: &Connection,
    ) -> Option<(DVec3, DQuat, (usize, usize))> {
        let staked = self.staked.as_ref().filter(|s| s.snapping)?;
        let sheet = staked
            .active_sheet
            .filter(|&i| i < self.pad.folio.sheets.len());
        let world_long = (turn * local_long).normalize();
        let best = self
            .pad
            .folio
            .world_slots(staked.origin, sheet)
            .into_iter()
            .filter(|s| !slot_filled(s, connection))
            .filter_map(|s| {
                let d = point_to_seg3(centre, s.start, s.end);
                let align = world_long.dot(s.axis()).abs();
                (d <= HOLD_SNAP_RADIUS && align >= 0.88).then_some((d, s))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, s)| s)?;

        let snap = build_snap(best.clone(), centre, part_len, 0);
        let dir = if world_long.dot(best.axis()) < 0.0 {
            -best.axis()
        } else {
            best.axis()
        };
        let aligned = (DQuat::from_rotation_arc(world_long, dir) * turn).normalize();
        Some((snap.centre, aligned, snap.slot_id))
    }
}

fn build_snap(slot: WorldSlot, ref_pt: DVec3, part_len: f64, align_mode: i32) -> BlueprintSnap {
    let diff = part_len - slot.length;
    let axis = slot.axis();
    let shift = if diff.abs() <= 0.04 {
        0.0
    } else if diff > 0.0 {
        match align_mode.signum() {
            -1 => 0.5 * diff,
            1 => -0.5 * diff,
            _ => {
                let near_start =
                    (ref_pt - slot.start).length_squared() <= (ref_pt - slot.end).length_squared();
                if near_start { 0.5 * diff } else { -0.5 * diff }
            }
        }
    } else {
        0.0
    };
    let note = if diff.abs() <= 0.04 {
        format!("Blueprint snap ({:.2} m)", slot.length)
    } else if diff > 0.0 {
        format!("Blueprint snap (+{diff:.2} m overhang — saw to mark)")
    } else {
        format!(
            "Blueprint snap ({:.2} m short of {:.2} m slot)",
            -diff, slot.length
        )
    };
    BlueprintSnap {
        slot_id: (slot.sheet, slot.member),
        centre: slot.centre + axis * shift,
        turn: slot.turn,
        note,
    }
}

/// Checks whether any loose body or built structure member already occupies `slot`.
pub fn slot_filled(slot: &WorldSlot, connection: &Connection) -> bool {
    let poses = connection.poses();
    let axis = slot.axis();
    for (id, kind) in &connection.kinds {
        let Some(pose) = poses.get(id) else {
            continue;
        };
        match kind {
            Kind::Body(_, _) => {
                if (pose.position - slot.centre).length() <= 0.12 {
                    return true;
                }
            }
            Kind::Structure(frame) => {
                for (&[a, b], &r) in frame.members.iter().zip(&frame.radii) {
                    if r <= 0.0 {
                        continue;
                    }
                    let (Some(na), Some(nb)) =
                        (frame.nodes.get(a as usize), frame.nodes.get(b as usize))
                    else {
                        continue;
                    };
                    let wa = pose.position + pose.orientation * *na;
                    let wb = pose.position + pose.orientation * *nb;
                    let mid = 0.5 * (wa + wb);
                    let along = (wb - wa).try_normalize().unwrap_or(DVec3::X);
                    if along.dot(axis).abs() > 0.94
                        && point_to_seg3(mid, slot.start, slot.end) <= 0.08
                    {
                        return true;
                    }
                }
            }
            _ => {}
        }
    }
    false
}

/// Distance from `p` to the finite 3D segment `a..b`.
pub fn point_to_seg3(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let ab = b - a;
    let len2 = ab.length_squared();
    if len2 < 1e-12 {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// Closest distance between a ray `(origin, dir)` (`dir` unit) and segment `a..b`.
/// Returns `(ray_t, point_on_segment, distance)`.
fn ray_to_segment(origin: DVec3, dir: DVec3, a: DVec3, b: DVec3) -> (f64, DVec3, f64) {
    let u = dir;
    let v = b - a;
    let w = origin - a;
    let bb = v.dot(v);
    if bb < 1e-12 {
        let s = (-w.dot(u)).max(0.0);
        let p = origin + u * s;
        return (s, a, (p - a).length());
    }
    let b_dot = u.dot(v);
    let d = u.dot(w);
    let e = v.dot(w);
    let denom = bb - b_dot * b_dot;
    let (mut s, mut t) = if denom.abs() < 1e-12 {
        (0.0, (e / bb).clamp(0.0, 1.0))
    } else {
        ((b_dot * e - bb * d) / denom, (e - b_dot * d) / denom)
    };
    if s < 0.0 {
        s = 0.0;
        t = (e / bb).clamp(0.0, 1.0);
    } else if t < 0.0 {
        t = 0.0;
        s = (-d).max(0.0);
    } else if t > 1.0 {
        t = 1.0;
        s = (b_dot - d).max(0.0);
    }
    let ray_pt = origin + u * s;
    let seg_pt = a + v * t;
    (s, seg_pt, (ray_pt - seg_pt).length())
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_building::draft::Folio;
    use creeer_math::Frame64;

    #[test]
    fn build_snap_aligns_overhang_and_exact_lengths() {
        let folio = Folio::starter_footbridge();
        let slot = folio.world_slots(Frame64::IDENTITY, Some(0))[0].clone();
        // Exact 3.0 m stringer
        let exact = build_snap(slot.clone(), slot.centre, 3.0, 0);
        assert!((exact.centre - slot.centre).length() < 1e-9);
        assert!(exact.note.contains("3.00 m"));
        // Longer 3.6 m timber aimed near start: flush to start, +0.60 m overhang past end
        let over = build_snap(slot.clone(), slot.start, 3.6, 0);
        assert!((over.centre - (slot.centre + slot.axis() * 0.3)).length() < 1e-9);
        assert!(over.note.contains("+0.60 m overhang"));
    }

    #[test]
    fn ray_to_segment_hits_midair_rail() {
        let (t, pt, d) = ray_to_segment(
            DVec3::new(0.0, 1.5, 2.0),
            DVec3::NEG_Z,
            DVec3::new(-1.5, 1.5, 0.0),
            DVec3::new(1.5, 1.5, 0.0),
        );
        assert!((t - 2.0).abs() < 1e-9);
        assert!(d < 1e-9);
        assert!((pt - DVec3::new(0.0, 1.5, 0.0)).length() < 1e-9);
    }
}
