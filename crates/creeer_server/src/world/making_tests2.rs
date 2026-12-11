//! Making by hand in the world (continued from making_tests, W3-5): granite crumbles
//! to grit, a soft stick only bruises, repeated held blows work one face.

use super::making_tests::{
    ada, aim, items_mass, lump, put_down, solid_edge, strike, thin_solid, wait,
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
    let promoted = w.ensure_solid(core).expect("the core promotes").0.mass();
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
        (kept - promoted).abs() < 1e-9 * promoted,
        "grit + core kept: {kept} against promoted {promoted}"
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
    let promoted = w.ensure_solid(core).expect("the core promotes").0.mass();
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
    // Measured on the promoted solid: 1.3% over three blows (the band
    // is the former piece-mass band rescaled by promotion's volume).
    let lost = (promoted - after) / promoted;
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
