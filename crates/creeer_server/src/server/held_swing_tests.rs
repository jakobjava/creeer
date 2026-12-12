//! Left click held swings on (the user, 2026-12-11: "hold left click and swing continuously
//! like in minecraft"): the client strikes again as soon as `ready_to_swing` says the server
//! takes it, never before, so every held swing lands a blow.

use super::{joined, still};
use creeer_net::message::Command;

#[test]
fn a_held_swing_goes_again_as_soon_as_the_server_takes_it_and_each_lands() {
    let (mut game, centre, up, east) = joined();
    let ground = game.server.world.ground_under(centre + east * 1.3);
    (game.server.world)
        .apply(&Command::Crate(ground + up * 0.55), None)
        .unwrap();
    let id = *game.server.world.ids().last().unwrap();
    game.clients[0].0.command(Command::HandTool { tool: 2 });
    game.run(60, still);
    let client = &mut game.clients[0].0;
    assert!(client.ready_to_swing(), "ready before her first swing");
    // Held: each frame (a tick here) she swings when ready, as `app/planet.rs` does.
    let (mut sent, mut blows, mut refused) = (0, 0, 0);
    for _ in 0..600 {
        let client = &mut game.clients[0].0;
        if client.ready_to_swing() {
            // Aimed afresh at the crosshair each swing, as `use_tool` aims.
            let drawn = client.poses()[&id].position;
            let aimed = (client.aim(drawn + up * 3.0, -up, 5.0)).expect("the crate in view");
            client.strike(aimed);
            sent += 1;
            assert!(!client.ready_to_swing(), "busy at once after a swing");
        }
        game.run(1, still);
        blows += game.server.world.take_blows().len();
        if let Some((why, _)) = game.clients[0].0.refused.take() {
            println!("refused: {why}");
            refused += 1;
        }
    }
    println!("{sent} swings sent, {blows} blows, {refused} refused");
    assert_eq!(refused, 0, "never a swing the server refused");
    assert!(sent >= 4, "she swung on: {sent}");
    // Over a 100 ms link the last may still be on its way.
    assert!(blows + 1 >= sent, "each swing landed: {blows} of {sent}");
}
