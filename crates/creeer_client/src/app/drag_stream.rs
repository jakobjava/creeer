//! Drag-stream decisions (ADR-00XX round 1, review items 1 and 7):
//! pure seams the planet frame calls, tested headless with fake ticks.
//! Whether a held head engages a stroke is the shared sim predicate
//! replicated on the held item (`ItemLook`); whether the aim streams
//! additionally needs a solid target and tick pacing.

use creeer_math::glam::DVec3;
use creeer_net::entity::{EntityId, Kind};
use creeer_net::message::Target;

/// Whether to stream: the held head engages a drag (sim predicate,
/// replicated on the item look) aimed at a solid the server can hit.
/// Anything else keeps the ordinary strike path (never suppressed).
pub(crate) fn should_stream_drag(head_engages: bool, on_solid: bool) -> bool {
    head_engages && on_solid
}

/// The wire target of a client aim (body, point, seen tick).
pub(crate) fn net_target(t: &crate::planet_aim::Target) -> Target {
    Target {
        body: t.aimed.body,
        at: t.aimed.point,
        seen: t.aimed.seen,
    }
}

/// Whether the item in hand engages a drag stroke, from the facts
/// the connection carries: the avatar's carried load's replicated
/// engagement fact (absent look = not engaging).
pub(crate) fn carried_head_engages(c: &creeer_server::Connection) -> bool {
    carried_look(c).is_some_and(|l| l.drag_engages)
}

/// Whether that head is a point: an awl's, or a scribe's (an edge without length).
fn carried_point(c: &creeer_server::Connection) -> bool {
    carried_look(c).is_some_and(|l| l.drag_engages && l.edge.is_none_or(|e| e.length <= 0.0))
}

/// Whether its strokes are told by the work view (`work_view.rs`), not from here.
fn worked_close(c: &creeer_server::Connection) -> bool {
    carried_look(c).is_some_and(|l| l.edge.is_some())
}

/// What the avatar carries, as an item.
fn carried_look(c: &creeer_server::Connection) -> Option<&creeer_net::message::ItemLook> {
    let load = c
        .welcome
        .as_ref()
        .and_then(|w| c.kinds.get(&w.avatar))
        .and_then(|k| match k {
            Kind::Character {
                carries: Some(carried),
                ..
            } => Some(carried.load),
            _ => None,
        });
    load.and_then(|id| c.items.get(&id))
}

/// Whether this aim (on `body`) may stream: engaging head + solid.
pub(crate) fn streamable(c: &creeer_server::Connection, body: Option<EntityId>) -> bool {
    should_stream_drag(carried_head_engages(c), target_on_solid(c, body))
}

/// Whether `body` is a solid the server can work (built members and
/// containers are not drag targets; ground is not either).
pub(crate) fn target_on_solid(c: &creeer_server::Connection, body: Option<EntityId>) -> bool {
    body.and_then(|b| c.kinds.get(&b))
        .is_some_and(|k| matches!(k, Kind::Solid(_)))
}

/// What a held Use does this frame (item 3 wiring, pinned in tests):
/// stream only when engaging and pacer-due; ordinary strikes are
/// suppressed only on engaging targets (Stream and Hold alike).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeldUse {
    Stream,
    Strike,
    Hold,
}

pub(crate) fn held_use_action(
    head_engages: bool,
    on_solid: bool,
    paced_due: bool,
    swing_ready: bool,
) -> HeldUse {
    if should_stream_drag(head_engages, on_solid) {
        if paced_due {
            HeldUse::Stream
        } else {
            HeldUse::Hold
        }
    } else if swing_ready {
        HeldUse::Strike
    } else {
        HeldUse::Hold
    }
}

/// Tick pacing: at most one aim per server tick, and only when the
/// aim (body + point) changed since the last send (item 7). `seen`
/// is the aim's drawn tick (fractional, as snapshots are numbered).
pub(crate) fn drag_due(last_seen: f64, seen: f64, changed: bool) -> bool {
    changed && seen >= last_seen + 1.0
}

/// The planet frame's pacing state between rendered frames.
#[derive(Default)]
pub(crate) struct DragPacer {
    last_seen: f64,
    last_aim: Option<(Option<EntityId>, DVec3)>,
    /// This Left-Click hold began as a continuous surface stroke (or inside
    /// bench focus with a drag-engaging head): never fall back to a ballistic
    /// strike if the crosshair slips off the workpiece onto the bench or air.
    in_drag: bool,
}

impl DragPacer {
    /// Marks the current button hold as a continuous stroke so off-target
    /// drift pauses cleanly instead of firing an accidental swing strike.
    pub(crate) fn engage_drag(&mut self) {
        self.in_drag = true;
    }

    /// Whether the current button hold is a continuous stroke.
    pub(crate) fn in_drag(&self) -> bool {
        self.in_drag
    }

    /// Whether `target` may stream now; records it when it does.
    pub(crate) fn due(&mut self, target: &Target) -> bool {
        let aim = (target.body, target.at);
        let changed = self.last_aim != Some(aim);
        if drag_due(self.last_seen, target.seen, changed) {
            self.last_seen = target.seen;
            self.last_aim = Some(aim);
            true
        } else {
            false
        }
    }

    /// Forgets the last send (Use released): the next press streams fresh.
    pub(crate) fn reset(&mut self) {
        self.last_seen = f64::NEG_INFINITY;
        self.last_aim = None;
        self.in_drag = false;
    }
}

/// Begins a press of Use on the planet: when holding a drag-engaging head
/// over a workable solid (or while in bench focus), starts a continuous
/// stroke directly without firing a ballistic swing impulse; returns `true`
/// when handled so the caller skips `use_tool`'s strike path.
pub(crate) fn begin_use(
    planet: &mut crate::planet_view::PlanetView,
    camera: &creeer_render::Camera,
    pacer: &mut DragPacer,
) -> bool {
    if !planet.walking || !planet.carrying() {
        return false;
    }
    let c = &planet.session.connection;
    if !carried_head_engages(c) {
        return false;
    }
    let aimed = planet.aimed_now(camera);
    let on_solid = aimed.as_ref().is_some_and(|t| {
        !worked_close(c)
            && t.in_reach
            && t.loose.is_none()
            && t.tree.is_none()
            && target_on_solid(c, t.aimed.body)
    });
    let taps = aimed.as_ref().is_some_and(|t| t.aimed.body.is_some());
    if !on_solid && !planet.bench.is_active() {
        // On what it can work no stroke on (a built bench), a pointed tool taps once: held on, it
        // hammered away at the bench as an axe goes on chopping (ADR-0133).
        if taps && carried_point(c) {
            planet.use_tool(camera);
            pacer.reset();
            pacer.engage_drag();
            return true;
        }
        return false;
    }
    pacer.reset();
    pacer.engage_drag();
    planet.swing_held = true;
    if on_solid && let Some(t) = aimed {
        let target = net_target(&t);
        if pacer.due(&target) {
            planet.send(creeer_net::message::Command::DragAim { target, held: true });
        }
    }
    true
}

/// One frame of held Use on the planet (the planet frame's seam): stream
/// the aim (`Command::DragAim`) only for engaging heads on solids,
/// paced; once engaged in a continuous stroke (or in bench focus with an
/// engaging head), drifting off the workpiece holds quietly instead of
/// falling through to an accidental ballistic strike on the bench.
pub(crate) fn held_use(
    planet: &mut crate::planet_view::PlanetView,
    camera: &creeer_render::Camera,
    pacer: &mut DragPacer,
) {
    let aimed = planet
        .carrying()
        .then(|| planet.aimed_now(camera))
        .flatten()
        .filter(|t| t.in_reach && t.aimed.body.is_some())
        .map(|t| net_target(&t));
    let c = &planet.session.connection;
    let engages = carried_head_engages(c) && !worked_close(c);
    let on_solid = aimed.as_ref().is_some_and(|t| target_on_solid(c, t.body));
    if pacer.in_drag() || (planet.bench.is_active() && engages) {
        if engages
            && on_solid
            && let Some(target) = aimed
            && pacer.due(&target)
        {
            planet.send(creeer_net::message::Command::DragAim { target, held: true });
        }
        return;
    }
    let streamable = should_stream_drag(engages, on_solid);
    let due = streamable && aimed.as_ref().is_some_and(|t| pacer.due(t));
    let action = held_use_action(streamable, true, due, c.ready_to_swing());
    match (action, aimed) {
        (HeldUse::Stream, Some(target)) => {
            pacer.engage_drag();
            planet.send(creeer_net::message::Command::DragAim { target, held: true });
        }
        (HeldUse::Strike, _) => planet.use_tool(camera),
        _ => {}
    }
}

#[cfg(test)]
#[path = "drag_stream_tests.rs"]
mod tests;
