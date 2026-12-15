//! Streamed-aim drag strokes (research `g3-drafting-jig` §4 step 6,
//! ADR-00XX): while Use is held with a tool engaged, the client streams
//! its aim (`Command::DragAim`); per tick the travel since the last
//! arrived aim becomes one ordinary contact through the shared
//! `emit_contact` (a saw's kerf, a pushed wedge's groove) or — for a
//! marker point — one unchanged `lay_mark_contact`. No drag law lives
//! here: `stroke_energy` prices the tick, `apply_contact` sizes the cut.
//! This transport is the reuse point for auger turns (step 7).

use super::locked_head::LockedHead;
use super::mech_saw::{Dust, Ray};
use super::*;
use creeer_math::glam::DVec3;
use creeer_net::message::Target;
use creeer_sim::items::ContactProfile;
use creeer_sim::solid::SolidCut;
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
    locked: LockedHead,
    body: EntityId,
    last_local: Option<(EntityId, DVec3)>,
    pending: Option<DVec3>,
    arrived_tick: u64,
    bite_m: f64,
    /// The entry face's inward normal (body-local) the blade engaged
    /// on: once in a kerf, a diagonal aim ray meets slot walls whose
    /// normals would turn the cut sideways, so the engaged entry
    /// normal sticks (refreshed only by a near-parallel face).
    into_local: Option<DVec3>,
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
        let engages = locked.mark_style.is_some()
            || matches!(
                locked.profile,
                ContactProfile::Toothed { .. } | ContactProfile::Wedge(_)
            );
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
        let way = (at - centre).normalize_or_zero();
        if way == DVec3::ZERO {
            return false;
        }
        let Some((solid, piece, pos, turn, hit)) = self.aim_hit(drag.body, at, way) else {
            return false;
        };
        let inv = turn.conjugate();
        let at_local = inv * (at - pos);
        // A marker point lays its mark through the unchanged path (no
        // per-tick note: the press already told the player).
        if let Some(style) = drag.locked.mark_style {
            self.lay_mark_contact(None, piece, solid, hit, style);
            drag.last_local = Some((piece, at_local));
            return true;
        }
        // The engaged entry normal (body-local): the first face met,
        // refreshed only by a near-parallel one — a blade seated in a
        // kerf keeps cutting along its entry face however the aim ray
        // grazes the slot walls (see `Drag::into_local`).
        let mut into_local = (-hit.normal).normalize_or_zero();
        if into_local == DVec3::ZERO {
            return true;
        }
        if let Some(stored) = drag.into_local
            && stored.dot(into_local) <= 0.7
        {
            into_local = stored;
        }
        drag.into_local = Some(into_local);
        let into_w = (turn * into_local).normalize_or_zero();
        if into_w == DVec3::ZERO {
            return true;
        }
        // Travel in the workpiece's frame (see `Drag::last_local`): a
        // piece switch or a first tick carries no travel.
        let travel_local = match drag.last_local {
            Some((p, prev)) if p == piece => at_local - prev,
            _ => DVec3::ZERO,
        };
        drag.last_local = Some((piece, at_local));
        let tangent_local = travel_local - into_local * travel_local.dot(into_local);
        let travel = tangent_local.length();
        if travel <= 0.0 {
            return true;
        }
        let edge_local = match drag.locked.profile {
            // A saw travels along its blade: the blade axis is the
            // stroke's own direction, so the kerf plane follows the hand.
            ContactProfile::Toothed { .. } => tangent_local / travel,
            ContactProfile::Wedge(_) => {
                let grain = solid.grain.unwrap_or(DVec3::Z);
                if self.blade_turned(by) {
                    grain
                } else {
                    grain
                        .cross(-into_local)
                        .normalize_or((-into_local).any_orthonormal_vector())
                }
            }
            _ => return true,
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
        let Some(law) = self.workpiece_law(&solid.material) else {
            return true;
        };
        let friction = self.tool_friction(&drag.locked.material, &solid.material);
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
        let head = drag.locked.material.clone();
        // The emission cast runs along the engaged entry normal from
        // the aim point itself (over the kerf mouth), so its hit is
        // the slot floor — never a grazed wall from the diagonal aim ray.
        let Some(emitted) = self.emit_contact(
            piece,
            Ray::Past {
                at_w: at,
                dir_w: into_w,
            },
            drag.locked.profile,
            &head,
            edge_w,
            energy,
            energy / travel * DT,
            Dust::Scatter,
            0.0,
        ) else {
            return true;
        };
        if let Some(entity) = drag.locked.entity {
            self.wear_head(entity, emitted.wear_m3);
        }
        if matches!(emitted.cut, SolidCut::Wedge { .. })
            && let SolidCut::Wedge { depth, .. } = emitted.cut
        {
            drag.bite_m = depth;
        }
        if emitted.count >= 2 {
            self.note(by, format!("{} pieces lie apart", emitted.count));
        }
        true
    }
}

/// Sessions by avatar (the bounded per-player state of ADR-00XX).
pub(super) type DragSessions = BTreeMap<EntityId, Drag>;
