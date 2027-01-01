//! Making by hand in the world (continued from making_tests, W3-5): granite crumbles
//! to grit, a soft stick only bruises, repeated held blows work one face.

use super::making_tests::{
    ada, aim, graze_strike, items_mass, laid_bast_mass, lump, put_at, put_down, solid_edge, strike,
    thin_solid, wait,
};
use super::*;
use creeer_sim::items::{Form, Item, Piece};

#[test]
fn a_hammerstones_blow_crumbles_granite_to_grit_and_loses_no_mass() {
    let (mut w, ada, east) = ada();
    let core = put_down(
        &mut w,
        ada,
        east,
        lump("granite", 2650.0, DVec3::new(0.14, 0.10, 0.06)),
    );
    let hammer = lump("basalt", 2900.0, DVec3::new(0.10, 0.08, 0.06));
    w.put_in_hands(ada, hammer).unwrap();
    wait(&mut w, ada, 60);
    let struck = w.items.bodies[&core].mass();
    strike(&mut w, ada, core);
    assert!(w.solids.bodies.contains_key(&core), "the core survives");
    assert!(
        thin_solid(&w, "granite", core).is_none(),
        "granite comes off no flake"
    );
    let grit: f64 = (w.items.laid.values())
        .filter_map(|(i, ..)| match i {
            Item::Bulk(b) if b.composition.iter().any(|(m, _)| m == "granite") => Some(b.mass),
            _ => None,
        })
        .sum();
    assert!((0.001..=0.100).contains(&grit), "grit of {grit} kg");
    let kept = w.solids.bodies[&core].mass() + grit;
    assert!(
        (kept - struck).abs() < 1e-9,
        "grit + core kept: {kept} against struck {struck} (diff {:.3} kg)",
        kept - struck
    );
    // Coarse grains hold no margin: the crumbled core keeps no edge.
    assert!(
        solid_edge(&w, core).is_none(),
        "no edge on crumbled granite"
    );
}

#[test]
fn a_soft_stick_only_bruises_a_chert_core() {
    let (mut w, ada, east) = ada();
    let core = put_down(
        &mut w,
        ada,
        east,
        lump("chert", 2580.0, DVec3::new(0.14, 0.10, 0.06)),
    );
    let stick = Item::Piece(
        Piece::solid(
            "spruce_c24",
            420.0,
            Form::Rod {
                radius: 0.015,
                length: 0.6,
            },
        ),
        Vec::new(),
    );
    w.put_in_hands(ada, stick).unwrap();
    wait(&mut w, ada, 60);
    let before = w.items.bodies[&core].mass();
    let total = items_mass(&w, ada);
    strike(&mut w, ada, core);
    // The refusal emerges from the sizing's hardness gate against the
    // chert law: nothing is promoted, spawned or taken off.
    assert_eq!(w.items.bodies[&core].mass(), before, "bit-equal core mass");
    assert!(w.solids.bodies.is_empty(), "nothing became a solid");
    assert_eq!(items_mass(&w, ada), total, "bit-equal total mass");
    let notes = w.take_notes();
    assert!(
        notes.iter().any(|(_, n)| n.contains("too soft")),
        "told why: {notes:?}"
    );
}

#[test]
fn repeated_blows_work_one_face_of_the_core() {
    // A loose core struck full swing skitters and rolls (the blow's
    // impulse first, as for any free body): a knapper holds the core
    // fast — here Bob holds it while Ada strikes, as two players do.
    let (mut w, ada, east) = ada();
    let core = put_down(
        &mut w,
        ada,
        east,
        lump("chert", 2580.0, DVec3::new(0.14, 0.10, 0.06)),
    );
    let hammer = lump("basalt", 2900.0, DVec3::new(0.10, 0.08, 0.06));
    w.put_in_hands(ada, hammer).unwrap();
    wait(&mut w, ada, 60);
    let struck = w.items.bodies[&core].mass();
    // Bob joins and takes the core in his hands: both stand steered
    // (an unsteered avatar topples).
    let bob = w.avatar_of("bob");
    let wait_both = |w: &mut ServerWorld, n: u32| {
        for _ in 0..n {
            w.steer(ada, &AvatarInput::default());
            w.steer(bob, &AvatarInput::default());
            w.step();
        }
    };
    wait_both(&mut w, 30);
    w.apply(&Command::Grab(aim(&w, core)), Some(bob)).unwrap();
    wait_both(&mut w, 60);
    assert_eq!(w.carried(bob), Some(core), "bob holds the core");
    // Distance down a ray onto the struck face (from above the core's
    // centre): a uniform shrink cannot recess one face alone.
    let face_distance = |w: &ServerWorld| -> f64 {
        let solid = &w.solids.bodies[&core];
        let b = &w.world.bodies[w.index(core).unwrap()].structure;
        let (pos, turn) = (b.position[0], b.orientation[0]);
        let up = character::plumb(&w.world, pos);
        let origin_w = pos + up * 1.0;
        let local_o = turn.conjugate() * (origin_w - pos);
        let local_d = turn.conjugate() * (-up);
        solid
            .raycast(local_o, local_d, 3.0)
            .map_or(f64::INFINITY, |h| h.distance)
    };
    // Ada strikes the held core; both stand steered throughout.
    let strike_held = |w: &mut ServerWorld| {
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        let target = aim(w, core);
        w.apply(
            &Command::Strike {
                target,
                started: now,
            },
            Some(ada),
        )
        .unwrap();
        for _ in 0..160 {
            w.steer(ada, &AvatarInput::default());
            w.steer(bob, &AvatarInput::default());
            w.step();
        }
    };
    strike_held(&mut w);
    assert_eq!(w.carried(bob), Some(core), "bob still holds the core");
    let d1 = face_distance(&w);
    strike_held(&mut w);
    assert_eq!(w.carried(bob), Some(core), "bob still holds the core");
    strike_held(&mut w);
    let d3 = face_distance(&w);
    assert!(
        d3 - d1 >= 0.002,
        "the struck face recessed {:.3} m over three blows",
        d3 - d1
    );
    let after = w.solids.bodies[&core].mass();
    // Against the struck stone: flakes/grit go to the ground, so the core
    // alone loses their mass over three blows.
    let lost = (struck - after) / struck;
    assert!(
        (0.005..=0.20).contains(&lost),
        "three blows took {lost:.0}% of the core"
    );
    assert!(
        w.solids.bodies[&core].cells().len() <= 48,
        "cells kept bounded: {}",
        w.solids.bodies[&core].cells().len()
    );
}

#[test]
fn peeling_a_held_branch_by_a_strike_lays_its_own_bast() {
    // GS-14: a Strike aimed along the held branch peels it through the
    // generic graze sizing; each species lays its own bast (the hit law's
    // bark_material), mass whole to 1e-9 kg. A second strike at the same
    // patch peels nothing: the bark cells there are gone.
    for (wood, bast) in [
        ("spruce_green", "spruce_bast"),
        ("pine_green", "pine_bast"),
        ("birch_green", "birch_bast"),
        ("oak_green", "oak_bast"),
    ] {
        let (mut w, ada, _) = ada();
        let rho = w.items.densities.as_ref().unwrap().of(wood).unwrap();
        let branch = Item::Piece(
            Piece::solid(
                wood,
                rho,
                Form::Rod {
                    radius: 0.02,
                    length: 0.7,
                },
            ),
            Vec::new(),
        );
        let branch_mass = branch.mass();
        w.put_in_hands(ada, branch).unwrap();
        wait(&mut w, ada, 60);
        let held = w.carried(ada).expect("the branch in hand");
        let total = items_mass(&w, ada);
        graze_strike(&mut w, ada, held, 0.02);
        let notes = w.take_notes();
        assert!(
            notes.iter().any(|(_, n)| n == "a bark strip came off"),
            "{wood}: {notes:?}"
        );
        let laid = laid_bast_mass(&w, bast);
        assert!(laid > 0.0, "{wood}: its own bast {bast} laid, got {laid}");
        let kept = w
            .solids
            .bodies
            .get(&held)
            .map_or(0.0, creeer_sim::solid::SolidBody::mass);
        assert!(
            (kept + laid - branch_mass).abs() < 1e-9,
            "{wood}: branch kept {kept} kg + laid bast {laid} kg against {branch_mass} kg"
        );
        assert!(
            (items_mass(&w, ada) - total).abs() < 1e-9 * total,
            "{wood}: the ledger drifted by {} kg",
            items_mass(&w, ada) - total
        );
        assert_eq!(w.carried(ada), Some(held), "{wood}: still held");
        // The farming guard: the same graze at the peeled patch takes nothing.
        let before2 = items_mass(&w, ada);
        graze_strike(&mut w, ada, held, 0.02);
        assert!(
            (items_mass(&w, ada) - before2).abs() < 1e-12,
            "{wood}: a second graze at the peeled patch removed matter"
        );
        assert!(
            (laid_bast_mass(&w, bast) - laid).abs() < 1e-12,
            "{wood}: a second graze laid more bast"
        );
    }
}

#[test]
fn binding_a_head_to_a_haft_by_contact_holds_under_load() {
    // GS-14: fastening the aimed head with a lashing while a haft is in the
    // hands winds pocket bast about the contact in the timed queue (not
    // instantly), ending in the bind-split assembly; it holds its own blow.
    let (mut w, ada, east) = ada();
    let stick = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Rod {
            radius: 0.015,
            length: 0.6,
        },
    );
    w.put_in_hands(ada, Item::Piece(stick, Vec::new())).unwrap();
    wait(&mut w, ada, 30);
    let head = put_down(
        &mut w,
        ada,
        east,
        lump("chert", 2580.0, DVec3::new(0.12, 0.07, 0.03)),
    );
    let fasten_head = |w: &ServerWorld| Command::Fasten {
        target: aim(w, head),
        fastener: "bast_lashing".into(),
    };
    // No bast in the pockets: refused naming the law fact.
    let why = w.apply(&fasten_head(&w), Some(ada)).unwrap_err();
    assert!(why.contains("no bast"), "{why}");
    // A bast strip too short to wind twice: refused naming the metres.
    let short = Item::Piece(
        Piece::solid(
            "spruce_bast",
            600.0,
            Form::Block {
                size: DVec3::new(0.2, 0.02, 0.0015),
            },
        ),
        Vec::new(),
    );
    w.change_pockets(ada, |p| p[0].put(short).unwrap());
    let why = w.apply(&fasten_head(&w), Some(ada)).unwrap_err();
    assert!(why.contains("round twice"), "{why}");
    // Enough bast by mass in the pockets: the winding begins, not instantly done.
    let strip = Item::Piece(
        Piece::solid(
            "spruce_bast",
            600.0,
            Form::Block {
                size: DVec3::new(0.9, 0.03, 0.0015),
            },
        ),
        Vec::new(),
    );
    w.change_pockets(ada, |p| p[0].put(strip).unwrap());
    let total = items_mass(&w, ada);
    w.apply(&fasten_head(&w), Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    let held = w.carried(ada).expect("the haft still in hand");
    assert!(
        matches!(w.items.bodies[&held], Item::Piece(..)),
        "queued, not yet bound"
    );
    assert!(!w.solids.bodies.contains_key(&head) && w.index(head).is_some());
    wait(&mut w, ada, 600);
    let held = w.carried(ada).expect("the tool in hand");
    assert!(
        matches!(w.items.bodies[&held], Item::Made(_)),
        "bound by the contact: {:?}",
        w.take_notes()
    );
    assert!(w.load(ada).abs() < 1e-15, "the bast went into the winding");
    assert!(
        (items_mass(&w, ada) - total).abs() < 1e-9 * total,
        "the ledger drifted by {} kg",
        items_mass(&w, ada) - total
    );
    let Item::Made(made) = &w.items.bodies[&held] else {
        unreachable!()
    };
    let hold = made.hold;
    assert!(hold > 1000.0, "the winding holds {hold:.0} N");
    // It holds under load: a blow into a granite block does not tear it.
    let crate_ = put_at(
        &mut w,
        ada,
        east * 1.5,
        lump("granite", 2650.0, DVec3::new(0.35, 0.25, 0.2)),
    );
    strike(&mut w, ada, crate_);
    assert!(
        matches!(
            w.carried(ada).map(|h| &w.items.bodies[&h]),
            Some(Item::Made(_))
        ),
        "the binding held its blow of {hold:.0} N: {:?}",
        w.take_notes()
    );
}
