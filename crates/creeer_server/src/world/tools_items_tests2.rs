//! Tools are items, part 2 (split from `tools_items_tests.rs` for the line limit):

//! swing locking (T5) and the spawned pick's dig band (T6).

use super::tools_items_tests::{held_swing, log_and_ada};

use super::trees_tests::wait;

use super::*;

use creeer_net::message::Target;

use creeer_sim::items::{Form, Item, Piece};

#[test]

fn a_swapped_tool_does_not_change_a_swing_already_begun() {
    // T5 (locking half): strike a log, swap the axe for a stone before the blow

    // falls — the removed volume is bit-identical to the no-swap run, because

    // the swing's numbers and head locked when it began.

    let run = |swap: bool| -> f64 {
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

        let due = {
            let swing = held_swing(&w, ada);

            #[allow(clippy::cast_precision_loss)]
            #[allow(clippy::cast_possible_truncation)] // ticks, not ages
            let d = (swing.to_blow() / DT).round() as u64;

            d + 5
        };

        if swap {
            w.apply(&Command::Drop, Some(ada)).unwrap();

            let stone = Piece::solid(
                "chert",
                2580.0,
                Form::Lump {
                    size: DVec3::new(0.1, 0.08, 0.06),
                },
            );

            w.put_in_hands(ada, Item::Piece(stone, Vec::new())).unwrap();
        }

        wait(&mut w, ada, due);

        before - w.solids.bodies[&id].volume()
    };

    let control = run(false);

    let swapped = run(true);

    println!("removed control {control:.6e} m³, swapped {swapped:.6e} m³");

    assert!(control > 0.0, "the axe bit");

    // Locked, not bit-identical: the swing's energy and head are bit-identical

    // (asserted in strike_tests on the blow record), but the striker's own body

    // is perturbed at the 1e-4 level by carrying a different load during the

    // raise, which moves the aim by that much — real physics, measured 0.06 %.

    // A re-read head would move the removed volume by the stone/steel ratio.

    assert!(
        (swapped / control - 1.0).abs() < 0.01,
        "the swap changed the blow: {control} -> {swapped}"
    );
}

#[test]

fn a_blunt_stick_cannot_chip_chert() {
    // T5 (gate half): the held head is the only striker, and its material's

    // hardness gates the chip — a birch stick (40 MPa) on chert refuses, where

    // the same blow with the spawned steel axe (6 GPa) would be taken.

    let (mut w, ada, _id, _at, _way) = log_and_ada();

    let stick = Piece::solid(
        "birch_green",
        840.0,
        Form::Rod {
            radius: 0.018,

            length: 0.6,
        },
    );

    w.put_in_hands(ada, Item::Piece(stick, Vec::new())).unwrap();

    wait(&mut w, ada, 30);

    let feet = w.ground_under(w.spawn());

    let up = feet.normalize();

    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);

    let chert = w.add_item(
        Item::Piece(
            Piece::solid(
                "chert",
                2600.0,
                Form::Lump {
                    size: DVec3::new(0.2, 0.16, 0.12),
                },
            ),
            Vec::new(),
        ),
        feet + east * 0.2 + up * 0.1,
        false,
    );

    wait(&mut w, ada, 60);

    let before = w.items.bodies[&chert].mass();

    let centre = w.world.bodies[w.index(chert).unwrap()].structure.position[0];

    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;

    w.apply(
        &Command::Strike {
            target: Target {
                body: Some(chert),

                at: centre + up * 0.06,

                seen,
            },

            started: seen,
        },
        Some(ada),
    )
    .unwrap();

    wait(&mut w, ada, 180);

    let after = w.items.bodies.get(&chert).map_or(0.0, Item::mass);

    assert!(
        (after - before).abs() < 1e-12,
        "the chert came off whole: {before} -> {after}"
    );

    let notes = w.take_notes();

    assert!(
        notes.iter().any(|(_, n)| n.contains("too soft")),
        "refused for hardness: {notes:?}"
    );

    // The same blow with the spawned steel axe is taken (the gate is the head's

    // law, not the shape): the chert core chips smaller.

    w.apply(&Command::Drop, Some(ada)).unwrap();

    w.apply(&Command::HandTool { tool: 2 }, Some(ada)).unwrap();

    wait(&mut w, ada, 30);

    let centre = w.world.bodies[w.index(chert).unwrap()].structure.position[0];

    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;

    w.apply(
        &Command::Strike {
            target: Target {
                body: Some(chert),

                at: centre + up * 0.06,

                seen,
            },

            started: seen,
        },
        Some(ada),
    )
    .unwrap();

    wait(&mut w, ada, 180);

    let after_steel = w.items.bodies.get(&chert).map_or(0.0, Item::mass);

    assert!(
        after_steel < before,
        "steel chips the chert the stick could not: {before} -> {after_steel}"
    );
}

#[test]

fn a_spawned_pick_digs_in_the_catalogue_band() {
    // T6: one blow of the spawned pick breaks out within x0.5-2 of the catalogue

    // row's blow (3 mm point, 6 GPa head, its measured swing) — the tip is its

    // stated Point radius, so only the swing's effective-mass-at-the-point

    // arithmetic (item pieces vs measured row) moves the number.

    let (mut w, ada, _id, _at, _way) = log_and_ada();

    w.apply(&Command::HandTool { tool: 0 }, Some(ada)).unwrap();

    wait(&mut w, ada, 30);

    let locked = w.lock_head(ada).expect("the pick's head");

    let swing = held_swing(&w, ada);

    let feet = w.ground_under(w.spawn());

    let up = feet.normalize();

    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);

    let at = w.ground_under(feet + east * 1.2);

    // The catalogue row's blow on this ground, by the same dig law.

    let inside = at - up * 0.02;

    let (rock, _hit) = w
        .terrain
        .rock_deposit(inside)
        .expect("a rock under the spot");

    let rocks = &w.terrain.planet().geology.rocks;

    let r = &rocks.rocks[usize::from(rock)];

    let g = 9.81;

    let excavation = creeer_sim::dig::excavation_energy(r.strength, r.density, g);

    let ground = creeer_sim::dig::mean_hardness(rocks.hardnesses(rock));

    let solid = matches!(
        r.strength,
        creeer_terrain::geology::rocks::Strength::Solid { .. }
    );

    let recipe = &w.tools[0];

    let cat =
        creeer_sim::strike::swing_of(recipe.mass, recipe.gyration, recipe.carry, recipe.strike);

    let cat_energy = 0.5 * cat.mass * cat.speed * cat.speed;

    let cat_vol = creeer_sim::dig::dug(
        cat_energy,
        creeer_sim::dig::efficiency(recipe.tip, 6.0e9, ground, solid),
        excavation,
    );

    w.dig(ada, at, &swing, Some(&locked));

    let pit = w
        .digging
        .pits
        .get(&super::digging::spot(at))
        .expect("a pit");

    let ratio = pit.volume / cat_vol;

    println!(
        "pick blow: dug {:.3e} m³, catalogue {:.3e} m³, ratio {ratio:.2}",
        pit.volume, cat_vol
    );

    assert!(
        (0.5..=2.0).contains(&ratio),
        "ratio {ratio} outside the catalogue band (tip stated, swing derived)"
    );
}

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
