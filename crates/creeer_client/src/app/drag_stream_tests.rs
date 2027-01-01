use super::{
    DragPacer, HeldUse, carried_head_engages, drag_due, held_use_action, should_stream_drag,
    target_on_solid,
};
use creeer_math::glam::DVec3;
use creeer_net::entity::{Carried, EntityId, Frame, Kind, Look, Matter, Shape};
use creeer_net::message::Target;

#[test]
fn only_engaging_heads_on_solids_stream() {
    // Blunt heads never suppress ordinary strikes (item 1); an engaging head (saw, wedge, scribe, auger) streams.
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

fn target(body: Option<EntityId>) -> Target {
    Target {
        body,
        at: DVec3::new(1.0, 2.0, 3.0),
        seen: 10.0,
    }
}

#[test]
fn held_use_streams_only_when_engaging_and_due() {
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
    assert!(!p.in_drag());
    p.engage_drag();
    assert!(p.in_drag());
    assert!(p.due(&t), "first aim of a tick goes");
    assert!(!p.due(&t), "same tick, same aim: held");
    let mut later = t;
    later.seen = 11.0;
    assert!(!p.due(&later), "next tick but unchanged aim: held");
    let mut moved = later;
    moved.at = DVec3::new(1.5, 2.0, 3.0);
    assert!(p.due(&moved), "next tick, moved aim goes");
    p.reset();
    assert!(!p.in_drag(), "release clears drag engagement");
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
        ..Default::default()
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
        character(Some(Carried::new(load, DVec3::ZERO, true))),
    );
    assert!(!carried_head_engages(c), "no look yet: not engaging");
    c.items.insert(load, look(false));
    assert!(!carried_head_engages(c), "blunt head look: not engaging");
    c.items.insert(load, look(true));
    assert!(carried_head_engages(c), "saw look: engaging");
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
                glow: None,
            },
            foliage_seed: None,
            pieces: Vec::new(),
            local_pos: creeer_math::glam::DVec3::ZERO,
        }),
    );
    assert!(target_on_solid(c, Some(solid_body)), "solid kind streams");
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
                glow: None,
            },
        ),
    );
    assert!(
        !target_on_solid(c, Some(rigid_body)),
        "rigid body kind never engages a stream"
    );
    assert!(!target_on_solid(c, None), "ground never streams");
}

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
