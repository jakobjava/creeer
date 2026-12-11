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

/// Refusal kinds travel from the server and the client acts on them (end to end):
/// an in-air strike's refusal (`StrikeStopped`) takes her drawn swing down; a second
/// click inside a swing — refused for empty hands, but inside the swing under way —
/// is `StillSwinging` by that state and her swing stands.
#[test]
fn refusal_kinds_travel_from_the_server_and_the_client_acts_on_them() {
    let mut game = Game::new(crate::world::tests::world());
    game.join("ada", None);
    game.join("bob", None);
    game.run(120, still);
    let ada = game.clients[0].0.welcome.as_ref().unwrap().avatar;
    let centre = game.avatar(0);
    let up = centre.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let ground = game.server.world.ground_under(centre + east * 1.3);
    game.server
        .world
        .apply(&Command::Crate(ground + up * 0.55), None)
        .unwrap();
    let crate_id = *game.server.world.ids().last().unwrap();
    game.run(14, still);
    // (a) Aimed at air: refused as no ground there; her drawn swing stops short.
    let air = crate::client::Aimed {
        body: None,
        point: ground + up * 1.5,
        distance: 1.5,
        seen: game.clients[0].0.drawn_at(),
    };
    game.clients[0].0.strike(air);
    assert!(
        game.clients[0].0.swinging(ada).is_some(),
        "drawn at once, before the word comes back"
    );
    until_refused(&mut game, "not on the ground");
    assert!(
        game.clients[0].0.swinging(ada).is_none(),
        "stopped short on StrikeStopped"
    );
    // (b) Axe at the crate; hands emptied mid-swing; a click at the crate inside the
    // swing is refused (nothing in hand) — but the kind is StillSwinging: the swing
    // under way stands.
    game.clients[0].0.command(Command::Wield { tool: Some(2) });
    game.run(60, still);
    let aimed = crate_aim_at(&game, crate_id, up);
    game.clients[0].0.strike(aimed);
    let start = game.clients[0].0.swings[&ada];
    assert!(
        game.clients[0].0.swinging(ada).is_some(),
        "the axe swing drawn"
    );
    // Let the server begin her swing (Bob is told of it) before the hands are emptied.
    for _ in 0..600 {
        game.run(1, still);
        if game.clients[1].0.swings.contains_key(&ada) {
            break;
        }
    }
    game.server
        .world
        .apply(&Command::Wield { tool: None }, Some(ada))
        .unwrap();
    game.run(12, still);
    let aimed = crate_aim_at(&game, crate_id, up);
    game.clients[0].0.strike(aimed);
    until_refused(&mut game, "nothing in hand");
    assert_eq!(
        game.clients[0].0.swings.get(&ada),
        Some(&start),
        "inside the swing under way, her drawn swing stands (StillSwinging by state, not wording)"
    );
}

/// The crate `crate_id` as aimed at from above (its top face towards her).
fn crate_aim_at(game: &Game, crate_id: EntityId, up: DVec3) -> crate::client::Aimed {
    let drawn = game.clients[0].0.poses()[&crate_id].position;
    game.clients[0]
        .0
        .aim(drawn + up * 3.0, -up, 5.0)
        .expect("the crate in her view")
}

/// Runs until the client's last refusal is about `needle`.
fn until_refused(game: &mut Game, needle: &str) {
    for _ in 0..600 {
        game.run(1, still);
        if game.clients[0]
            .0
            .refused
            .as_ref()
            .is_some_and(|(why, _)| why.contains(needle))
        {
            return;
        }
    }
    panic!(
        "no refusal about {needle:?}: {:?}",
        game.clients[0].0.refused
    );
}
