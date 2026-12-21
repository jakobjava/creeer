//! Rotary drag strokes (step 7's transport, ADR-00XX round 2): a streamed
//! aim with a rotary auger bit turns the bit about the bore axis locked at
//! touchdown. The aim circles the bore point on the workpiece; the angular
//! sweep of the aim direction about the locked axis prices the tick's
//! rotary work `tau * |delta_theta|` from the player's wrist/arm torque
//! budget, capped by the player's physical power budget (`CRANK_PEAK_POWER
//! * DT`), and the one strike handler (`work_entity_ray`) turns it into a
//! real `SolidCut::Bore` through `apply_contact` — the same sizing an
//! ordinary auger strike takes, so feed, chips, wear, binding and
//! recentering all emerge from the physics, never from a rotary mode.
//!
//! Physical basis (docs/research/g3-shafts-and-gears.md §1.1 "Brace and
//! auger / spoon bit"): a brace's crank is an offset handle at ~130–150 mm
//! from the axis; hand torque at the crank is sustained ~5–15 N·m, bursts
//! to ~25 N·m; feed per revolution is the lead screw's pitch, metered by
//! turns; boring green softwood prices at the pack's own `u_bore`
//! (spruce/pine/birch green 12–21 MJ/m³). The torque budget here is the
//! arm's force over the held assembly's real crank/handle lever — its own
//! matter's farthest reach perpendicular to the bore axis — capped by the
//! human cranking peak power (180 W) times the tick.

use super::contact_work::{WorkLay, WorkRay};
use super::drag::Drag;
use super::*;
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::items::ContactProfile;

/// The least angular sweep of the aim about the locked bore axis that
/// prices any work (rad, about 1°): a deliberate turn of a hand crank
/// clears it; sub-degree hand twitch turns the bit nothing, as a kerf
/// seats only past half a tooth of travel (`drag.rs kerf_seat_travel`).
const MIN_SWEEP_RAD: f64 = 0.02;

/// The aim sits within this of the bore axis (m): straight down the hole,
/// its direction about the axis is undefined and prices nothing.
const ON_AXIS_M: f64 = 1e-6;

impl ServerWorld {
    /// One streamed aim tick of a rotary auger session (called from
    /// `drag.rs drag_tick` in place of the travel stroke): whether the
    /// session stays engaged. `hit` is this aim's contact raycast hit on
    /// `piece` in the solid's frame `(pos, turn)`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn rotary_drag_tick(
        &mut self,
        by: EntityId,
        drag: &mut Drag,
        at: DVec3,
        piece: EntityId,
        pos: DVec3,
        turn: DQuat,
        hit: &creeer_sim::solid::SolidHit,
    ) -> bool {
        if self.building.built.contains_key(&drag.body) {
            return false;
        }
        let ContactProfile::Auger { radius, .. } = drag.locked.profile else {
            return true;
        };
        let inv = turn.conjugate();
        // Touchdown (or a piece switch, like travel): lock the bore point
        // and the surface/bore axis into the material from this contact
        // raycast, and take this aim as the sweep's baseline.
        let relock = drag
            .bore_local
            .as_ref()
            .is_none_or(|(p, _, _)| *p != piece);
        if relock {
            // The contact raycast's hit is already in the solid's local
            // frame (`resolve.rs`: local components), point and normal
            // alike.
            let into = (-hit.normal).normalize_or_zero();
            if into == DVec3::ZERO {
                return true;
            }
            drag.bore_local = Some((piece, hit.point, into));
            let Some((_, point_local, axis_local)) = drag.bore_local.as_ref().copied() else {
                return true;
            };
            if let Some(u) = rotary_u_local(inv, at, pos, &point_local, &axis_local) {
                drag.sweep_base = Some((piece, u));
            }
            return true;
        }
        let Some((_, point_local, axis_local)) = drag.bore_local.as_ref().copied() else {
            return true;
        };
        let axis_local = axis_local.normalize_or_zero();
        if axis_local == DVec3::ZERO {
            return true;
        }
        let Some(u_cur) = rotary_u_local(inv, at, pos, &point_local, &axis_local) else {
            return true;
        };
        // No baseline yet (the touchdown aim sat on the axis), or a piece
        // switch re-locked above: this aim becomes it, pricing nothing.
        let fresh_base = drag
            .sweep_base
            .as_ref()
            .is_none_or(|(p, _)| *p != piece);
        if fresh_base {
            drag.sweep_base = Some((piece, u_cur));
            return true;
        }
        let Some((_base_piece, base_u)) = drag.sweep_base else {
            return true;
        };
        // The tangential angular sweep of the aim about the locked bore
        // axis (cross-dot angle of consecutive aim directions, both square
        // to the axis): zero when the aim does not rotate.
        let cross = base_u.cross(u_cur);
        let sweep = det::atan2(cross.length(), base_u.dot(u_cur).clamp(-1.0, 1.0));
        drag.sweep_base = Some((piece, u_cur));
        if sweep < MIN_SWEEP_RAD || !sweep.is_finite() {
            return true;
        }
        // The player's wrist/arm torque budget: the arm's force over the
        // held assembly's real crank/handle lever — its own matter's
        // farthest reach perpendicular to the bore axis (the same read
        // `hands.rs` takes of a held load's shapes).
        let axis_w = (turn * axis_local).normalize_or_zero();
        if axis_w == DVec3::ZERO {
            return true;
        }
        let bore_w = pos + turn * point_local;
        let lever = self.crank_lever(drag.locked.entity, bore_w, axis_w);
        if lever <= 0.0 {
            return true;
        }
        let tau = creeer_sim::carry::STRENGTH * lever;
        let energy = (tau * sweep).min(creeer_sim::mech_world::CRANK_PEAK_POWER * DT);
        if energy <= 0.0 || !energy.is_finite() {
            return true;
        }
        // The handler cast runs from the bore mouth itself along the locked
        // axis, so its hit is the hole's floor — never a grazed wall from a
        // circling aim ray. `by: None` (machine-like): a drag tells pieces
        // apart itself, never a per-tick seen note. Wear is charged by the
        // handler on the locked head, as for every contact.
        let impulse = tau * DT / radius.max(1e-9);
        let done = match self.work_entity_ray(
            None,
            drag.body,
            bore_w,
            axis_w,
            energy,
            impulse,
            &drag.locked,
            WorkRay::Past,
            None,
            WorkLay::Scatter,
        ) {
            Some(d) if d.removed_m3 > 0.0 => d,
            _ => return true,
        };
        if done.pieces == 1 && done.recenter_shift != DVec3::ZERO {
            let s = done.recenter_shift;
            if let Some((p, ref mut o, _)) = drag.bore_local
                && p == piece
            {
                *o -= s;
            }
        }
        if done.pieces >= 2 {
            self.note(by, format!("{} pieces lie apart", done.pieces));
        }
        true
    }

    /// The held assembly's real crank/handle lever about the bore axis at
    /// `bore_w` along unit `axis` (m): the farthest its own matter reaches
    /// perpendicular to the axis — a brace's offset handle, a haft's grip
    /// radius, a head block's width, whichever is farthest. Zero where the
    /// held body is gone.
    fn crank_lever(
        &self,
        entity: Option<creeer_net::entity::EntityId>,
        bore_w: DVec3,
        axis: DVec3,
    ) -> f64 {
        let Some(entity) = entity else {
            return 0.0;
        };
        let Some(idx) = self.index(entity) else {
            return 0.0;
        };
        let b = &self.world.bodies[idx];
        let mut lever: f64 = 0.0;
        for (node, shape) in &b.shapes {
            let centre = b.structure.position[*node];
            let turn = b.structure.orientation[*node];
            let off = centre - bore_w;
            let perp = off - axis * off.dot(axis);
            let radial = perp.normalize_or_zero();
            let reach = if radial == DVec3::ZERO {
                let e = axis.any_orthonormal_vector();
                shape.extent(turn, e).max(shape.extent(turn, axis.cross(e)))
            } else {
                perp.length() + shape.extent(turn, radial)
            };
            lever = lever.max(reach);
        }
        lever
    }
}

/// The aim direction square to the bore axis, in the workpiece's frame
/// (body-local unit, or `None` when the aim sits on the axis): the sweep
/// is judged in the workpiece's frame, never skewed by the work's own
/// settling motion, exactly as travel is (`drag.rs`).
fn rotary_u_local(inv: DQuat, at: DVec3, pos: DVec3, point_local: &DVec3, axis_local: &DVec3) -> Option<DVec3> {
    let at_local = inv * (at - pos);
    let off = at_local - *point_local;
    let perp = off - axis_local * off.dot(*axis_local);
    if perp.length() <= ON_AXIS_M {
        return None;
    }
    Some(perp.normalize())
}
