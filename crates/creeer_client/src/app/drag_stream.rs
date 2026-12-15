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
        .is_some_and(|l| l.drag_engages)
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
}

impl DragPacer {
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
    }
}

/// One frame of held Use on the planet (the planet frame's seam): stream
/// the aim (`Command::DragAim`) only for engaging heads on solids,
/// paced; otherwise the ordinary strike path, never suppressed. The
/// caller gates on swing-held, left-held and the wheel being closed.
pub(crate) fn held_use(
    planet: &mut crate::planet_view::PlanetView,
    camera: &creeer_render::Camera,
    pacer: &mut DragPacer,
) {
    let aimed = planet
        .carrying()
        .then(|| planet.aimed_now(camera))
        .flatten()
        .filter(|t| t.aimed.body.is_some())
        .map(|t| net_target(&t));
    let c = &planet.session.connection;
    let streamable = aimed.as_ref().is_some_and(|t| streamable(c, t.body));
    let due = streamable && aimed.as_ref().is_some_and(|t| pacer.due(t));
    let action = held_use_action(streamable, true, due, c.ready_to_swing());
    match (action, aimed) {
        (HeldUse::Stream, Some(target)) => {
            planet.send(creeer_net::message::Command::DragAim { target, held: true })
        }
        (HeldUse::Strike, _) => planet.use_tool(camera),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{drag_due, should_stream_drag};

    #[test]
    fn only_engaging_heads_on_solids_stream() {
        // Blunt/auger heads never suppress ordinary strikes (item 1).
        assert!(!should_stream_drag(false, true), "blunt head: no stream");
        assert!(
            should_stream_drag(true, true),
            "saw/wedge/scribe on a solid"
        );
        assert!(
            !should_stream_drag(true, false),
            "built member/container/ground: ordinary strike path"
        );
        assert!(!should_stream_drag(false, false));
    }

    #[test]
    fn pacing_sends_at_most_one_aim_per_server_tick_on_change() {
        // Item 7: many rendered frames in one server tick → ≤1 aim.
        assert!(drag_due(9.0, 10.0, true), "first aim of a new tick goes");
        assert!(!drag_due(10.0, 10.4, true), "same tick again: held back");
        assert!(!drag_due(9.0, 10.0, false), "unchanged aim: held back");
        assert!(drag_due(10.0, 11.0, true), "next tick, changed aim goes");
        assert!(
            !drag_due(11.0, 10.0, true),
            "stale seen never goes backwards"
        );
    }
}

#[cfg(test)]
mod wiring_tests {
    use super::{DragPacer, HeldUse, carried_head_engages, held_use_action, target_on_solid};
    use creeer_math::glam::DVec3;
    use creeer_net::entity::{Carried, EntityId, Frame, Kind, Look, Matter, Shape};
    use creeer_net::message::Target;

    fn target(body: Option<EntityId>) -> Target {
        Target {
            body,
            at: DVec3::new(1.0, 2.0, 3.0),
            seen: 10.0,
        }
    }

    #[test]
    fn held_use_streams_only_when_engaging_and_due() {
        // Engagement suppresses the ordinary repeat (Stream/Hold);
        // anything non-engaging falls through to Strike when ready.
        assert_eq!(held_use_action(true, true, true, true), HeldUse::Stream);
        assert_eq!(held_use_action(true, true, false, true), HeldUse::Hold);
        assert_eq!(held_use_action(false, true, true, true), HeldUse::Strike);
        assert_eq!(held_use_action(true, false, true, true), HeldUse::Strike);
        assert_eq!(held_use_action(false, false, false, false), HeldUse::Hold);
    }

    #[test]
    fn pacer_transitions_across_ticks_and_reset() {
        let mut p = DragPacer::default();
        let t = target(Some(EntityId(3)));
        assert!(p.due(&t), "first aim of a tick goes");
        assert!(!p.due(&t), "same tick, same aim: held");
        let mut later = t;
        later.seen = 11.0;
        assert!(!p.due(&later), "next tick but unchanged aim: held");
        let mut moved = later;
        moved.at = DVec3::new(1.5, 2.0, 3.0);
        assert!(p.due(&moved), "next tick, moved aim goes");
        p.reset();
        assert!(p.due(&moved), "after release reset it streams fresh");
    }

    #[test]
    fn wiring_reads_the_replicated_facts() {
        let mut view = crate::planet_view::PlanetView::singleplayer(true).expect("a game");
        let c = &mut view.session.connection;
        let avatar = EntityId(42);
        c.welcome = Some(creeer_server::client::Welcome {
            client: 1,
            avatar,
            planet: "home".into(),
        });
        let load = EntityId(900);
        let look = |drag_engages: bool| creeer_net::message::ItemLook {
            word: "tool".into(),
            parts: Vec::new(),
            mass: 1.0,
            grip: None,
            swing: None,
            drag_engages,
        };
        let character = |carries: Option<Carried>| Kind::Character {
            player: "ada".into(),
            look: Look {
                colour: 0,
                skin: 0,
                hair: 0,
                outfit: Vec::new(),
            },
            fallen: false,
            carries,
        };
        c.kinds.insert(avatar, character(None));
        assert!(!carried_head_engages(c), "empty hands engage nothing");
        c.kinds.insert(
            avatar,
            character(Some(Carried {
                load,
                grip: DVec3::ZERO,
                one_hand: true,
            })),
        );
        assert!(!carried_head_engages(c), "no look yet: not engaging");
        c.items.insert(load, look(false));
        assert!(!carried_head_engages(c), "blunt head look: not engaging");
        c.items.insert(load, look(true));
        assert!(carried_head_engages(c), "saw look: engaging");
        // Solid gate: only Kind::Solid targets stream.
        let solid_body = EntityId(901);
        assert!(
            !target_on_solid(c, Some(solid_body)),
            "unknown kind: not solid"
        );
        c.kinds.insert(
            solid_body,
            Kind::Solid(creeer_net::entity::SolidEntity {
                spec: Vec::new(),
                revision: 1,
                matter: creeer_net::entity::Matter {
                    mass: 1.0,
                    friction: 0.5,
                    restitution: 0.1,
                    surface: [1e9, 0.3, 0.002],
                    predicted: false,
                    colour: None,
                },
                foliage_seed: None,
                pieces: Vec::new(),
            }),
        );
        assert!(target_on_solid(c, Some(solid_body)), "solid kind streams");
        // Built structures and rigid bodies are struck, never streamed to.
        let structure_body = EntityId(902);
        c.kinds.insert(
            structure_body,
            Kind::Structure(Frame {
                nodes: vec![DVec3::ZERO, DVec3::X],
                members: vec![[0, 1]],
                radius: 0.05,
                radii: vec![0.05],
                boxes: vec![None],
            }),
        );
        assert!(
            !target_on_solid(c, Some(structure_body)),
            "structure kind never engages a stream"
        );
        let rigid_body = EntityId(903);
        c.kinds.insert(
            rigid_body,
            Kind::Body(
                Shape::Box(DVec3::splat(0.5)),
                Matter {
                    mass: 1.0,
                    friction: 0.5,
                    restitution: 0.1,
                    surface: [1e9, 0.3, 0.002],
                    predicted: false,
                    colour: None,
                },
            ),
        );
        assert!(
            !target_on_solid(c, Some(rigid_body)),
            "rigid body kind never engages a stream"
        );
        assert!(!target_on_solid(c, None), "ground never streams");
    }
}

#[cfg(test)]
mod fly_drain_tests {
    /// Round 3 item 2: a mech stop queued while flying drains without
    /// first walking (the fly branch's own drain, restored from g3).
    #[test]
    fn a_mech_stop_queued_while_flying_drains_without_walking() {
        let mut view = crate::planet_view::PlanetView::singleplayer(true).expect("a game");
        view.mech.queue.push(creeer_net::message::Command::Mech(
            creeer_net::message::MechCommand::ToggleBrake(3),
        ));
        crate::app::planet::drain_fly_queue(&mut view);
        assert!(
            view.mech.queue.is_empty(),
            "the fly drain sent the queued stop without walking"
        );
    }
}
