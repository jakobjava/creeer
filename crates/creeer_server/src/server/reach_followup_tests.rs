//! Strike-timing follow-ups over a slow link (review of ADR-0054): a tree and a loose
//! strike lock their aim like a body's, a made tool's swing is captured at the click and
//! kept through the swing, and a heavy swing is drawn past the cycle.

use super::*;
use crate::client::Aimed;
use creeer_net::entity::EntityId;
use creeer_net::message::Command;
use creeer_sim::strike;

/// Ada over a slow link holding `item`, its expected swing, her avatar, centre, up, east.
fn holding(
    item: creeer_sim::items::Item,
) -> (super::Game, strike::Swing, EntityId, DVec3, DVec3, DVec3) {
    let (mut game, centre, up, east) = joined();
    let ada = game.clients[0].0.welcome.as_ref().unwrap().avatar;
    let hs = item.swinging().expect("a swinging item");
    let expected = strike::swing_of(hs.mass, hs.gyration, hs.carry, hs.strike);
    game.server.world.put_in_hands(ada, item).unwrap();
    game.run(30, still);
    (game, expected, ada, centre, up, east)
}

fn ground_aim(game: &super::Game, up: DVec3, east: DVec3) -> Aimed {
    let centre = game.avatar(0);
    game.clients[0]
        .0
        .aim(centre + east * 1.2 + up * 3.0, -up, 5.0)
        .expect("the ground in her view")
}

#[test]
fn a_tree_and_loose_strike_lock_their_aim_like_a_body_strike() {
    let (mut game, centre, up, east) = joined();
    let point = centre + east * 1.2 + up * 0.7;
    let aimed = Aimed {
        body: None,
        point,
        distance: 1.2,
        seen: 0.0,
    };
    let client = &mut game.clients[0].0;
    client.strike_tree(12345, 0.7, Some(aimed));
    let ada = client.welcome.as_ref().unwrap().avatar;
    assert_eq!(
        client.swing_aims[&ada].point, point,
        "her tree aim locked at the click"
    );
    assert!(client.swinging(ada).is_some(), "her swing drawn at once");
    // Past the cycle and the jitter buffer, a loose strike locks its aim the same way.
    game.run(140, still);
    let point = centre + east * 0.9 + up * 0.1;
    let aimed = Aimed {
        body: None,
        point,
        distance: 0.9,
        seen: 0.0,
    };
    game.clients[0].0.strike_loose(999, Some(aimed));
    let ada = game.clients[0].0.welcome.as_ref().unwrap().avatar;
    assert_eq!(
        game.clients[0].0.swing_aims[&ada].point, point,
        "her loose aim locked at the click"
    );
}

#[test]
fn a_made_tools_swing_is_captured_at_the_click_and_kept() {
    let lump = creeer_sim::items::Item::Piece(
        creeer_sim::items::Piece::solid(
            "basalt",
            2900.0,
            creeer_sim::items::Form::Lump {
                size: DVec3::new(0.10, 0.08, 0.06),
            },
        ),
        Vec::new(),
    );
    let (mut game, expected, ada, _centre, up, east) = holding(lump);
    let tools = creeer_sim::tools::Tool::all(&game.server.world.data).expect("the tools");
    let axe = strike::swing(&tools[2]);
    assert!(
        (expected.to_blow() - axe.to_blow()).abs() > 0.05,
        "the lump blows at {} s, the axe at {} s",
        expected.to_blow(),
        axe.to_blow()
    );
    let aimed = ground_aim(&game, up, east);
    game.clients[0].0.strike(aimed);
    let captured = game.clients[0]
        .0
        .captured_swing(ada)
        .expect("her swing captured");
    assert!(
        (captured.swing.to_blow() - expected.to_blow()).abs() < 1e-9,
        "timed by her lump's own swing: {} against {}",
        captured.swing.to_blow(),
        expected.to_blow()
    );
    // Letting go mid-swing does not retime it: the captured swing stands.
    game.server.world.apply(&Command::Drop, Some(ada)).unwrap();
    game.run(10, still);
    let kept = game.clients[0]
        .0
        .captured_swing(ada)
        .expect("still captured");
    assert_eq!(kept.swing, captured.swing, "not retimed by letting go");
    assert!(
        game.clients[0].0.swinging(ada).is_some(),
        "still drawn from the click"
    );
}

#[test]
fn a_heavy_swing_is_drawn_past_the_cycle() {
    let rod = creeer_sim::items::Item::Piece(
        creeer_sim::items::Piece::solid(
            "granite",
            2700.0,
            creeer_sim::items::Form::Rod {
                radius: 0.07,
                length: 1.4,
            },
        ),
        Vec::new(),
    );
    let (mut game, expected, ada, _centre, up, east) = holding(rod);
    assert!(
        expected.to_blow() > strike::CYCLE,
        "blows at {}",
        expected.to_blow()
    );
    let aimed = ground_aim(&game, up, east);
    game.clients[0].0.strike(aimed);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // ticks in a cycle
    let cycle_ticks = (strike::CYCLE * f64::from(creeer_net::channel::TICK_RATE)) as usize;
    game.run(cycle_ticks + 20, still);
    assert!(
        game.clients[0].0.swinging(ada).is_some(),
        "still drawn past the cycle, toward its blow at {} s",
        expected.to_blow()
    );
}
