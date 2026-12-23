//! The free hand on what is struck (ADR-0128, decision 7): a small loose thing stays under the
//! blows of what the other hand holds; without a hand free, or out of its reach, it flies as it
//! would; and the hand is told, and leaves it when the striking is over.

use super::super::tests::world;
use super::*;
use creeer_net::message::{AvatarInput, Command, Target};

fn wait(w: &mut ServerWorld, ada: EntityId, n: u32) {
    for _ in 0..n {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
}

/// Ada standing, `tool` in her hands, and `thing` at rest on the ground `far` before her.
fn staged(tool: &str, thing: &str, far: f64) -> (ServerWorld, EntityId, EntityId) {
    let mut w = world();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let centre = w.pose(ada).expect("ada").0;
    let up = character::plumb(&w.world, centre);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let ground = w.ground_under(centre + east * far);
    let (tool, thing) = (
        w.kit_named(tool).expect(tool),
        w.kit_named(thing).expect(thing),
    );
    let id = w.add_item(thing, ground + up * 0.05, true);
    w.put_in_hands(ada, tool).expect("in hand");
    // (At rest, before what rests is laid down as scenery.)
    wait(&mut w, ada, 45);
    (w, ada, id)
}

/// One blow at `id`, and the time after it: how far it was from where it lay at most, and at
/// the end (m).
fn struck(w: &mut ServerWorld, ada: EntityId, id: EntityId) -> (f64, f64) {
    let lay = w.pose(id).expect("a body").0;
    let started = w.tick as f64;
    let target = Target {
        body: Some(id),
        at: lay,
        seen: started,
    };
    w.apply(&Command::Strike { target, started }, Some(ada))
        .expect("struck");
    let (mut most, mut last) = (0.0f64, 0.0);
    // (On to when the next swing may begin.)
    while w.swing_active(ada) || w.tick as f64 - started < 80.0 {
        wait(w, ada, 1);
        if let Some((at, _)) = w.pose(id) {
            last = (at - lay).length();
            most = most.max(last);
        }
    }
    assert!(w.take_reports().iter().any(|r| !r.missed), "it landed");
    (most, last)
}

#[test]
fn a_small_thing_struck_stays_under_the_free_hand() {
    for thing in ["cobble", "chert flake", "clay lump"] {
        let (mut w, ada, id) = staged("cobble", thing, 0.7);
        for blow in 0..3 {
            if w.pose(id).is_none() {
                break; // (Broken up by the blows: a flake may.)
            }
            let (most, last) = struck(&mut w, ada, id);
            println!("{thing} {blow}: {most:.4} m at most, {last:.4} m after");
            assert!(most < 0.02, "{thing}, blow {blow}: {most} m");
            if w.pose(id).is_some() {
                assert_eq!(
                    w.steadies(ada),
                    Some(Told::Body(id)),
                    "{thing}: held between blows"
                );
                assert_eq!(
                    w.told_grip(ada).and_then(|t| t.steadies),
                    Some(Told::Body(id))
                );
            }
        }
        wait(&mut w, ada, 120);
        assert_eq!(w.steadies(ada), None, "{thing}: the hand leaves it");
        assert!(w.world.grips().is_empty());
    }
}

/// Knelt on to, what lies a metre before the feet is held as well (2026-12-23: struck there, as
/// players do, it flew off).
#[test]
fn a_thing_struck_a_metre_off_is_held_kneeling() {
    let (mut w, ada, id) = staged("cobble", "clay lump", 1.0);
    let (most, _) = struck(&mut w, ada, id);
    println!("a metre off: {most:.4} m at most");
    assert_eq!(w.steadies(ada), Some(Told::Body(id)));
    assert!(most < 0.02, "{most} m");
}

#[test]
fn out_of_the_free_hands_reach_a_struck_thing_flies_as_it_would() {
    let (mut w, ada, id) = staged("cobble", "cobble", 1.7);
    let (most, _) = struck(&mut w, ada, id);
    assert_eq!(w.steadies(ada), None);
    assert!(most > 0.05, "{most} m");
}

#[test]
fn only_a_free_hand_steadies() {
    let (mut w, ada, id) = staged("cobble", "cobble", 0.7);
    let b = w.index(id).expect("a body");
    assert!(w.can_steady(ada, b, false));
    // Both hands on what it holds, none is free; nor without anything to strike with.
    w.carrying.get_mut(&ada).expect("held").one_hand = false;
    assert!(!w.can_steady(ada, b, false));
    w.let_go(ada);
    assert!(!w.can_steady(ada, b, false));
}

/// Lain still a while a stone is scenery (`laid.rs`), and stays so until the blow falls: the hand
/// goes to it as the swing begins, and holds what the blow makes a body.
#[test]
fn a_stone_lying_there_is_held_from_the_first_blow() {
    let (mut w, ada, id) = staged("cobble", "cobble", 0.6);
    w.lay_body(id);
    let (&loose, lay) = (w.items.laid.iter())
        .map(|(id, l)| (id, l.1))
        .next()
        .expect("laid");
    #[allow(clippy::cast_precision_loss)]
    let started = w.tick as f64;
    w.apply(&Command::StrikeLoose { loose, started }, Some(ada))
        .expect("struck");
    assert_eq!(w.steadies(ada), Some(Told::Lying(loose)));
    let mut most = 0.0f64;
    let mut held = None;
    for _ in 0..80 {
        wait(&mut w, ada, 1);
        if let Some(Told::Body(id)) = w.steadies(ada) {
            held = Some(id);
        }
        if let Some((at, _)) = held.and_then(|id| w.pose(id)) {
            most = most.max((at - lay).length());
        }
    }
    println!("lying: {most:.4} m at most");
    assert!(held.is_some(), "never held");
    assert!(most < 0.02, "{most} m");
}

/// Struck until it breaks, what is left of a flake stays under the hand: no piece of any size
/// flies off (2026-12-23: split in two, it had no hand on it).
#[test]
fn what_is_left_of_a_broken_flake_stays_under_the_hand() {
    let (mut w, ada, first) = staged("cobble", "chert flake", 0.5);
    let whole = w.mass_of(w.index(first).expect("a flake"));
    let lay = w.pose(first).expect("a flake").0;
    let mut id = first;
    for blow in 0..8 {
        struck(&mut w, ada, id);
        let Some(Told::Body(now)) = w.steadies(ada) else {
            break; // (All of it crumbled.)
        };
        let off = (w.pose(now).expect("held").0 - lay).length();
        println!("blow {blow}: {now:?}, {off:.3} m from where it lay");
        assert!(off < 0.12, "blow {blow}: {off} m");
        id = now;
    }
    // Nothing of any size went far.
    for b in 0..w.ids.len() {
        let at = w.world.bodies[b].structure.position[0];
        let (m, off) = (w.mass_of(b), (at - lay).length());
        if m < whole && m > 0.3 * whole && Some(w.ids[b]) != w.carried(ada) {
            assert!(off < 0.3, "{m} kg of {whole} kg lies {off} m off");
        }
    }
}
