//! Server player-pouring tests (G3.2): `Command::Pour` tips the held vessel,
//! the melt leaves over the lowest point of its rim, falls freely under
//! gravity into the open vessel or mould under it; misses spill onto the
//! floor or the thing below as solid metal, mass and energy conserved.

use super::super::item_bodies::body_of;
use super::super::tests::world;
use super::super::trees_tests::{put, wait};
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{AvatarInput, Command, Hold};
use super::super::tools_items_tests3::steer_held_turn;
use creeer_sim::items::kit::Densities;
use creeer_sim::items::pool::LiquidPool;
use creeer_sim::items::{Bulk, Form, Item, Piece};

fn bronze_bulk(mass: f64, temperature_k: f64, densities: &Densities) -> Bulk {
    LiquidPool::from_element_masses(
        &[
            ("copper_c11000".to_owned(), 0.9 * mass),
            ("tin_white".to_owned(), 0.1 * mass),
        ],
        temperature_k,
        densities.materials(),
    )
    .expect("bronze pool forms")
    .into_bulk()
}

fn spawn_hollow(
    w: &mut ServerWorld,
    material: &str,
    size: DVec3,
    wall: f64,
    at: DVec3,
    charge: Option<Bulk>,
) -> EntityId {
    let densities = w.items.densities.clone().expect("densities loaded");
    let rho = densities.of(material).expect("material density");
    let mut piece = Piece::solid(material, rho, Form::Block { size });
    piece.wall = wall;
    let inside = charge.map(Item::Bulk).into_iter().collect();
    let item = Item::Piece(piece, inside);
    let body = body_of(&item, at, Some(&densities));
    let id = w.add_unlifted(body);
    w.items.bodies.insert(id, item);
    id
}

fn spawn_solid_block(w: &mut ServerWorld, material: &str, size: DVec3, at: DVec3) -> EntityId {
    let densities = w.items.densities.clone().expect("densities loaded");
    let rho = densities.of(material).expect("material density");
    let piece = Piece::solid(material, rho, Form::Block { size });
    let item = Item::Piece(piece, Vec::new());
    let body = body_of(&item, at, Some(&densities));
    let id = w.add_unlifted(body);
    w.items.bodies.insert(id, item);
    id
}

fn hold(w: &mut ServerWorld, who: EntityId, item_id: EntityId) {
    let idx = w.index(item_id).expect("item body exists");
    let pos = w.world.bodies[idx].structure.position[0];
    w.take_hold(who, (idx, 0), pos)
        .expect("player grabs vessel");
}



fn contained_mass(w: &ServerWorld, id: EntityId) -> f64 {
    match w.items.bodies.get(&id) {
        Some(Item::Piece(_, inside)) => inside.iter().map(Item::mass).sum(),
        _ => 0.0,
    }
}

fn contained_enthalpy(w: &ServerWorld, id: EntityId, densities: &Densities) -> f64 {
    match w.items.bodies.get(&id) {
        Some(Item::Piece(_, inside)) => inside
            .iter()
            .filter_map(|i| match i {
                Item::Bulk(b) if b.mass > 0.0 => {
                    LiquidPool::from_bulk(b.clone()).enthalpy_j(densities.materials())
                }
                _ => None,
            })
            .sum(),
        _ => 0.0,
    }
}

#[test]
fn player_pours_molten_bronze_into_bar_mould_and_solidifies_real_casting() {
    let mut w = world();
    let densities = w.items.densities.clone().expect("densities loaded");
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);

    // Cu-Sn-10 bronze at 1350 K: wholly liquid (phase_fraction_solid == 0.0).
    let charge_kg = 0.50;
    let charge = bronze_bulk(charge_kg, 1350.0, &densities);
    assert!(
        charge.phase_fraction_solid < 0.01,
        "1350 K Cu-Sn-10 bronze must be molten (solid fraction {}), got {}",
        charge.phase_fraction_solid,
        charge.phase_fraction_solid
    );
    let crucible = spawn_hollow(
        &mut w,
        "fired_clay",
        DVec3::splat(0.09),
        0.008,
        feet + east * 0.45 + up * 0.75,
        Some(charge.clone()),
    );
    if let Some(Item::Piece(_, inside)) = w.items.bodies.get(&crucible) {
    }
    hold(&mut w, ada, crucible);
    if let Some(Item::Piece(_, inside)) = w.items.bodies.get(&crucible) {
    }
    // Tip the pot: the melt must leave over its rim's lowest point.
    let idx = w.index(crucible).expect("body");
    let upright0 = w.world.bodies[idx].structure.orientation[0];
    let open0 = upright0 * DVec3::Y;
    let dir = (up * (-0.9) + east * 0.3).normalize();
    let arc = DQuat::from_rotation_arc(open0, dir);
    let tilt_turn = arc * upright0;
    steer_held_turn(&mut w, ada, tilt_turn, 10);
    if let Some(Item::Piece(_, inside)) = w.items.bodies.get(&crucible) {
    }


    // Where the stream lands: the mould goes under that point.
    let s = &w.world.bodies[idx].structure;
    let centre = s.position[0];
    let upv = character::plumb(&w.world, centre);
    let inner = crate::world::pour_cmd::inner_dims(&w.items.bodies[&crucible]).unwrap();
    let liquid_m3 = charge.mass / charge.bulk_density;
    let st = crate::world::pour_geo::pour_stream(
        centre,
        s.orientation[0],
        inner,
        liquid_m3,
        upv,
        0.8,
        9.80665,
    )
    .expect("tilted pot spills");
    let (landing, _) = w.stream_landing(&st, upv, 9.80665, idx, crucible, w.index(ada).unwrap());
    let bar_mould = spawn_hollow(
        &mut w,
        "fired_clay",
        DVec3::new(0.30, 0.08, 0.08),
        0.008,
        DVec3::new(landing.x, landing.y + 0.04, landing.z),
        None,
    );

    let mass_before = contained_mass(&w, crucible) + contained_mass(&w, bar_mould);
    let enthalpy_before = contained_enthalpy(&w, crucible, &densities)
        + contained_enthalpy(&w, bar_mould, &densities);

    if let Some(Item::Piece(_, inside)) = w.items.bodies.get(&crucible) {
    }
    // Single partial pour pulse conserves mass and enthalpy exactly.
    w.apply(&Command::Pour { target: bar_mould }, Some(ada))
        .expect("first pour pulse succeeds");

    let partial_src = contained_mass(&w, crucible);
    let partial_dst = contained_mass(&w, bar_mould);
    assert!(partial_dst > 0.0 && partial_src > 0.0, "partial pour split");
    assert!(
        ((partial_src + partial_dst) - mass_before).abs() < 1e-12,
        "partial pour mass conserved: {mass_before} -> {}",
        partial_src + partial_dst
    );
    let partial_h = contained_enthalpy(&w, crucible, &densities)
        + contained_enthalpy(&w, bar_mould, &densities);
    assert!(
        (partial_h - enthalpy_before).abs() <= 1e-6 * enthalpy_before.max(1.0),
        "partial pour enthalpy conserved: {enthalpy_before} -> {partial_h}"
    );
    let notes = w.take_notes();
    assert!(
        notes
            .iter()
            .any(|(who, text)| *who == ada && !text.contains('%')),
        "plain-English note without percentage: {notes:?}"
    );

    if let Some(Item::Piece(_, inside)) = w.items.bodies.get(&crucible) {
    }
    // Continue pouring until the mould is full or the crucible empties.
    let mut pulses = 1;
    while pulses < 120 {
        match w.apply(&Command::Pour { target: bar_mould }, Some(ada)) {
            Ok(()) => pulses += 1,
            Err(_) => break,
        }
    }
    let poured_kg = contained_mass(&w, bar_mould);
    let remaining_kg = contained_mass(&w, crucible);
    assert!(poured_kg > 0.2, "substantial metal poured: {poured_kg} kg");
    assert!(
        ((poured_kg + remaining_kg) - mass_before).abs() < 1e-12,
        "total pour mass conserved: {mass_before} -> {}",
        poured_kg + remaining_kg
    );
    let final_h = contained_enthalpy(&w, crucible, &densities)
        + contained_enthalpy(&w, bar_mould, &densities);
    assert!(
        (final_h - enthalpy_before).abs() <= 1e-6 * enthalpy_before.max(1.0),
        "total pour enthalpy conserved: {enthalpy_before} -> {final_h}"
    );
    assert!(
        w.casting_member(bar_mould),
        "poured molten mould must be active in hot_site_cast"
    );

    // Cool through hot_casts_step until the bronze freezes into a real SolidBody.
    let mut born = None;
    for _ in 0..6000 {
        w.hot_casts_step(0.1);
        if let Some((id, solid)) = w
            .solids
            .bodies
            .iter()
            .find(|(_, s)| s.material.starts_with("Cu-Sn"))
        {
            born = Some((*id, solid.clone()));
            break;
        }
    }
    let (_born_id, casting) = born.expect("bar_mould cooled into a Cu-Sn SolidBody");
    assert!(
        (casting.mass() - poured_kg).abs() < 1e-6 * poured_kg.max(1.0),
        "cast mass matches poured mass: {} vs {poured_kg}",
        casting.mass()
    );
    let law = densities
        .law_for_solid(&casting)
        .expect("cast SolidBody synthesizes real alloy MatterLaw");
    assert!(law.yield_strength > 50.0e6 && law.ultimate > law.yield_strength);
}


#[test]
fn pour_refuses_frozen_until_tilted_and_over_the_mould() {
    let mut w = world();
    let densities = w.items.densities.clone().expect("densities loaded");
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);

    // 1. Cold solid metal refuses: frozen in the pot, nothing moves.
    let cold_charge = bronze_bulk(0.4, 293.15, &densities);
    assert_eq!(cold_charge.phase_fraction_solid, 1.0);
    let cold_crucible = spawn_hollow(
        &mut w,
        "fired_clay",
        DVec3::splat(0.09),
        0.008,
        feet + east * 0.45 + up * 0.75,
        Some(cold_charge),
    );
    let bar_mould = spawn_hollow(
        &mut w,
        "fired_clay",
        DVec3::new(0.30, 0.08, 0.08),
        0.008,
        feet + east * 0.65 + up * 0.04,
        None,
    );
    hold(&mut w, ada, cold_crucible);
    let err = w
        .apply(&Command::Pour { target: bar_mould }, Some(ada))
        .expect_err("cold solid must refuse to pour");
    assert!(err.contains("frozen in the pot"), "unexpected refusal: {err}");
    assert_eq!(contained_mass(&w, bar_mould), 0.0);
    assert!((contained_mass(&w, cold_crucible) - 0.4).abs() < 1e-12);
    w.let_go(ada);

    // 2. Molten but upright: not tilted, nothing moves.
    let hot_crucible = spawn_hollow(
        &mut w,
        "fired_clay",
        DVec3::splat(0.09),
        0.008,
        feet + east * 0.45 + up * 0.75,
        Some(bronze_bulk(0.4, 1400.0, &densities)),
    );
    hold(&mut w, ada, hot_crucible);
    let err = w
        .apply(&Command::Pour { target: bar_mould }, Some(ada))
        .expect_err("upright pot must refuse");
    assert!(err.contains("not tilted"), "unexpected refusal: {err}");
    assert_eq!(contained_mass(&w, bar_mould), 0.0);
    assert!((contained_mass(&w, hot_crucible) - 0.4).abs() < 1e-12);

    // 3. Tilted but held away from any mould: not over the mould, nothing moves.
    let idx = w.index(hot_crucible).expect("body");
    let upright0 = w.world.bodies[idx].structure.orientation[0];
    let open0 = upright0 * DVec3::Y;
    let dir = (up * (-0.9) + east * 0.3).normalize();
    let arc = DQuat::from_rotation_arc(open0, dir);
    let tilt_turn = arc * upright0;
    steer_held_turn(&mut w, ada, tilt_turn, 10);
    let far_mould = spawn_hollow(
        &mut w,
        "fired_clay",
        DVec3::new(0.30, 0.08, 0.08),
        0.008,
        feet + east * 6.0 + up * 0.04,
        None,
    );
    let err = w
        .apply(&Command::Pour { target: far_mould }, Some(ada))
        .expect_err("away from the mould must refuse");
    assert!(err.contains("not over the mould"), "unexpected refusal: {err}");
    assert_eq!(contained_mass(&w, far_mould), 0.0);
    assert!((contained_mass(&w, hot_crucible) - 0.4).abs() < 1e-12);
    // 4. A cavity that fills refuses cleanly with zero mass lost or created.
    let idx2 = w.index(hot_crucible).expect("body");
    let s2 = &w.world.bodies[idx2].structure;
    let centre2 = s2.position[0];
    let upv2 = character::plumb(&w.world, centre2);
    let inner2 = crate::world::pour_cmd::inner_dims(&w.items.bodies[&hot_crucible]).unwrap();
    let st2 = crate::world::pour_geo::pour_stream(
        centre2,
        s2.orientation[0],
        inner2,
        0.4 / 8000.0,
        upv2,
        0.8,
        9.80665,
    )
    .expect("tilted pot spills");
    let (landing2, _) = w.stream_landing(&st2, upv2, 9.80665, idx2, hot_crucible, w.index(ada).unwrap());
    let tiny_mould = spawn_hollow(
        &mut w,
        "fired_clay",
        DVec3::splat(0.04),
        0.005,
        DVec3::new(landing2.x, landing2.y + 0.02, landing2.z),
        None,
    );
    for _ in 0..80 {
        if w.apply(&Command::Pour { target: tiny_mould }, Some(ada)).is_err() {
            break;
        }
    }
    let full_err = w
        .apply(&Command::Pour { target: tiny_mould }, Some(ada))
        .expect_err("full mould must refuse");
    assert!(full_err.contains("full"), "unexpected refusal: {full_err}");
    assert!(
        ((contained_mass(&w, hot_crucible) + contained_mass(&w, tiny_mould)) - 0.4).abs() < 1e-12,
        "mass strictly conserved after cavity fills"
    );
}


#[test]
fn a_miss_spills_onto_the_floor_as_solid_metal() {
    let mut w = world();
    let densities = w.items.densities.clone().expect("densities loaded");
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let charge_kg = 0.50;
    let charge = bronze_bulk(charge_kg, 1400.0, &densities);
    let mould = spawn_hollow(
        &mut w,
        "fired_clay",
        DVec3::new(0.5, 0.05, 0.5),
        0.008,
        feet + east * 0.65 + up * 0.03,
        None,
    );
    let mouldpos = w.world.bodies[w.index(mould).unwrap()].structure.position[0];
    let crucible = spawn_hollow(
        &mut w,
        "fired_clay",
        DVec3::splat(0.09),
        0.008,
        mouldpos + up * 0.4,
        Some(charge.clone()),
    );
    hold(&mut w, ada, crucible);
    let idx = w.index(crucible).expect("body");
    let upright0 = w.world.bodies[idx].structure.orientation[0];
    let open0 = upright0 * DVec3::Y;
    let dir = east.normalize();
    let arc = DQuat::from_rotation_arc(open0, dir);
    let tilt_turn = arc * upright0;
    steer_held_turn(&mut w, ada, tilt_turn, 10);
    let dropped_before = w.heat_live.friction.dropped_j;
    let solids_before: Vec<EntityId> = w.solids.bodies.keys().copied().collect();
    let err = w.apply(&Command::Pour { target: mould }, Some(ada));
    assert!(err.is_ok(), "miss pours onto the floor: {err:?}");
    let spilled_ids: Vec<EntityId> = w
        .solids
        .bodies
        .keys()
        .copied()
        .filter(|id| !solids_before.contains(id))
        .collect();
    assert!(!spilled_ids.is_empty(), "the miss stayed as solid metal");
    let spill_mass: f64 = spilled_ids
        .iter()
        .map(|id| w.solids.bodies[id].mass())
        .sum();
    assert!(spill_mass > 0.0, "spilled metal has mass");
    assert!(
        ((contained_mass(&w, crucible) + spill_mass) - charge_kg).abs() < 1e-9,
        "spill mass conserved"
    );
    assert!(
        w.heat_live.friction.dropped_j > dropped_before,
        "the spill lost its heat where it landed"
    );
}
