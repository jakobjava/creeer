//! Players' looks (G1.3e): a colour of their own, the starting outfit, their chosen skin tone
//! and hair colour kept and told again.

use super::looks::Drawn;
use super::tests::world;
use creeer_net::message::Command;
use creeer_sim::character::bones::STARTING_OUTFIT;

#[test]
fn each_player_gets_a_colour_of_their_own_in_the_starting_outfit() {
    let mut w = world();
    let ada = w.avatar_of("ada");
    let bob = w.avatar_of("bob");
    let (look_a, look_b) = (w.look_of("ada"), w.look_of("bob"));
    assert_eq!((look_a.colour, look_b.colour), (0, 1));
    assert_eq!(look_a.outfit, STARTING_OUTFIT);
    // The same name, the same look; skin and hair from the name until chosen.
    assert_eq!(w.look_of("ada"), look_a);
    assert!(look_a.skin < 10 && look_a.hair < 9);
    let Drawn::Person { look, fallen, .. } = w.drawn(w.index(bob).unwrap()) else {
        panic!("bob is drawn as a person");
    };
    assert_eq!((look, fallen), (look_b, false));
    // Ada chooses: kept, her colour with it, and whoever has her told again.
    w.take_changed();
    w.apply(&Command::Look { skin: 7, hair: 2 }, Some(ada))
        .expect("a player chooses their look");
    let chosen = w.look_of("ada");
    assert_eq!((chosen.colour, chosen.skin, chosen.hair), (0, 7, 2));
    assert!(w.take_changed().contains(&ada));
    // Only a player has one.
    assert!(w.apply(&Command::Look { skin: 1, hair: 1 }, None).is_err());
}

#[test]
fn a_player_takes_a_tool_in_hand_and_is_seen_with_it() {
    let mut w = world();
    let ada = w.avatar_of("ada");
    // What her hands hold, of the drawn person: nothing, then the spawned axe's
    // item entity, then nothing again once it is put down (W3-4: a catalogue tool
    // is a real item in hand, told like any carried thing, never an index).
    let held = |w: &crate::world::ServerWorld| {
        let Drawn::Person { carries, .. } = w.drawn(w.index(ada).unwrap()) else {
            panic!("ada is drawn as a person");
        };
        carries.map(|c| c.load)
    };
    assert_eq!(held(&w), None);
    // The axe (the third recipe): made into the hands, and whoever has her told again.
    w.take_changed();
    w.apply(&Command::HandTool { tool: 2 }, Some(ada))
        .expect("a tool taken in hand");
    let axe = held(&w).expect("the axe in hand");
    assert!(w.take_changed().contains(&ada));
    // Put down: the tool lies in the world (it does not vanish), hands empty.
    w.apply(&Command::Drop, Some(ada)).expect("put down");
    assert_eq!(held(&w), None);
    assert!(w.index(axe).is_some(), "the axe lies in the world");
    // No such tool (indices 0-15 are the catalogue rows); not a player.
    assert!(w.apply(&Command::HandTool { tool: 16 }, Some(ada)).is_err());
    assert!(w.apply(&Command::HandTool { tool: 0 }, None).is_err());
}
