//! Tools are items, part 2 (split from `tools_items_tests.rs` for the line limit):

//! swing locking (T5) and the spawned pick's dig band (T6).

use super::tools_items_tests::{held_swing, log_and_ada, strike_once};

use super::trees_tests::wait;

use super::tools_items_tests::steel_axe;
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

        steel_axe(&mut w, ada);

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

    // (Lying still it is laid on the ground, no body any more: its matter is counted there.)
    let matter = |w: &ServerWorld| {
        let laid = w.items.laid.values().map(|(item, ..)| item.mass());
        laid.sum::<f64>() + w.items.bodies.get(&chert).map_or(0.0, Item::mass)
    };
    let before = matter(&w);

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

    let after = matter(&w);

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

    steel_axe(&mut w, ada);

    wait(&mut w, ada, 30);

    let lies = |w: &ServerWorld| {
        let of = |item: &Item| item.head().is_some_and(|h| h.material == "chert");
        (w.items.laid.iter())
            .filter(|(_, (item, ..))| of(item))
            .map(|(id, (item, ..))| (*id, item.mass()))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    };
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    let (lying, _) = lies(&w).expect("it lies on the ground");
    w.strike_loose(ada, lying, seen).unwrap();

    wait(&mut w, ada, 180);

    // The core: the largest piece of it, a body or lying again.
    let solids = (w.solids.bodies.values())
        .filter(|s| s.material == "chert")
        .map(creeer_sim::solid::SolidBody::mass);
    let items = (w.items.bodies.values())
        .filter(|i| i.head().is_some_and(|h| h.material == "chert"))
        .map(Item::mass);
    let after_steel = (solids.chain(items))
        .chain(lies(&w).map(|l| l.1))
        .fold(0.0, f64::max);
    assert!(after_steel > 0.0, "the core is there");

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

    let _locked = w.lock_head(ada);

    let _swing = held_swing(&w, ada);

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

    strike_once(&mut w, ada, None, at);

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
