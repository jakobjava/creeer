//! What a client is told of parts fastened into a structure (G2.11 A5): fastened while nobody
//! held them (a play scene's builders, or the part aimed at while another is held), the
//! structure kept the first part's entity and the clients were never told it had become one:
//! they drew it as the lone part it was and predicted it so (its partner gone, it fell where the
//! partner had been and was rewound at every snapshot: *log_bridge*'s client 382 Newton
//! iterations a tick, and a rewind at every snapshot for two seconds after).

use crate::server::tests::{Game, still};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::{EntityId, Kind};
use creeer_net::message::{Command, RefusalKind, ServerMessage, Target};
use creeer_sim::items::{Form, Item, Piece};

/// A green spruce pole, 1.6 m long, 5 cm across (*builders*').
fn pole() -> Item {
    let rod = Form::Rod {
        radius: 0.025,
        length: 1.6,
    };
    Item::Piece(Piece::solid("spruce_green", 800.0, rod), Vec::new())
}

#[test]
fn parts_fastened_unheld_are_told_as_the_structure_they_became() {
    let mut w = crate::world::tests::world();
    w.creative = true;
    let spawn = w.spawn();
    let up = spawn.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let ground = w.ground_under(spawn + east * 1.0);
    let lower = w.add_item(pole(), ground + up * 0.03, true);
    let upper = w.add_item(pole(), ground + up * 0.09, true);
    let i = w.index(upper).expect("there");
    let s = &mut w.world.bodies[i].structure;
    s.orientation[0] = DQuat::from_axis_angle(up, std::f64::consts::FRAC_PI_2) * s.orientation[0];
    let mut game = Game::new(w);
    game.join("ada", None);
    game.run(120, still);
    let w = &game.server.world;
    let (a, b) = (
        w.index(upper).expect("upper"),
        w.index(lower).expect("lower"),
    );
    let at = (w.world.touching(a, 0.005).into_iter())
        .find(|t| t.other.is_some_and(|(j, _)| j == b))
        .map(|t| t.point)
        .expect("crossed");
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    let target = Target {
        body: Some(upper),
        at,
        seen,
    };
    game.clients[0].0.command(Command::Fasten {
        target,
        fastener: "nail_100".into(),
    });
    game.run(240, still);
    let notes = game.server.world.take_notes();
    let w = &game.server.world;
    assert!(w.index(lower).is_none(), "nailed into one: {notes:?}");
    let kinds = &game.clients[0].0.kinds;
    assert!(
        matches!(kinds.get(&upper), Some(Kind::Structure(_))),
        "told as a structure: {:?}",
        kinds.get(&upper).map(std::mem::discriminant)
    );
    assert!(!kinds.contains_key(&lower), "the other part gone");
    // Drawn where the server has it, and not predicted as a lone body.
    let drawn = game.clients[0].0.poses()[&upper].position;
    let there = w.world.bodies[w.index(upper).expect("there")]
        .structure
        .position[0];
    assert!((drawn - there).length() < 0.01, "{drawn} against {there}");
    let predicted = game.clients[0].0.predicted.as_ref().expect("predicting");
    let ids: Vec<EntityId> = predicted.nearby_motions().iter().map(|m| m.0).collect();
    assert!(!ids.contains(&upper), "{ids:?}");
}

/// If the client stalls while the server sends many snapshots, draining them in one
/// `Connection::update` reconciles prediction only once on the newest snapshot (preventing
/// exponential replay freezes).
#[test]
fn queued_snapshots_reconcile_only_once() {
    let w = crate::world::tests::world();
    let mut game = Game::new(w);
    game.join("ada", None);
    game.run(90, still);
    let before = game.clients[0].0.corrections();
    // Server runs 20 ticks (10 snapshots queued) while the client is stalled.
    for _ in 0..20 {
        game.server.tick();
    }
    game.clients[0]
        .0
        .update(std::time::Duration::from_millis(16));
    let after = game.clients[0].0.corrections();
    let reconciles = (after.count - before.count) + (after.rewinds - before.rewinds);
    assert!(
        reconciles <= 1,
        "expected at most 1 reconcile for 10 queued snapshots, got {reconciles}"
    );
    assert!(
        game.clients[0].0.receiver().newest().expect("newest").tick >= 108,
        "all queued snapshots were still ingested into the receiver"
    );
}

/// A refused strike stops its drawn swing short on the refusal's KIND, whatever its
/// wording ("taken" no English substring of the old list named), while a swing already
/// under way ("still swinging") stands.
#[test]
fn a_refusal_kind_stops_the_drawn_swing_short_without_reading_its_reason() {
    let mut game = Game::new(crate::world::tests::world());
    game.join("ada", None);
    game.run(90, still);
    let centre = game.avatar(0);
    let up = centre.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let aimed = game.clients[0]
        .0
        .aim(centre + east * 1.2 + up * 3.0, -up, 5.0)
        .expect("the ground in her view");
    let ada = game.clients[0].0.welcome.as_ref().unwrap().avatar;
    {
        let client = &mut game.clients[0].0;
        client.strike(aimed);
        assert!(client.swinging(ada).is_some(), "drawn at once");
        client.handle(ServerMessage::Refusal(
            "taken".into(),
            RefusalKind::StrikeStopped,
        ));
        assert!(
            client.swinging(ada).is_none(),
            "stopped short on the kind, though no old substring matched \"taken\""
        );
        assert!(
            client.captured_swing(ada).is_none(),
            "its captured swing gone"
        );
    }
    // A fresh swing, refused only for being inside the last: it stands.
    let aimed = game.clients[0]
        .0
        .aim(centre + east * 1.2 + up * 3.0, -up, 5.0)
        .expect("the ground again");
    let client = &mut game.clients[0].0;
    client.strike(aimed);
    assert!(client.swinging(ada).is_some(), "drawn again");
    client.handle(ServerMessage::Refusal(
        "still swinging".into(),
        RefusalKind::StillSwinging,
    ));
    assert!(client.swinging(ada).is_some(), "the swing under way stands");
}

/// Blow reports are bounded: a long session's consumed prefix is dropped (and the drop
/// counted, so a consumer indexing by count resynchronises), never grown without end.
#[test]
fn blow_reports_do_not_grow_without_end() {
    let mut game = Game::new(crate::world::tests::world());
    game.join("ada", None);
    game.run(30, still);
    let client = &mut game.clients[0].0;
    for _ in 0..9000 {
        client.handle(ServerMessage::Blow {
            who: EntityId(1),
            on: None,
            at: DVec3::ONE,
            missed: true,
            member: None,
        });
    }
    assert!(
        client.blow_reports.len() <= 4096,
        "bounded: {} kept",
        client.blow_reports.len()
    );
    assert!(client.reports_dropped() > 0, "the dropped prefix counted");
}
