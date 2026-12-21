//! Further percussion spark deposit tests (brief requirement 2), split from
//! `ignition_tests.rs` for the 400-line limit: multi-receiver budgeting, a
//! combustible solid receiver, and zero-energy no-ops.

use super::*;
use creeer_sim::items::{Bulk, Item};
use creeer_sim::solid::SolidBody;

fn steel_head(w: &ServerWorld) -> super::locked_head::LockedHead {
    let law = w
        .items
        .densities
        .as_ref()
        .expect("densities")
        .law("steel_hardened")
        .expect("head steel");
    super::locked_head::LockedHead {
        entity: None,
        profile: creeer_sim::items::ContactProfile::Blunt { tip_radius: 0.01 },
        hardness_pa: law.hardness,
        material: "steel_hardened".into(),
        edge_axis_piece: DVec3::ZERO,
        mark_style: None,
    }
}

/// A chert lump solid at `at`.
fn chert_lump(w: &mut ServerWorld, at: DVec3) -> EntityId {
    let solid = SolidBody::from_base(
        creeer_sim::solid::SolidBase::Lump {
            half: DVec3::splat(0.10),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "chert",
        2600.0,
        None,
    );
    let body = super::solids::body_for_solid(
        &solid,
        at,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
    .expect("chert body");
    let id = w.add_unlifted(body);
    w.solids.bodies.insert(id, solid);
    id
}

/// A charcoal_wood bulk heap at `at`.
fn fuel_heap(w: &mut ServerWorld, at: DVec3, mass: f64) -> EntityId {
    let d = w.items.densities.clone().expect("densities");
    let row = d.material("charcoal_wood").expect("charcoal row").clone();
    let bulk = Bulk::of(&row, mass, 293.15);
    let id = w.add_item(Item::Bulk(bulk.clone()), at, false);
    w.items.bodies.insert(id, Item::Bulk(bulk));
    id
}

#[test]
fn two_fuel_heaps_share_the_spark_budget_within_it() {
    let mut w = super::tests::world();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = feet + east * 0.5 + up * 0.2;
    let id = chert_lump(&mut w, at);
    let a = fuel_heap(&mut w, at + east * 0.15, 0.2);
    let b = fuel_heap(&mut w, at - east * 0.15, 0.2);
    let head = steel_head(&w);
    let cpos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    w.work_entity(None, id, (cpos + up * 0.4, -up), (3000000.0, 0.0, &head));
    let ta = match &w.items.bodies[&a] {
        Item::Bulk(x) => x.temperature,
        _ => 0.0,
    };
    let tb = match &w.items.bodies[&b] {
        Item::Bulk(x) => x.temperature,
        _ => 0.0,
    };
    println!("two heaps {ta} K {tb} K");
    assert!((ta - tb).abs() < 1e-9, "equal shares ({ta} vs {tb})");
    assert!(ta > 293.15 && tb > 293.15, "both heaps sparked");
    let d = w.items.densities.clone().expect("d");
    let row = d.material("charcoal_wood").expect("row");
    let cp = row.specific_heat.at(293.15);
    let gained = 0.2 * cp * ((ta - 293.15) + (tb - 293.15));
    println!("two heaps gained {gained} of budget 120000");
    assert!(gained <= 120000.0 * 1.000001, "over budget {gained}");
}

#[test]
fn sparks_book_surface_joules_on_a_nearby_combustible_solid() {
    let mut w = super::tests::world();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = feet + east * 0.5 + up * 0.2;
    let id = chert_lump(&mut w, at);
    let solid = creeer_sim::solid::SolidBody::from_base(
        creeer_sim::solid::SolidBase::Lump {
            half: DVec3::splat(0.05),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "oak_green",
        1000.0,
        None,
    );
    let body = super::solids::body_for_solid(
        &solid,
        at + east * 0.15,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
    .expect("fuel body");
    let fuel = w.add_unlifted(body);
    w.solids.bodies.insert(fuel, solid);
    let head = steel_head(&w);
    let cpos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let before = w.solids.bodies[&fuel].heat.surface_k;
    w.work_entity(None, id, (cpos + up * 0.4, -up), (3000000.0, 0.0, &head));
    let after = w.solids.bodies[&fuel].heat.surface_k;
    println!("fuel solid surface {before} K -> {after} K");
    assert!(after > before + 1.0, "the solid received spark heat");
}

#[test]
fn zero_energy_sparks_nothing() {
    let mut w = super::tests::world();
    let feet = w.ground_under(w.spawn());
    let east_dir = creeer_terrain::geology::deposits::tangent_frame(feet.normalize()).0;
    let at = feet + east_dir * 0.5;
    let fuel = fuel_heap(&mut w, at, 0.2);
    w.deposit_strike_sparks("steel_hardened", "chert", 0.0, at);
    w.deposit_strike_sparks("steel_hardened", "chert", -5.0, at);
    let t1 = match &w.items.bodies[&fuel] {
        Item::Bulk(b) => b.temperature,
        _ => 0.0,
    };
    assert_eq!(t1, 293.15, "zero energy sparks nothing");
}
