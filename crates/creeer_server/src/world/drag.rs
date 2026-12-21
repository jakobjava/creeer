//! Streamed-aim drag strokes (research `g3-drafting-jig` §4 step 6,
//! ADR-00XX): while Use is held with a tool engaged, the client streams
//! its aim (`Command::DragAim`); per tick the travel since the last
//! arrived aim becomes one ordinary contact through the one strike
//! handler (`work_entity_ray`, GS-5: a saw's kerf, a pushed wedge's
//! groove) or — for a marker point — one unchanged `lay_mark_contact`.
//! No drag law lives here: `stroke_energy` prices the tick,
//! `apply_contact` sizes the cut. This transport is the reuse point
//! for auger turns (step 7).

use super::contact_work::{WorkLay, WorkRay};
use super::locked_head::LockedHead;
use super::*;
#[path = "drag_wedge.rs"]
mod drag_wedge;
use creeer_math::glam::DVec3;
use creeer_net::message::Target;
use creeer_sim::items::ContactProfile;
use std::collections::BTreeMap;

/// Ticks a drag stream may fall silent before its session ends
/// (30 ticks = 0.5 s at 60 Hz): a dropped stream ends cleanly and the
/// next aim opens a fresh session at zero travel.
pub(super) const DRAG_WINDOW_TICKS: u64 = 30;

/// One player's engaged drag: the head locked at engagement, the aimed
/// body, the last aim processed in the workpiece's frame (travel
/// origin — the blade moves relative to the work, so travel is judged
/// there, never skewed by the work's own settling motion), the aim
/// that arrived since (emitted at most once a tick) and the last wedge
/// bite (m) a stroke sized, for the next tick's resistance.
#[derive(Clone, Debug)]
pub(super) struct Drag {
    pub(super) locked: LockedHead,
    pub(super) body: EntityId,
    last_local: Option<(EntityId, DVec3)>,
    pending: Option<DVec3>,
    arrived_tick: u64,
    bite_m: f64,
    /// The entry face's inward normal (body-local, keyed by piece)
    /// the blade engaged on: once in a kerf, a diagonal aim ray meets
    /// slot walls whose normals would turn the cut sideways, so the
    /// engaged entry normal sticks (refreshed only by a near-parallel
    /// face on the same piece; a piece switch resets it, like travel).
    pub(super) into_local: Option<(EntityId, DVec3)>,
    /// Where a toothed blade first touched down on `piece` (body-local)
    /// before seating a kerf line: filters sub-millimetre jitter.
    touch_local: Option<(EntityId, DVec3)>,
    /// Seated kerf line on `piece` (body-local `(origin, unit_axis)`):
    /// once a rigid toothed blade enters wood, the kerf walls physically
    /// guide reciprocation along this plane until the blade is lifted.
    kerf_local: Option<(EntityId, DVec3, DVec3)>,
    /// Rotary bore lock on `piece` (body-local `(point, axis into the
    /// material)`), locked at touchdown (`drag_rotary.rs`): the bit turns
    /// about this axis, shifted by `-recenter_shift` after each cut like
    /// the kerf tracking above.
    pub(super) bore_local: Option<(EntityId, DVec3, DVec3)>,
    /// The last aim's direction square to the locked bore axis, in the
    /// workpiece's frame (`drag_rotary.rs`): the sweep's baseline, keyed
    /// by piece like travel.
    pub(super) sweep_base: Option<(EntityId, DVec3)>,
}

/// Cosine of the entry-face cone (45°, `√2/2`): a fresh face whose
/// inward normal lies within 45° of the engaged entry normal is the
/// same face (the slot floor sits at 0°, its walls at 90° — 45° is
/// the geometric midpoint, so a grazing wall never replaces the
/// entry face and a genuinely new face, past a corner, does).
const ENTRY_FACE_COS: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Minimum tangential draw (m) before teeth seat a kerf plane: a fraction
/// of the blade's tooth pitch so sub-millimetre hand twitch never seats a
/// stray kerf, while any deliberate draw of half a tooth seats cleanly.
fn kerf_seat_travel(pitch: f64) -> f64 {
    if pitch.is_finite() && pitch > 0.0 {
        (0.45 * pitch).clamp(0.003, 0.0038)
    } else {
        0.0035
    }
}

impl ServerWorld {
    /// A streamed aim arrives (or the stream ends, `held: false`):
    /// refreshes the player's drag session, locking the head in hand
    /// now. A non-finite aim is refused whole (never stored); a tool
    /// swap, an aim off every body, or empty hands ends the engagement
    /// (a swapped tool opens a fresh session at zero travel).
    pub(super) fn drag_aim(
        &mut self,
        by: EntityId,
        target: &Target,
        held: bool,
    ) -> Result<(), String> {
        if !held {
            self.drag_sessions.remove(&by);
            return Ok(());
        }
        if !target.at.is_finite() || !target.seen.is_finite() {
            return Err("a point that is not finite".into());
        }
        let Some(body) = target.body else {
            self.drag_sessions.remove(&by);
            return Ok(());
        };
        let Some(locked) = self.lock_head(by) else {
            self.drag_sessions.remove(&by);
            return Ok(());
        };
        let engages = creeer_sim::items::engages_drag(&locked.profile, locked.mark_style);
        if !engages {
            self.drag_sessions.remove(&by);
            return Ok(());
        }
        let swapped = self
            .drag_sessions
            .get(&by)
            .is_none_or(|d| d.locked.entity != locked.entity || d.body != body);
        if swapped {
            self.drag_sessions.insert(
                by,
                Drag {
                    locked,
                    body,
                    last_local: None,
                    pending: Some(target.at),
                    arrived_tick: self.tick,
                    bite_m: 0.0,
                    into_local: None,
                    touch_local: None,
                    kerf_local: None,
                    bore_local: None,
                    sweep_base: None,
                },
            );
        } else if let Some(d) = self.drag_sessions.get_mut(&by) {
            d.pending = Some(target.at);
            d.arrived_tick = self.tick;
        }
        Ok(())
    }

    /// One tick of every live session: a stale stream (no aim inside
    /// the window) has already ended; each fresh aim emits at most one
    /// contact. Called from the step beside the other contact sources.
    pub(super) fn drag_strokes(&mut self) {
        let players: Vec<EntityId> = self.drag_sessions.keys().copied().collect();
        for by in players {
            let Some(mut drag) = self.drag_sessions.remove(&by) else {
                continue;
            };
            if self.tick.saturating_sub(drag.arrived_tick) > DRAG_WINDOW_TICKS {
                continue;
            }
            let Some(at) = drag.pending.take() else {
                self.drag_sessions.insert(by, drag);
                continue;
            };
            if self.drag_tick(by, &mut drag, at) {
                self.drag_sessions.insert(by, drag);
            }
        }
    }

    /// The stroke of one arrived aim `at` (world): whether the session
    /// stays engaged. The aim must still be in reach, with the locked
    /// tool still in hand, on a surface `aim_hit` resolves — judged
    /// exactly as a strike's blow is, or the session ends.
    fn drag_tick(&mut self, by: EntityId, drag: &mut Drag, at: DVec3) -> bool {
        if self.carried(by) != drag.locked.entity {
            return false;
        }
        let Some(idx) = self.index(by) else {
            return false;
        };
        let centre = self.world.bodies[idx].structure.position[0];
        let up = character::plumb(&self.world, centre);
        if !creeer_sim::reach::within(centre, up, at) {
            return false;
        }
        // Cast from the player's actual viewpoint (overhead bench stance when
        // focused on a work surface, otherwise standing eyes — never body
        // pelvis `centre`, which sits below a waist-high bench top and shoots
        // horizontally/upward into the side or underside of the blank).
        let view_from = self.solids.stances.get(&by).map_or_else(
            || creeer_sim::reach::eye(centre, up),
            |(_, top)| top.view_from(0.0, centre).0,
        );
        let way = (at - view_from).normalize_or_zero();
        if way == DVec3::ZERO {
            return false;
        }
        let Some((solid, piece, pos, turn, hit)) = self.aim_hit(drag.body, at, way) else {
            return false;
        };
        let inv = turn.conjugate();
        let at_local = inv * (at - pos);
        // A marker point lays its mark through the unchanged path (no
        // per-tick note: the press already told the player). A fresh
        // session (or a piece switch) starts with a dot, never a
        // connector from the previous stroke's end (item 4).
        if let Some(style) = drag.locked.mark_style {
            let fresh = drag.last_local.is_none_or(|(p, _)| p != piece);
            self.lay_mark_contact(None, piece, solid, hit, style, fresh);
            drag.last_local = Some((piece, at_local));
            return true;
        }
        // A rotary auger bit turns about the bore axis locked at
        // touchdown: the circling aim's sweep prices the tick's rotary
        // work through the one strike handler (`drag_rotary.rs`); an
        // ordinary strike with the same head is untouched.
        if matches!(drag.locked.profile, ContactProfile::Auger { .. }) {
            return self.rotary_drag_tick(by, drag, at, piece, pos, turn, &hit);
        }
        // The engaged entry normal (body-local): the first face met,
        // refreshed only by a near-parallel one — a blade seated in a
        // kerf keeps cutting along its entry face however the aim ray
        // grazes the slot walls (see `Drag::into_local`).
        let mut into_local = match drag.locked.profile {
            ContactProfile::Wedge(w) => {
                let reach = (0.15 * w.length).clamp(0.005, 0.010);
                drag_wedge::wedge_inward_normal(&solid, &hit, reach)
            }
            _ => (-hit.normal).normalize_or_zero(),
        };
        if into_local == DVec3::ZERO {
            return true;
        }
        if let Some((stored_piece, stored)) = drag.into_local
            && stored_piece == piece
            && stored.dot(into_local) <= ENTRY_FACE_COS
        {
            into_local = stored;
        }
        drag.into_local = Some((piece, into_local));
        let into_w = (turn * into_local).normalize_or_zero();
        if into_w == DVec3::ZERO {
            return true;
        }
        // Travel and blade plane in the workpiece's frame: a toothed blade
        // seats a physical kerf line once tangential motion clears `KERF_INIT_M`
        // and reciprocates along that kerf plane until lifted (kerf walls resist
        // lateral wobble instead of carving stray diagonal planes); a pushed
        // wedge follows the hand's tangent step directly.
        let prev_local = drag.last_local.filter(|(p, _)| *p == piece).map(|(_, q)| q);
        let (travel, edge_local, work_at) = match drag.locked.profile {
            ContactProfile::Toothed { pitch, .. } => {
                if let Some((kp, origin, axis)) = drag.kerf_local.filter(|(p, _, _)| *p == piece) {
                    let axis = (axis - into_local * axis.dot(into_local)).normalize_or(axis);
                    drag.kerf_local = Some((kp, origin, axis));
                    let cur_s = (at_local - origin).dot(axis);
                    let prev_s = prev_local.map_or(cur_s, |p| (p - origin).dot(axis));
                    drag.last_local = Some((piece, at_local));
                    let step = (cur_s - prev_s).abs();
                    if step <= 1e-4 {
                        return true;
                    }
                    let seated_local = origin + axis * cur_s;
                    (step, axis, pos + turn * seated_local)
                } else {
                    let origin = match drag.touch_local {
                        Some((p, o)) if p == piece => o,
                        _ => {
                            drag.touch_local = Some((piece, at_local));
                            drag.last_local = Some((piece, at_local));
                            return true;
                        }
                    };
                    let disp = at_local - origin;
                    let tan = disp - into_local * disp.dot(into_local);
                    let len = tan.length();
                    if len < kerf_seat_travel(pitch) {
                        return true;
                    }
                    let axis = tan / len;
                    drag.kerf_local = Some((piece, origin, axis));
                    drag.last_local = Some((piece, at_local));
                    (len, axis, pos + turn * (origin + axis * len))
                }
            }
            ContactProfile::Wedge(_) => {
                let travel_local = prev_local.map_or(DVec3::ZERO, |p| at_local - p);
                drag.last_local = Some((piece, at_local));
                let tangent_local = travel_local - into_local * travel_local.dot(into_local);
                let travel = tangent_local.length();
                if travel <= 0.0 {
                    return true;
                }
                (travel, tangent_local / travel, at)
            }
            _ => {
                drag.last_local = Some((piece, at_local));
                return true;
            }
        };
        let edge_w = turn * edge_local;
        let Some((lo, hi)) = solid.bounds() else {
            return true;
        };
        let span = |dir: DVec3| {
            (hi - lo).x * dir.x.abs() + (hi - lo).y * dir.y.abs() + (hi - lo).z * dir.z.abs()
        };
        let engaged = match drag.locked.profile {
            // Kerf depth at the hit: entry side minus hit, along `into`.
            ContactProfile::Toothed { .. } => {
                let out_local = -into_local;
                let top = (0..8)
                    .map(|c| {
                        DVec3::new(
                            if c & 1 == 0 { lo.x } else { hi.x },
                            if c & 2 == 0 { lo.y } else { hi.y },
                            if c & 4 == 0 { lo.z } else { hi.z },
                        )
                        .dot(out_local)
                    })
                    .fold(f64::NEG_INFINITY, f64::max);
                (top - hit.point.dot(out_local)).max(0.0)
            }
            // A wedge's bite: the last groove it sized, floored at this
            // tick's travel so a first press bites.
            ContactProfile::Wedge(_) => drag.bite_m.max(travel),
            _ => 0.0,
        };
        let Some(law) = self.workpiece_law_solid(&solid) else {
            return true;
        };
        let friction = self.tool_friction_solid(&drag.locked.material, &solid);
        let energy = creeer_sim::solid::work::stroke_energy(
            &law,
            drag.locked.profile,
            friction,
            engaged,
            span(edge_local),
            travel,
            creeer_sim::carry::STRENGTH,
        );
        if energy <= 0.0 {
            return true;
        }
        // Built FEA members never engage a stream: the GS-5 handler
        // would work their part solid, but marks/drags on built members
        // stay deferred (ADR-0089) — the stream ends, strikes still land.
        if self.building.built.contains_key(&drag.body) {
            return false;
        }
        // The handler cast runs along the engaged entry normal from
        // the aim point itself (over the kerf mouth), so its hit is
        // the slot floor — never a grazed wall from the diagonal aim
        // ray. `by: None` (machine-like): a drag tells pieces apart
        // itself, never a per-tick seen note. Wear is charged by the
        // handler on the locked head, as for every contact.
        let done = match self.work_entity_ray(
            None,
            drag.body,
            work_at,
            into_w,
            energy,
            energy / travel * DT,
            &drag.locked,
            WorkRay::Past,
            Some(edge_w),
            WorkLay::Scatter,
        ) {
            Some(d) if d.removed_m3 > 0.0 => d,
            _ => return true,
        };
        if done.pieces == 1 && done.recenter_shift != DVec3::ZERO {
            let s = done.recenter_shift;
            if let Some((p, ref mut o, _)) = drag.kerf_local
                && p == piece
            {
                *o -= s;
            }
            if let Some((p, ref mut t)) = drag.touch_local
                && p == piece
            {
                *t -= s;
            }
            if let Some((p, ref mut l)) = drag.last_local
                && p == piece
            {
                *l -= s;
            }
        }
        if done.wedge_depth_m > 0.0 {
            drag.bite_m = done.wedge_depth_m;
        }
        if done.pieces >= 2 {
            self.note(by, format!("{} pieces lie apart", done.pieces));
        }
        true
    }
}

/// Sessions by avatar (the bounded per-player state of ADR-00XX).
pub(super) type DragSessions = BTreeMap<EntityId, Drag>;

#[cfg(test)]
#[path = "lumber_rip_tests.rs"]
mod timber_rip_tests;
