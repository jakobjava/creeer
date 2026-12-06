//! Kinematic surface placement and 2-click span builder (Option 1):
//!
//! While carrying a loose part (`Inventory::placing`), the player sees a crisp, wobble-free
//! translucent preview instead of wrestling a live physics spring:
//! - **1-Click Surface Place:** sits flush on ground, timber tops, post sides, or dug hole floors.
//!   Automatically aligns square to any timber aimed at (hold `Ctrl` for free angle).
//! - **2-Click Span (`Right Click` pins Point A → `Left Click` lays to Point B):** spans beams,
//!   stringers, braces, and rafters cleanly from A to B at their real physical length.
//! - **`Scroll`** rotates in 15° steps (`Ctrl + Scroll` = 2°, `Shift + Scroll` = slide overhang),
//!   **`R`** toggles standing ↔ lying, **`Z`** flips flat ↔ on-edge.
//!
//! The instant the player clicks to place, `Command::Place` spawns the real physical body with
//! zero velocity and full Creëer physics, FEA bending, and Eurocode 5 fasteners take over.

use crate::builder_draw::{
    cross_axis, draw_preview, hit_normal, long_axis_and_len, orient_along, shape_corners, support,
    timber_hint,
};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::{EntityId, Shape as NetShape};
use creeer_net::message::PlacingView;
use creeer_render::{Camera, DebugLines, MeshId, Scene};
use creeer_server::client::Connection;
use creeer_server::world::placing::BUILDER_REACH;
use creeer_sim::reach;
use std::f64::consts::PI;

/// Crisp yaw step per scroll notch (rad: 15°).
const YAW_STEP: f64 = PI / 12.0;
/// Fine yaw step with Ctrl held (rad: 2°).
const FINE_YAW_STEP: f64 = PI / 90.0;
/// Overhang slide step per scroll notch with Shift held (m: 5 cm).
const SLIDE_STEP: f64 = 0.05;

/// Computed placement preview for the current frame.
#[derive(Clone, Debug)]
pub struct Placement {
    pub centre: DVec3,
    pub turn: DQuat,
    pub shape: NetShape,
    pub valid: bool,
    /// When in 2-click span mode: `(point_a, point_b, span_distance, part_length)`.
    pub span: Option<(DVec3, DVec3, f64, f64)>,
    /// Optional status note shown near the crosshair (e.g. span length or too far).
    pub note: Option<String>,
}

/// Client-side state for kinematic surface placement and 2-click spanning.
#[derive(Debug, Default)]
pub struct Builder {
    active_key: Option<String>,
    yaw_steps: i32,
    fine_yaw: f64,
    standing: bool,
    edge: bool,
    slide: f64,
    pub span_a: Option<DVec3>,
    pub fine: bool,
    pub shift: bool,
    pub preview: Option<Placement>,
}

impl Builder {
    /// True while a part is currently in kinematic placement carry.
    pub fn active(&self) -> bool {
        self.active_key.is_some()
    }

    /// Toggles standing upright ↔ lying flat (`R`).
    pub fn toggle_stand(&mut self) {
        self.standing = !self.standing;
        self.span_a = None;
        self.slide = 0.0;
    }

    /// Flips flat ↔ on-edge (`Z`: 90° roll about the part's length).
    pub fn toggle_edge(&mut self) {
        self.edge = !self.edge;
    }

    /// Scroll wheel: 15° yaw (default), 2° smooth yaw (`Ctrl`), or 5 cm overhang slide (`Shift`).
    pub fn wheel(&mut self, notches: f64) -> bool {
        if !self.active() {
            return false;
        }
        if self.shift {
            self.slide = (self.slide + notches * SLIDE_STEP).clamp(-1.5, 1.5);
        } else if self.fine {
            self.fine_yaw += notches * FINE_YAW_STEP;
        } else {
            #[allow(clippy::cast_possible_truncation)]
            let steps = notches.round() as i32;
            self.yaw_steps = (self.yaw_steps + steps).rem_euclid(24);
            self.fine_yaw = 0.0;
        }
        true
    }

    /// Right-click while placing: pins Point A for 2-click span, or cancels Point A if set.
    pub fn toggle_span_pin(&mut self, camera: &Camera, connection: &Connection) -> bool {
        if !self.active() {
            return false;
        }
        if self.span_a.is_some() {
            self.span_a = None;
            self.slide = 0.0;
            return true;
        }
        if let Some(hit) = connection.aim(camera.position, camera.forward(), BUILDER_REACH) {
            self.span_a = Some(hit.point);
            self.standing = false;
            self.slide = 0.0;
            return true;
        }
        false
    }

    /// Resets transient placement state (after placing or dropping).
    pub fn clear(&mut self) {
        self.active_key = None;
        self.span_a = None;
        self.slide = 0.0;
        self.preview = None;
    }

    /// Updates the placement preview each frame from `connection.inventory.placing` and `camera`.
    pub fn update(&mut self, camera: &Camera, connection: &Connection) {
        self.update_with_draft(camera, connection, None);
    }

    /// Updates the placement preview, snapping to any nearby staked 2D blueprint slot in `draft`
    /// unless `Ctrl` (`fine`) or 2-click span mode is active.
    pub fn update_with_draft(
        &mut self,
        camera: &Camera,
        connection: &Connection,
        draft: Option<&mut crate::draft_site::Drafting>,
    ) {
        let Some(placing) = connection.inventory.placing.as_ref() else {
            self.clear();
            return;
        };
        let key = format!("{}:{:.3}", placing.item.text, placing.item.mass);
        if self.active_key.as_deref() != Some(key.as_str()) {
            self.init_from(placing, camera.up(), key);
        }
        let Some(avatar) = connection.avatar() else {
            self.preview = None;
            return;
        };
        let up = avatar.position.normalize();
        let eye = reach::eye(avatar.position, up);
        let hit = connection.aim(camera.position, camera.forward(), BUILDER_REACH);
        let corners = shape_corners(&placing.shape);
        let (local_long, part_len) = long_axis_and_len(&corners);

        if self.span_a.is_none()
            && !self.fine
            && let Some(draft) = draft
            && let Some(snapped) = draft.snap_builder(
                camera,
                hit.as_ref().map(|h| h.point),
                eye,
                BUILDER_REACH,
                (local_long, part_len, self.edge, self.slide),
                &placing.shape,
                connection,
            )
        {
            self.preview = Some(snapped);
            return;
        }
        let Some(hit) = hit else {
            self.preview = None;
            return;
        };

        let placement = if let Some(a) = self.span_a {
            self.solve_span(
                a,
                hit.point,
                up,
                eye,
                &corners,
                local_long,
                part_len,
                &placing.shape,
            )
        } else {
            self.solve_surface(
                hit.point,
                hit.body,
                camera,
                connection,
                up,
                eye,
                &corners,
                local_long,
                &placing.shape,
            )
        };
        self.preview = Some(placement);
    }

    fn init_from(&mut self, placing: &PlacingView, up: DVec3, key: String) {
        self.active_key = Some(key);
        self.yaw_steps = 0;
        self.fine_yaw = 0.0;
        self.slide = 0.0;
        self.span_a = None;
        let corners = shape_corners(&placing.shape);
        let (local_long, _) = long_axis_and_len(&corners);
        let world_long = (placing.orientation * local_long).normalize();
        self.standing = world_long.dot(up).abs() > 0.707;
        let local_y = cross_axis(local_long);
        let world_y = (placing.orientation * local_y).normalize();
        self.edge = !self.standing && world_y.dot(up).abs() < 0.5;
    }

    #[allow(clippy::too_many_arguments)]
    fn solve_span(
        &self,
        a: DVec3,
        b: DVec3,
        up: DVec3,
        eye: DVec3,
        corners: &[DVec3],
        local_long: DVec3,
        part_len: f64,
        shape: &NetShape,
    ) -> Placement {
        let delta = b - a;
        let span_len = delta.length();
        let dir = if span_len > 0.05 {
            delta / span_len
        } else {
            up.any_orthonormal_vector()
        };
        let turn = orient_along(local_long, dir, up, self.edge);
        let lift = support(corners, turn, -up);
        let mid = if span_len <= part_len {
            0.5 * (a + b) + dir * self.slide
        } else {
            a + dir * (0.5 * part_len + self.slide)
        };
        let centre = mid + up * lift;
        let in_reach = (centre - eye).length() <= BUILDER_REACH - 0.05;
        let note = if !in_reach {
            Some("Too far".into())
        } else if span_len > part_len + 0.03 {
            Some(format!("Span {span_len:.2} m > {part_len:.2} m timber"))
        } else {
            Some(format!("Span {span_len:.2} m (timber {part_len:.2} m)"))
        };
        Placement {
            centre,
            turn,
            shape: shape.clone(),
            valid: in_reach,
            span: Some((a, b, span_len, part_len)),
            note,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn solve_surface(
        &self,
        point: DVec3,
        body: Option<EntityId>,
        camera: &Camera,
        connection: &Connection,
        up: DVec3,
        eye: DVec3,
        corners: &[DVec3],
        local_long: DVec3,
        shape: &NetShape,
    ) -> Placement {
        let normal = hit_normal(body, point, camera.forward(), up, connection);
        let hint = body.and_then(|id| timber_hint(id, point, up, connection));
        let base_axis = (!self.fine)
            .then(|| hint.map(|(axis, _)| axis))
            .flatten()
            .and_then(|axis| axis.cross(up).try_normalize())
            .unwrap_or_else(|| {
                (camera.right())
                    .reject_from(up)
                    .normalize_or(up.any_orthonormal_vector())
            });
        let yaw = f64::from(self.yaw_steps) * YAW_STEP + self.fine_yaw;
        let horiz = (DQuat::from_axis_angle(up, yaw) * base_axis)
            .reject_from(up)
            .normalize_or(base_axis);

        let turn = if self.standing {
            let upright = orient_along(local_long, up, horiz, self.edge);
            (DQuat::from_axis_angle(up, yaw) * upright).normalize()
        } else {
            orient_along(local_long, horiz, up, self.edge)
        };
        let (seat_point, seat_normal) = if !self.standing
            && let Some((_, Some(top_h))) = hint
        {
            (point + up * (top_h - point.dot(up)), up)
        } else if self.standing || normal.dot(up) > 0.5 {
            (point, up)
        } else {
            (point, normal)
        };
        let offset = support(corners, turn, -seat_normal);
        let slide_dir = if self.standing { DVec3::ZERO } else { horiz };
        let centre = seat_point + seat_normal * offset + slide_dir * self.slide;
        let in_reach = (centre - eye).length() <= BUILDER_REACH - 0.05;
        Placement {
            centre,
            turn,
            shape: shape.clone(),
            valid: in_reach,
            span: None,
            note: (!in_reach).then(|| "Too far".into()),
        }
    }

    /// Draws the active preview mesh and helper lines into `scene` and `lines`.
    pub fn draw(
        &self,
        scene: &mut Scene,
        lines: &mut DebugLines,
        unit_box: MeshId,
        unit_cylinder: MeshId,
        unit_sphere: MeshId,
    ) {
        if let Some(p) = &self.preview {
            draw_preview(p, scene, lines, unit_box, unit_cylinder, unit_sphere);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orient_along_seats_stringer_on_edge_and_flips_flat_with_z() {
        let half = DVec3::new(1.5, 0.075, 0.0375);
        let corners = shape_corners(&NetShape::Box(half));
        let (long, len) = long_axis_and_len(&corners);
        assert_eq!(long, DVec3::X);
        assert!((len - 3.0).abs() < 1e-12);
        let on_edge = orient_along(long, DVec3::X, DVec3::Y, false);
        assert!((support(&corners, on_edge, -DVec3::Y) - 0.075).abs() < 1e-9);
        let flat = orient_along(long, DVec3::X, DVec3::Y, true);
        assert!((support(&corners, flat, -DVec3::Y) - 0.0375).abs() < 1e-9);
    }

    #[test]
    fn span_centers_stringer_flush_across_two_banks() {
        let b = Builder::default();
        let shape = NetShape::Box(DVec3::new(1.5, 0.075, 0.0375));
        let corners = shape_corners(&shape);
        let p = b.solve_span(
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(2.3, 0.0, 0.0),
            DVec3::Y,
            DVec3::new(-0.6, 1.6, 0.0),
            &corners,
            DVec3::X,
            3.0,
            &shape,
        );
        assert!(p.valid);
        assert!((p.centre - DVec3::new(1.15, 0.075, 0.0)).length() < 1e-9);
        assert!(((p.turn * DVec3::X).dot(DVec3::X).abs() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn wheel_steps_yaw_fine_yaw_and_slide() {
        let mut b = Builder {
            active_key: Some("board".into()),
            ..Builder::default()
        };
        assert!(b.wheel(1.0));
        assert_eq!(b.yaw_steps, 1);
        b.fine = true;
        assert!(b.wheel(2.0));
        assert!((b.fine_yaw - 2.0 * FINE_YAW_STEP).abs() < 1e-12);
        b.shift = true;
        assert!(b.wheel(3.0));
        assert!((b.slide - 0.15).abs() < 1e-12);
    }
}
