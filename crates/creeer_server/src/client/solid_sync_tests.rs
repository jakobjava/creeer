//! Regression tests for `Kind::Solid` holding (`place.rs`) and `SolidCut` snapshot sync
//! (`receive.rs` + `held.rs`).

use crate::client::Connection;
use creeer_math::codec::Writer;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::{Carried, EntityId, Kind, Look, Matter, SolidEntity};
use creeer_net::link::memory;
use creeer_net::message::ServerMessage;
use creeer_net::quant::BodyState;
use creeer_net::snapshot::Sender;
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody, SolidCut};

fn solid_kind(half: DVec3) -> Kind {
    let body = SolidBody::from_base(
        SolidBase::Box {
            half,
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        500.0,
        Some(DVec3::X),
    );
    let mut w = Writer::new();
    w.put(&body.spec());
    Kind::Solid(SolidEntity {
        spec: w.finish(),
        revision: body.revision,
        matter: Matter {
            mass: 6.0,
            friction: 0.5,
            restitution: 0.0,
            surface: [1e9, 0.3, 0.002],
            predicted: false,
            colour: None,
        },
        foliage_seed: None,
        pieces: Vec::new(),
    })
}

fn plane_cut(x: f64) -> Vec<u8> {
    let mut w = Writer::new();
    w.put(&SolidCut::Plane {
        point: DVec3::new(x, 0.0, 0.0),
        normal: DVec3::X,
        kerf: 0.004,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    w.finish()
}

/// `SolidCut` waits for its `Round` before recentering (matching the snapshot carrying
/// `new_pos`), still applies immediately before any `Round`, and is dropped if `Spawn`
/// replaces the entity while the cut is held.
#[test]
fn solid_cut_waits_for_its_round_before_recentering() {
    let mut conn = Connection::memory(memory().0, "ada", 0);
    let id = EntityId(7);
    let kind = solid_kind(DVec3::new(0.4, 0.05, 0.05));
    conn.handle(ServerMessage::Spawn(id, kind.clone()));
    // Before any Round is told, SolidCut applies immediately (`from_base` starts at rev 1).
    conn.handle(ServerMessage::SolidCut {
        entity: id,
        revision: 2,
        cut: plane_cut(0.2),
    });
    assert_eq!(conn.solids[&id].revision, 2);
    // With snapshots before round 10, Round(10) + SolidCut waits for drawn_at to reach it.
    let mut sender = Sender::default();
    let state = BodyState::new(
        DVec3::ZERO,
        DQuat::IDENTITY,
        (DVec3::ZERO, DVec3::ZERO),
        true,
    );
    for tick in [4, 6, 8, 10] {
        let bytes = sender.write(tick, 0, &[(id, state, 1.0)], (4096, &[]));
        conn.handle(ServerMessage::Snapshot(bytes));
    }
    conn.drawn_at = 5.0;
    conn.handle(ServerMessage::Round(10));
    conn.handle(ServerMessage::SolidCut {
        entity: id,
        revision: 3,
        cut: plane_cut(0.1),
    });
    conn.apply_drawn();
    assert_eq!(conn.solids[&id].revision, 2, "held until round 10 is drawn");
    conn.drawn_at = 8.5;
    conn.apply_drawn();
    assert_eq!(conn.solids[&id].revision, 3, "applied once round 10 draws");
    let Some(Kind::Solid(s)) = conn.kinds.get(&id) else {
        panic!("expected solid kind");
    };
    assert_eq!(s.revision, 3);
    // A held cut for round 20 is dropped when Spawn replaces the entity.
    let bytes = sender.write(20, 0, &[(id, state, 1.0)], (4096, &[]));
    conn.handle(ServerMessage::Snapshot(bytes));
    conn.handle(ServerMessage::Round(20));
    conn.handle(ServerMessage::SolidCut {
        entity: id,
        revision: 4,
        cut: plane_cut(0.0),
    });
    conn.handle(ServerMessage::Spawn(id, kind));
    conn.drawn_at = 18.5;
    conn.apply_drawn();
    assert_eq!(conn.solids[&id].revision, 1, "stale held cut dropped");
}

/// Picking up a `Kind::Solid` populates its corners so `initial_hold`, `hold_max_distance`,
/// and `direct_hold` all succeed instead of returning `None`.
#[test]
fn direct_hold_and_initial_hold_support_solid_entities() {
    let mut conn = Connection::memory(memory().0, "ada", 0);
    let (avatar, load) = (EntityId(1), EntityId(2));
    conn.handle(ServerMessage::Welcome {
        client: 1,
        avatar,
        tick: 0,
        rate: 60,
        planet: "earth".into(),
    });
    conn.handle(ServerMessage::Spawn(
        load,
        solid_kind(DVec3::new(0.4, 0.05, 0.05)),
    ));
    conn.handle(ServerMessage::Spawn(
        avatar,
        Kind::Character {
            player: "ada".into(),
            look: Look::default(),
            fallen: false,
            carries: Some(Carried::new(load, DVec3::ZERO, false)),
        },
    ));
    let mut sender = Sender::default();
    let av = BodyState::new(
        DVec3::Y * 100.0,
        DQuat::IDENTITY,
        (DVec3::ZERO, DVec3::ZERO),
        true,
    );
    let ld = BodyState::new(
        DVec3::new(0.5, 100.8, 0.0),
        DQuat::IDENTITY,
        (DVec3::ZERO, DVec3::ZERO),
        true,
    );
    let bytes = sender.write(10, 0, &[(avatar, av, 1.0), (load, ld, 1.0)], (4096, &[]));
    conn.handle(ServerMessage::Snapshot(bytes));
    conn.drawn_at = conn.playback.advance(0.0, &conn.receiver);
    conn.fallen = true;
    assert!(conn.initial_hold().is_some());
    assert!(conn.hold_max_distance().is_some());
    assert!(
        conn.direct_hold(DQuat::IDENTITY, DQuat::IDENTITY, 0.6, false)
            .is_some()
    );
}
