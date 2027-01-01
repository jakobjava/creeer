//! Regression tests for `Kind::Solid` holding (`place.rs`) and `SolidCut` snapshot sync
//! (`receive.rs` + `held.rs`).

use crate::client::Connection;
use creeer_math::codec::Writer;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::{Carried, EntityId, Kind, Look, Matter, SolidEntity};
use creeer_net::link::memory;
use creeer_net::message::{Marks, ServerMessage};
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
            glow: None,
        },
        foliage_seed: None,
        pieces: Vec::new(),
        local_pos: creeer_math::glam::DVec3::ZERO,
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

/// A severance at tick `T` (parent despawned, two replacement pieces spawned
/// in snapshot `T`) must never leave a moment where neither the parent nor
/// its replacements are drawn: `Despawn` waits until the replacement
/// snapshot is actually drawn by `Playback::sample` (held.rs), which first
/// shows a newly spawned entity exactly at its first snapshot's tick.
//
/// Whether `Playback::sample` draws `id` at `tick` (the rule stated once in
/// `creeer_net/src/interp.rs`: a body is drawn from the first snapshot
/// that has it; only in the later one it is absent until that snapshot's
/// tick; only in the earlier one it stays until the later one drops it).
fn drawn_entity(
    receiver: &creeer_net::snapshot::Receiver,
    tick: f64,
    id: creeer_net::entity::EntityId,
) -> bool {
    let snapshots: Vec<_> = receiver.snapshots().collect();
    let Some(newest) = snapshots.last() else {
        return false;
    };
    let after = snapshots.iter().position(|s| f64::from(s.tick) > tick);
    match after {
        Some(0) => snapshots[0].states.contains_key(&id),
        Some(k) => snapshots[k - 1].states.contains_key(&id),
        None => newest.states.contains_key(&id),
    }
}

#[test]
fn a_severed_solid_never_flashes_between_parent_and_pieces() {
    let mut conn = Connection::memory(memory().0, "ada", 0);
    let parent = EntityId(7);
    let r1 = EntityId(8);
    let r2 = EntityId(9);
    let kind = solid_kind(DVec3::new(0.4, 0.05, 0.05));
    conn.handle(ServerMessage::Spawn(parent, kind.clone()));
    let mut sender = Sender::default();
    let state = |id: EntityId| {
        BodyState::new(
            DVec3::new(f64::from(id.0) * 0.1, 0.0, 0.0),
            DQuat::IDENTITY,
            (DVec3::ZERO, DVec3::ZERO),
            true,
        )
    };
    // Snapshots before the severance carry the parent.
    for tick in [18u32, 19] {
        let bytes = sender.write(tick, 0, &[(parent, state(parent), 1.0)], (4096, &[]));
        conn.handle(ServerMessage::Snapshot(bytes));
    }
    // Snapshot T=20: the parent is gone, the two replacement pieces are in it.
    let t = 20u32;
    let view = [(r1, state(r1), 1.0), (r2, state(r2), 1.0)];
    let bytes = sender.write(t, 0, &view, (4096, &[]));
    conn.handle(ServerMessage::Snapshot(bytes));
    conn.handle(ServerMessage::Round(t));
    conn.handle(ServerMessage::Despawn(parent));
    conn.handle(ServerMessage::Spawn(r1, kind.clone()));
    conn.handle(ServerMessage::Spawn(r2, kind));
    // Step the drawn clock smoothly across the severance tick.
    let steps: Vec<f64> = {
        let mut v = Vec::new();
        let mut x = f64::from(t) - 1.2;
        while x <= f64::from(t) + 0.6 {
            v.push(x);
            x += 0.05;
        }
        v
    };
    for drawn in steps {
        conn.drawn_at = drawn;
        conn.apply_drawn();
        let drawn_now = |id: EntityId| {
            drawn_entity(&conn.receiver, conn.drawn_at, id) && conn.kinds.contains_key(&id)
        };
        let present = drawn_now(parent) || drawn_now(r1) || drawn_now(r2);
        assert!(
            present,
            "neither the parent nor its pieces is drawn at {drawn}"
        );
    }
    // Once the severance round draws, the parent is gone and the pieces stand.
    conn.drawn_at = f64::from(t);
    conn.apply_drawn();
    assert!(!conn.kinds.contains_key(&parent), "the parent despawned");
    assert!(conn.kinds.contains_key(&r1) && conn.kinds.contains_key(&r2));
}

/// Told only what is new of the lines on it, a client's solid is as the server's; what does not
/// follow on what it has is not put on it (it asks for the whole).
#[test]
fn lines_newly_drawn_go_on_after_those_it_has() {
    let mut conn = Connection::memory(memory().0, "ada", 0);
    let id = EntityId(7);
    conn.handle(ServerMessage::Spawn(
        id,
        solid_kind(DVec3::new(0.4, 0.05, 0.05)),
    ));
    let mut server = conn.solids[&id].clone();
    let at = |k: u32| DVec3::new(0.01 * f64::from(k), 0.05, 0.002 * f64::from(k * k));
    for k in 0..6 {
        let from = server.marks.len().saturating_sub(1);
        assert!(server.lay_mark(at(k), at(k + 1), creeer_sim::solid::MARK_LINE));
        let mut w = Writer::new();
        w.put(&server.marks[from..].to_vec());
        let marks = w.finish();
        assert!(marks.len() < 120, "{} bytes for one line", marks.len());
        let told = Marks {
            entity: id,
            revision: server.revision,
            from: u16::try_from(from).expect("few"),
            marks,
        };
        // (One lost on the way, a later one would leave a gap.)
        if k == 5 {
            let gap = Marks {
                from: told.from + 1,
                ..told.clone()
            };
            let had = conn.solids[&id].marks.clone();
            conn.solids.get_mut(&id).expect("it").marks.pop();
            conn.handle(ServerMessage::Marks(gap));
            assert_eq!(conn.solids[&id].marks.len() + 1, had.len());
            conn.solids.get_mut(&id).expect("it").marks = had;
        }
        conn.handle(ServerMessage::Marks(told));
        assert_eq!(conn.solids[&id].marks, server.marks);
    }
    let Some(Kind::Solid(s)) = conn.kinds.get(&id) else {
        panic!("expected solid kind");
    };
    let mut w = Writer::new();
    w.put(&server.spec());
    assert_eq!(s.spec, w.finish(), "what is drawn has them too");
}
