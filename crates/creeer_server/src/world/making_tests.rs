//! Making by hand in the world (G1.6d, ADR-0030): a hammerstone's blow knaps a chert core lying
//! before the player (a flake beside it, no mass lost), bark is stripped into a pocket, a head is
//! bound to the haft in the hands, and a made axe whose binding a blow overcomes comes apart.

use super::tests::world;
use super::*;
use creeer_net::message::Target;
use creeer_sim::items::{Form, Item, Piece};

fn wait(w: &mut ServerWorld, ada: EntityId, n: u32) {
    for _ in 0..n {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
}

fn centre(w: &ServerWorld, id: EntityId) -> DVec3 {
    w.world.bodies[w.index(id).unwrap()].structure.position[0]
}

/// Ada standing, and a point on the ground `metres` before her (east).
fn ada() -> (ServerWorld, EntityId, DVec3) {
    let mut w = world();
    w.creative = false;
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let at = centre(&w, ada);
    let up = character::plumb(&w.world, at);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    (w, ada, east)
}

fn lump(material: &str, density: f64, size: DVec3) -> Item {
    Item::Piece(
        Piece::solid(material, density, Form::Lump { size }),
        Vec::new(),
    )
}

/// Puts `item` on the ground 0.9 m east of ada, settled; its id.
fn put_down(w: &mut ServerWorld, ada: EntityId, east: DVec3, item: Item) -> EntityId {
    put_at(w, ada, east * 0.9, item)
}

/// Puts `item` on the ground `off` from ada, settled; its id.
fn put_at(w: &mut ServerWorld, ada: EntityId, off: DVec3, item: Item) -> EntityId {
    let at = centre(w, ada);
    let up = character::plumb(&w.world, at);
    let id = w.add_item(item, w.ground_under(at + off) + up * 0.1, true);
    wait(w, ada, 60);
    id
}

/// The top of item body `id` as seen now.
fn aim(w: &ServerWorld, id: EntityId) -> Target {
    let body = &w.world.bodies[w.index(id).unwrap()];
    let c = centre(w, id);
    let up = character::plumb(&w.world, c);
    let half = body.shapes[0].1.extent(body.structure.orientation[0], up);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    Target {
        body: Some(id),
        at: c + up * half,
        seen,
    }
}

/// The mass of every item there is: bodies, solids, laid and pockets.
fn items_mass(w: &ServerWorld, ada: EntityId) -> f64 {
    let laid: f64 = w.items.laid.values().map(|(i, ..)| i.mass()).sum();
    let solids: f64 = w.solids.bodies.values().map(|s| s.mass()).sum();
    w.items.bodies.values().map(Item::mass).sum::<f64>() + laid + solids + w.load(ada)
}

/// The thin `material` solid a blow took off, if any: its id and its
/// extents, longest first (a flake is a third as thick as long).
fn thin_solid(
    w: &ServerWorld,
    material: &str,
    excluding: EntityId,
) -> Option<(EntityId, [f64; 3])> {
    w.solids
        .bodies
        .iter()
        .filter(|(id, s)| **id != excluding && s.material == material)
        .filter_map(|(id, s)| {
            let (lo, hi) = s.bounds()?;
            let mut e = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z];
            e.sort_by(|a, b| b.total_cmp(a));
            (e[2] < 0.35 * e[0]).then_some((*id, e))
        })
        .next()
}

/// The edge of solid `id` as a piece (its shape's edge, if any).
fn solid_edge(w: &ServerWorld, id: EntityId) -> Option<creeer_sim::items::Edge> {
    match w.solid_piece(id)? {
        Item::Piece(p, _) => p.edge,
        _ => None,
    }
}

/// Ada strikes `id` with what her hands hold, and the blow falls.
fn strike(w: &mut ServerWorld, ada: EntityId, id: EntityId) {
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    let target = aim(w, id);
    w.apply(
        &Command::Strike {
            target,
            started: now,
        },
        Some(ada),
    )
    .unwrap();
    wait(w, ada, 70);
}

#[test]
fn a_hammerstones_blow_takes_a_flake_off_a_chert_core_and_loses_no_mass() {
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
    // Conservation is measured from the promoted solid: promoting a
    // piece to its lump cells re-measures its volume (the faceted lump
    // against the ellipsoid form), a jump that precedes any chip.
    let promoted = w.ensure_solid(core).expect("the core promotes").0.mass();
    strike(&mut w, ada, core);
    assert!(w.index(core).is_some(), "the core survives the blow");
    assert!(w.solids.bodies.contains_key(&core), "as a solid now");
    let (flake_id, ext) = thin_solid(&w, "chert", core).expect("a flake solid");
    assert!((0.02..=0.07).contains(&ext[0]), "a flake {} m long", ext[0]);
    let flake_mass = w.solids.bodies[&flake_id].mass();
    assert!(
        (0.001..=0.100).contains(&flake_mass),
        "a flake of {flake_mass} kg"
    );
    let kept = w.solids.bodies[&core].mass() + flake_mass;
    assert!(
        (kept - promoted).abs() < 1e-9 * promoted,
        "flake + core kept: {kept} against promoted {promoted}"
    );
    // Both keep an edge as pieces: the flake keen, the core steep.
    let keen = solid_edge(&w, flake_id).expect("the flake's edge");
    assert!(
        (keen.angle - creeer_sim::making::FLAKE_ANGLE).abs() < 1e-12,
        "a flake edge of {} rad",
        keen.angle
    );
    let steep = solid_edge(&w, core).expect("the core's edge");
    assert!(
        (steep.angle - creeer_sim::making::CORE_ANGLE).abs() < 1e-12,
        "a core edge of {} rad",
        steep.angle
    );
}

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

#[test]
fn bark_strips_into_a_pocket_and_a_head_binds_to_the_haft() {
    let (mut w, ada, east) = ada();
    let branch = Item::Piece(
        Piece::solid(
            "spruce_c24",
            420.0,
            Form::Rod {
                radius: 0.02,
                length: 0.7,
            },
        ),
        Vec::new(),
    );
    w.put_in_hands(ada, branch).unwrap();
    wait(&mut w, ada, 30);
    let total = items_mass(&w, ada);
    w.apply(&Command::Strip, Some(ada)).unwrap();
    assert!(w.load(ada) > 0.0, "the strip is in a pocket");
    assert!((items_mass(&w, ada) - total).abs() < 1e-9 * total);
    let head = put_down(
        &mut w,
        ada,
        east,
        lump("chert", 2580.0, DVec3::new(0.12, 0.07, 0.03)),
    );
    let total = items_mass(&w, ada);
    w.apply(&Command::Bind(aim(&w, head)), Some(ada)).unwrap();
    let held = w.carried(ada).expect("the axe in hand");
    assert!(matches!(w.items.bodies[&held], Item::Made(_)));
    assert!(w.load(ada).abs() < 1e-15, "the strip went into the binding");
    assert!((items_mass(&w, ada) - total).abs() < 1e-9 * total);
    // With nothing left to bind with, refused.
    assert!(w.apply(&Command::Bind(aim(&w, held)), Some(ada)).is_err());
}

#[test]
fn a_made_axe_whose_binding_gives_comes_apart() {
    let (mut w, ada, east) = ada();
    let crate_ = put_at(
        &mut w,
        ada,
        east * 1.5,
        lump("granite", 2650.0, DVec3::new(0.35, 0.25, 0.2)),
    );
    let haft = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Rod {
            radius: 0.015,
            length: 0.6,
        },
    );
    let head = Piece::solid(
        "chert",
        2580.0,
        Form::Lump {
            size: DVec3::new(0.12, 0.07, 0.03),
        },
    );
    let binding = Piece::solid(
        "spruce_bast",
        600.0,
        Form::Block {
            size: DVec3::new(0.9, 0.02, 0.0015),
        },
    );
    let mut made = creeer_sim::making::bind(haft, head, binding, 20e6).unwrap();
    made.hold = 1.0; // As good as unbound.
    let parts = made.parts.len() + made.bindings.len();
    w.put_in_hands(ada, Item::Made(Box::new(made))).unwrap();
    wait(&mut w, ada, 60);
    // The expected total accounts promotion's re-measurement of the
    // crate (faceted lump cells against the ellipsoid form).
    let promoted = w.ensure_solid(crate_).expect("the crate promotes").0.mass();
    let total = items_mass(&w, ada) - w.items.bodies[&crate_].mass() + promoted;
    strike(&mut w, ada, crate_);
    assert!(w.carried(ada).is_none(), "it fell apart in the hands");
    assert!(!w.items.bodies.values().any(|i| matches!(i, Item::Made(_))));
    // (The granite crumbled a little too, beside it.)
    assert!(w.items.laid.len() >= parts, "its pieces lie there");
    assert!((items_mass(&w, ada) - total).abs() < 1e-9 * total);
}

#[test]
fn a_flake_lying_where_it_fell_binds_onto_a_stick_and_a_strip_is_no_head() {
    let (mut w, ada, east) = ada();
    // A flake knapped off a chert core: it lies on the ground (laid, not a body).
    let core = put_down(
        &mut w,
        ada,
        east,
        lump("chert", 2580.0, DVec3::new(0.14, 0.10, 0.06)),
    );
    let hammer = lump("basalt", 2900.0, DVec3::new(0.10, 0.08, 0.06));
    w.put_in_hands(ada, hammer).unwrap();
    wait(&mut w, ada, 60);
    strike(&mut w, ada, core);
    let (flake, _) = thin_solid(&w, "chert", core).expect("a flake solid lies there");
    // A stick in the hands, a strip lying beside.
    w.apply(&Command::Drop, Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    let stick = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Rod {
            radius: 0.015,
            length: 0.6,
        },
    );
    w.put_in_hands(ada, Item::Piece(stick, Vec::new())).unwrap();
    let strip = Piece::solid(
        "spruce_bast",
        600.0,
        Form::Block {
            size: DVec3::new(0.9, 0.03, 0.0015),
        },
    );
    let at = centre(&w, ada);
    let strip = w.lay(
        Item::Piece(strip, Vec::new()),
        at + east * 0.6,
        creeer_math::glam::DQuat::IDENTITY,
    );
    wait(&mut w, ada, 30);
    // A strip is no head.
    let why = w.apply(&Command::BindLying(strip), Some(ada)).unwrap_err();
    assert!(why.contains("a head is a stone"), "{why}");
    let total = items_mass(&w, ada);
    w.apply(&Command::Bind(aim(&w, flake)), Some(ada)).unwrap();
    let held = w.carried(ada).expect("the tool in hand");
    assert!(matches!(w.items.bodies[&held], Item::Made(_)));
    assert!(!w.solids.bodies.contains_key(&flake), "the flake is bound");
    assert!(
        !w.items.laid.contains_key(&strip),
        "the strip is the binding"
    );
    assert!((items_mass(&w, ada) - total).abs() < 1e-9 * total);
    let notes = w.take_notes();
    assert!(
        notes.iter().any(|(_, n)| n.starts_with("bound:")),
        "{notes:?}"
    );
    assert!(
        w.drawn_parts(held).is_some_and(|p| p.len() == 2),
        "drawn as a haft and a head"
    );
    assert!(w.inventory(ada).hands.is_some_and(|h| h.word == "tool"));
}
