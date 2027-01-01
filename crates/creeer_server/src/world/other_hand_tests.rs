//! The other hand (ADR-0170): a second thing taken up is held before the body, standing, walking
//! and struck; what comes off it falls and it stays; and it is what the hands hold when the first
//! is put down.

use super::super::tests::world;
use super::*;
use creeer_net::entity::Steadied as Told;
use creeer_net::message::{AvatarInput, Command, Target};
use creeer_sim::items::{Form, Item, Piece};

fn wait(w: &mut ServerWorld, ada: EntityId, n: u32, walk: DVec3) {
    for _ in 0..n {
        w.steer(
            ada,
            &AvatarInput {
                walk,
                ..AvatarInput::default()
            },
        );
        w.step();
    }
}

fn at(w: &ServerWorld, id: EntityId) -> DVec3 {
    w.pose(id).expect("a body").0
}

/// A piece of obsidian to strike flakes from: 0.6 kg.
fn core() -> Item {
    let size = DVec3::new(0.10, 0.08, 0.06);
    Item::Piece(
        Piece::solid("obsidian", 2400.0, Form::Lump { size }),
        Vec::new(),
    )
}

/// Ada standing, `tool` in her hands, and a piece of obsidian taken up in the other from before her feet.
fn staged(tool: &str) -> (ServerWorld, EntityId, EntityId, DVec3) {
    let mut w = world();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60, DVec3::ZERO);
    let centre = at(&w, ada);
    let up = character::plumb(&w.world, centre);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let ground = w.ground_under(centre + east * 0.6);
    let id = w.add_item(core(), ground + up * 0.05, true);
    let tool = w.kit_named(tool).expect(tool);
    w.put_in_hands(ada, tool).expect("in hand");
    wait(&mut w, ada, 30, DVec3::ZERO);
    let target = Target {
        body: Some(id),
        at: at(&w, id),
        seen: w.tick as f64,
    };
    w.apply(&Command::Grab(target), Some(ada)).expect("taken");
    (w, ada, id, east)
}

#[test]
fn a_second_thing_is_held_before_the_body_standing_and_walking() {
    let (mut w, ada, id, east) = staged("cobble");
    assert_eq!(w.steadies(ada), Some(Told::Held(id)));
    assert!(w.in_hands(id));
    wait(&mut w, ada, 60, DVec3::ZERO);
    let off = |w: &ServerWorld| at(w, id) - at(w, ada);
    let up = character::plumb(&w.world, at(&w, ada));
    let (mut stood, high) = (off(&w), off(&w).dot(up));
    println!("held {stood:?}, {high:.2} m over the body's middle");
    wait(&mut w, ada, 60, DVec3::ZERO);
    assert!((off(&w) - stood).length() < 0.005, "still");
    let mut most = 0.0f64;
    // (She turns the way she goes first.)
    wait(&mut w, ada, 90, east * 1.4);
    stood = off(&w);
    for _ in 0..90 {
        wait(&mut w, ada, 1, east * 1.4);
        most = most.max((off(&w) - stood).length());
    }
    println!("walking, off by {most:.3} m at most");
    assert!(most < 0.05, "{most}");
}

#[test]
fn struck_it_stays_in_the_hand() {
    let (mut w, ada, mut id, _) = staged("cobble");
    wait(&mut w, ada, 60, DVec3::ZERO);
    let stood = at(&w, id) - at(&w, ada);
    for blow in 0..4 {
        let started = w.tick as f64;
        let target = Target {
            body: Some(id),
            at: at(&w, id),
            seen: started,
        };
        w.apply(&Command::Strike { target, started }, Some(ada))
            .expect("struck");
        let mut most = 0.0f64;
        while w.swing_active(ada) || w.tick as f64 - started < 80.0 {
            wait(&mut w, ada, 1, DVec3::ZERO);
            // (Parted in two by the blow, the hand has the piece it was closed on.)
            if w.index(id).is_none() {
                let Some(Told::Held(kept)) = w.steadies(ada) else {
                    panic!("blow {blow}: out of the hand");
                };
                assert!(w.solids.bodies[&kept].mass() > 0.4, "not the chip");
                id = kept;
            }
            most = most.max((at(&w, id) - at(&w, ada) - stood).length());
        }
        let landed = w.take_reports();
        println!("blow {blow}: {most:.3} m at most, {landed:?}");
        assert!(landed.iter().any(|r| !r.missed), "it landed");
        assert_eq!(w.steadies(ada), Some(Told::Held(id)), "blow {blow}");
        assert!(most < 0.12, "{most}");
    }
}

#[test]
fn the_first_put_down_the_hands_hold_the_second() {
    let (mut w, ada, id, _) = staged("cobble");
    wait(&mut w, ada, 60, DVec3::ZERO);
    w.apply(&Command::Drop, Some(ada)).expect("dropped");
    wait(&mut w, ada, 2, DVec3::ZERO);
    assert_eq!((w.carried(ada), w.steadies(ada)), (Some(id), None));
    wait(&mut w, ada, 60, DVec3::ZERO);
    w.apply(&Command::Drop, Some(ada)).expect("dropped");
    wait(&mut w, ada, 60, DVec3::ZERO);
    assert_eq!(w.carried(ada), None);
    assert!(w.world.grips().is_empty());
}

#[test]
fn a_hand_takes_no_third_thing_nor_what_is_too_much_for_it() {
    let (mut w, ada, id, east) = staged("cobble");
    let ground = w.ground_under(at(&w, ada) + east * 0.5);
    let up = character::plumb(&w.world, at(&w, ada));
    let more = w.add_item(w.kit_named("cobble").unwrap(), ground + up * 0.05, true);
    wait(&mut w, ada, 30, DVec3::ZERO);
    let grab = |w: &mut ServerWorld, id: EntityId| {
        let target = Target {
            body: Some(id),
            at: at(w, id),
            seen: w.tick as f64,
        };
        w.apply(&Command::Grab(target), Some(ada))
    };
    assert!(grab(&mut w, more).unwrap_err().contains("full"));
    assert_eq!(w.steadies(ada), Some(Told::Held(id)));
}
