//! Tools are items, part 3 (split from `tools_items_tests2.rs` for the line limit):
//! review blockers/minor 4 — drop-to-empty miss, locked-entity wear, unknown material.

use super::tools_items_tests::{held_swing, log_and_ada};
use super::trees_tests::wait;
use super::*;
use creeer_net::message::Target;
use creeer_sim::items::{Form, Item, Piece};

#[test]
fn a_tool_dropped_mid_raise_lands_no_blow() {
    // Blocker 2 (review): a tool dropped mid-raise must not cut — empty hands at
    // the blow miss, however the swing was locked when it began.
    let (mut w, ada, id, at, _way) = log_and_ada();
    w.apply(&Command::HandTool { tool: 2 }, Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    let before = w.solids.bodies[&id].volume();
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::Strike {
            target: Target {
                body: Some(id),
                at,
                seen: now,
            },
            started: now,
        },
        Some(ada),
    )
    .unwrap();
    w.apply(&Command::Drop, Some(ada)).unwrap();
    wait(&mut w, ada, 200);
    // (Blows/misses are last-tick only; the report tells the whole swing.)
    let reports = w.take_reports();
    assert!(
        reports.iter().any(|r| r.by == ada && r.missed),
        "the miss is told: {reports:?}"
    );
    assert_eq!(
        w.solids.bodies[&id].volume(),
        before,
        "the log was not cut by empty hands"
    );
}

#[test]
fn a_swap_wears_the_axe_not_the_stone() {
    // Blocker 3 (review): wear (and binding load) go to the entity locked at the
    // swing's start, never to whatever is carried at the blow.
    let (mut w, ada, id, at, _way) = log_and_ada();
    w.apply(&Command::HandTool { tool: 2 }, Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    let axe = w.carried(ada).expect("the axe in hand");
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::Strike {
            target: Target {
                body: Some(id),
                at,
                seen: now,
            },
            started: now,
        },
        Some(ada),
    )
    .unwrap();
    let due = {
        let swing = held_swing(&w, ada);
        #[allow(clippy::cast_precision_loss)]
        #[allow(clippy::cast_possible_truncation)] // ticks, not ages
        let d = (swing.to_blow() / DT).round() as u64;
        d + 5
    };
    w.apply(&Command::Drop, Some(ada)).unwrap();
    let stone_piece = Piece::solid(
        "chert",
        2580.0,
        Form::Lump {
            size: DVec3::new(0.1, 0.08, 0.06),
        },
    );
    w.put_in_hands(ada, Item::Piece(stone_piece, Vec::new()))
        .unwrap();
    let stone = w.carried(ada).expect("the stone in hand");
    wait(&mut w, ada, due);
    let axe_wear = w.items.bodies[&axe].head().expect("axe head").wear;
    let stone_wear = w.items.bodies[&stone].head().expect("stone head").wear;
    println!("axe wear {axe_wear:.2e}, stone wear {stone_wear:.2e}");
    assert!(axe_wear > 0.0, "the locked axe wore");
    assert_eq!(stone_wear, 0.0, "the stone in hand did not wear");
}

#[test]
fn a_tool_of_unknown_material_is_refused() {
    // Minor 4 (review): no silent hardness-0 fallback — a held head whose material
    // the packs do not know refuses the swing outright.
    let (mut w, ada, id, at, _way) = log_and_ada();
    let mystery = Piece::solid(
        "unobtainium",
        1000.0,
        Form::Lump {
            size: DVec3::new(0.1, 0.08, 0.06),
        },
    );
    w.put_in_hands(ada, Item::Piece(mystery, Vec::new()))
        .unwrap();
    wait(&mut w, ada, 30);
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    let refused = w.apply(
        &Command::Strike {
            target: Target {
                body: Some(id),
                at,
                seen: now,
            },
            started: now,
        },
        Some(ada),
    );
    let why = refused.expect_err("an unknown material refuses");
    assert!(why.contains("material"), "refused for its material: {why}");
}
