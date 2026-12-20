//! A player-made piece does the same physical work as an equivalent supplied
//! one (the brief): the creative key's stone axe and the same kit pieces taken
//! and bound by hand through player actions (Grab, Stow, Fasten) strike one log
//! alike, while a blunt cobble in the hands cuts nothing.

use super::*;
use crate::world::tools_items_tests::{log_and_ada, strike_once};
use crate::world::tools_items_tests3::haft_across_grain;
use crate::world::trees_tests::wait;
use creeer_net::message::Target;

fn kit_index(name: &str) -> u8 {
    let kit = creeer_sim::items::kit::kit(&creeer_data::Data::base()).expect("the kit");
    u8::try_from(kit.iter().position(|k| k.name == name).expect(name)).unwrap()
}

/// Drops kit item `name` beside ada; the id of the item body it became.
fn drop_kit_named(w: &mut ServerWorld, ada: EntityId, name: &str, off: DVec3) -> EntityId {
    let at = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, at);
    let spot = w.ground_under(at + off) + up * 0.1;
    w.apply(
        &Command::Kit {
            item: kit_index(name),
            at: spot,
        },
        Some(ada),
    )
    .unwrap();
    wait(w, ada, 60);
    *w.ids().last().expect("the kit item lies there")
}

fn grab(w: &mut ServerWorld, ada: EntityId, id: EntityId) {
    let c = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, c);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    w.apply(
        &Command::Grab(Target {
            body: Some(id),
            at: c + up * 0.05,
            seen,
        }),
        Some(ada),
    )
    .unwrap();
    wait(w, ada, 30);
}

fn log_top(w: &ServerWorld, id: EntityId) -> DVec3 {
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let up = pos.normalize();
    pos + up * 0.15
}

#[test]
fn a_hand_bound_kit_axe_cuts_a_log_as_the_supplied_key_axe_does() {
    // SUPPLIED: the creative key hands the stone axe.
    let (mut w, ada, id, _at, _way) = log_and_ada();
    w.apply(&Command::HandTool { tool: 2 }, Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    haft_across_grain(&mut w, ada, id);
    let before = w.solids.bodies[&id].volume();
    let top = log_top(&w, id);
    strike_once(&mut w, ada, Some(id), top);
    let sup = before - w.solids.bodies[&id].volume();
    let sup_notes = w.take_notes();
    println!("supplied key axe removed {sup:.3e} {sup_notes:?}");
    assert!(sup > 0.0, "the supplied axe cut nothing: {sup_notes:?}");

    // MADE BY HAND: the same kit pieces, bound through player actions.
    let (mut w2, ada2, id2, _at2, _way2) = log_and_ada();
    let bast = drop_kit_named(&mut w2, ada2, "bast strip", DVec3::new(0.0, 0.0, 0.4));
    grab(&mut w2, ada2, bast);
    w2.apply(&Command::Stow(None), Some(ada2)).unwrap();
    wait(&mut w2, ada2, 30);
    let haft = drop_kit_named(&mut w2, ada2, "axe haft", DVec3::new(-0.3, 0.0, 0.0));
    grab(&mut w2, ada2, haft);
    let flake = drop_kit_named(&mut w2, ada2, "chert flake", DVec3::new(0.4, 0.0, 0.0));
    wait(&mut w2, ada2, 30);
    let at = w2.world.bodies[w2.index(flake).unwrap()].structure.position[0];
    let up = character::plumb(&w2.world, at);
    #[allow(clippy::cast_precision_loss)]
    let seen = w2.tick as f64;
    w2.apply(
        &Command::Fasten {
            target: Target {
                body: Some(flake),
                at: at + up * 0.05,
                seen,
            },
            fastener: "bast_lashing".into(),
        },
        Some(ada2),
    )
    .unwrap();
    wait(&mut w2, ada2, 600);
    assert!(
        w2.carried(ada2).is_some(),
        "the bound axe never came: {:?}",
        w2.take_notes()
    );
    haft_across_grain(&mut w2, ada2, id2);
    let before2 = w2.solids.bodies[&id2].volume();
    let top2 = log_top(&w2, id2);
    strike_once(&mut w2, ada2, Some(id2), top2);
    let made = before2 - w2.solids.bodies[&id2].volume();
    let made_notes = w2.take_notes();
    println!("hand-bound axe removed {made:.3e} {made_notes:?}");
    assert!(
        (made - sup).abs() <= 1e-9 * sup.abs().max(1e-12) + 1e-15,
        "supplied {sup:.3e} vs hand-bound {made:.3e} m3"
    );
}

#[test]
fn a_blunt_face_in_the_hands_cuts_nothing() {
    // The negative control the file promises: the same log, the same stance, a
    // blunt face in the hands instead of an edge — the blow into the wood only
    // bruises (a grazing top blow may still peel bark: that is the peel law's
    // wedge-or-blunt work, not a cut, so the control strikes the side).
    let (mut w, ada, id, _at, _way) = log_and_ada();
    let cobble = drop_kit_named(&mut w, ada, "cobble", DVec3::new(0.4, 0.0, 0.0));
    grab(&mut w, ada, cobble);
    wait(&mut w, ada, 30);
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = pos.normalize();
    let to_ada = (me - pos).reject_from(up).normalize();
    let side = pos + to_ada * 0.15;
    let before = w.solids.bodies[&id].volume();
    strike_once(&mut w, ada, Some(id), side);
    let removed = before - w.solids.bodies[&id].volume();
    let notes = w.take_notes();
    println!("blunt cobble removed {removed:.3e} {notes:?}");
    assert_eq!(removed, 0.0, "a blunt face cut the log");
    assert!(
        notes
            .iter()
            .any(|(_, n)| n.contains("nothing sharp") || n.contains("bruised")),
        "the blow told blunt: {notes:?}"
    );
}

#[test]
fn a_hand_bound_blunt_head_cuts_nothing_where_an_edged_one_cuts() {
    // The same binding by hand (Grab, Stow, Fasten) with a blunt cobble in the
    // head's place: the bound tool holds together, but its blunt face removes
    // nothing where the edged hand-bound axe of the file's first proof cuts.
    let (mut w, ada, id, _at, _way) = log_and_ada();
    let bast = drop_kit_named(&mut w, ada, "bast strip", DVec3::new(0.0, 0.0, 0.4));
    grab(&mut w, ada, bast);
    w.apply(&Command::Stow(None), Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    let haft = drop_kit_named(&mut w, ada, "axe haft", DVec3::new(-0.3, 0.0, 0.0));
    grab(&mut w, ada, haft);
    let cobble = drop_kit_named(&mut w, ada, "cobble", DVec3::new(0.4, 0.0, 0.0));
    wait(&mut w, ada, 30);
    let at = w.world.bodies[w.index(cobble).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, at);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    w.apply(
        &Command::Fasten {
            target: Target {
                body: Some(cobble),
                at: at + up * 0.05,
                seen,
            },
            fastener: "bast_lashing".into(),
        },
        Some(ada),
    )
    .unwrap();
    wait(&mut w, ada, 600);
    assert!(
        w.carried(ada).is_some(),
        "the bound cobble never came: {:?}",
        w.take_notes()
    );
    haft_across_grain(&mut w, ada, id);
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up2 = pos.normalize();
    let to_ada = (me - pos).reject_from(up2).normalize();
    let side = pos + to_ada * 0.15;
    let before = w.solids.bodies[&id].volume();
    strike_once(&mut w, ada, Some(id), side);
    let removed = before - w.solids.bodies[&id].volume();
    let notes = w.take_notes();
    println!("hand-bound cobble head removed {removed:.3e} {notes:?}");
    assert_eq!(removed, 0.0, "a blunt bound head cut the log");
    assert!(
        notes
            .iter()
            .any(|(_, n)| n.contains("nothing sharp") || n.contains("bruised")),
        "the blow told blunt: {notes:?}"
    );
}

#[test]
fn a_player_shaped_flake_bound_by_hand_cuts_a_log() {
    // The player shapes the edge itself: hammerstone blows knap a chert core
    // (Strike, the player's own action), and the flake that comes off carries
    // the keen margin its shape gives it — an edge 3 cm long at knapping's
    // angle, sharp to half the rock's grain, named by no recipe. Taken and
    // bound by hand onto the kit haft with its bast (Grab, Stow, Fasten) it
    // cuts the log through actual contact; the blunt cobble bound the same
    // way removes nothing (the file's negative control).
    let (mut w, ada, id, _at, _way) = log_and_ada();
    let feet = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, feet);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let core = crate::world::making_tests::put_down(
        &mut w,
        ada,
        east,
        creeer_sim::items::Item::Piece(
            creeer_sim::items::Piece::solid(
                "chert",
                2580.0,
                creeer_sim::items::Form::Lump {
                    size: DVec3::new(0.14, 0.10, 0.06),
                },
            ),
            Vec::new(),
        ),
    );
    let hammer = creeer_sim::items::Item::Piece(
        creeer_sim::items::Piece::solid(
            "basalt",
            2900.0,
            creeer_sim::items::Form::Lump {
                size: DVec3::new(0.10, 0.08, 0.06),
            },
        ),
        Vec::new(),
    );
    w.put_in_hands(ada, hammer).unwrap();
    wait(&mut w, ada, 60);
    for _ in 0..4 {
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        let target = crate::world::making_tests::aim(&w, core);
        let struck = w.apply(
            &Command::Strike {
                target,
                started: now,
            },
            Some(ada),
        );
        if struck.is_err() {
            println!("a blow refused: {struck:?}");
        }
        wait(&mut w, ada, 200);
    }
    w.apply(&Command::Drop, Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    let (flake, ext) =
        crate::world::making_tests::thin_solid(&w, "chert", core).expect("a flake solid");
    println!("knapped flake ext {ext:?}");
    let keen = crate::world::making_tests::solid_edge(&w, flake).expect("the flake's edge");
    assert!(
        (keen.angle - creeer_sim::making::FLAKE_ANGLE).abs() < 1e-12,
        "the player-shaped edge is keen: {} rad",
        keen.angle
    );
    assert!(
        (1e-9..=1e-5).contains(&keen.radius),
        "sharp to half the grain: {} m",
        keen.radius
    );
    // Bind it by hand onto the kit haft with the kit bast, through player actions.
    let bast = drop_kit_named(&mut w, ada, "bast strip", DVec3::new(0.0, 0.0, 0.4));
    grab(&mut w, ada, bast);
    w.apply(&Command::Stow(None), Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    let haft = drop_kit_named(&mut w, ada, "axe haft", DVec3::new(-0.3, 0.0, 0.0));
    grab(&mut w, ada, haft);
    wait(&mut w, ada, 30);
    let c = w.world.bodies[w.index(flake).unwrap()].structure.position[0];
    let up2 = character::plumb(&w.world, c);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    w.apply(
        &Command::Fasten {
            target: Target {
                body: Some(flake),
                at: c + up2 * 0.05,
                seen,
            },
            fastener: "bast_lashing".into(),
        },
        Some(ada),
    )
    .unwrap();
    wait(&mut w, ada, 600);
    assert!(
        w.carried(ada).is_some(),
        "the bound flake axe never came: {:?}",
        w.take_notes()
    );
    haft_across_grain(&mut w, ada, id);
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up3 = pos.normalize();
    let to_ada = (me - pos).reject_from(up3).normalize();
    let side = pos + to_ada * 0.15;
    let before = w.solids.bodies[&id].volume();
    strike_once(&mut w, ada, Some(id), side);
    let removed = before - w.solids.bodies[&id].volume();
    let notes = w.take_notes();
    println!("player-shaped flake axe removed {removed:.3e} {notes:?}");
    assert!(removed > 0.0, "the player-shaped edge cut nothing");
    assert!(
        !notes
            .iter()
            .any(|(_, n)| n.contains("nothing sharp") || n.contains("bruised")),
        "the edge bit: {notes:?}"
    );
}
