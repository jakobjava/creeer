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
    assert!(gained <= 120000.0 * (1.0 + 1e-9), "over budget {gained}");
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

#[test]
fn glowing_ember_touching_charcoal_conducts_to_ignition_conserving_joules() {
    let mut w = super::tests::world();
    let spawn = w.spawn();
    let up = spawn.normalize();
    let feet = w.ground_under(spawn);
    let densities = w.items.densities.clone().expect("densities");
    let wood = densities.material("spruce_c24").expect("wood row").clone();
    let charcoal = densities
        .material("charcoal_wood")
        .expect("charcoal row")
        .clone();
    let solid = SolidBody::from_base(
        creeer_sim::solid::SolidBase::Box {
            half: DVec3::splat(0.12),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "spruce_c24",
        wood.density,
        None,
    );
    let body = super::solids::body_for_solid(
        &solid,
        feet + up * 0.12,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
    .expect("ember body");
    let eid = w.add_unlifted(body);
    w.solids.bodies.insert(eid, solid);
    w.solids.bodies.get_mut(&eid).unwrap().heat =
        creeer_sim::heat_state::SolidHeat::uniform(1200.0);
    let mut bulk = Bulk::of(&charcoal, 0.2, 293.15);
    bulk.grain = 0.03;
    let item = Item::Bulk(bulk.clone());
    let hbody = super::item_bodies::body_of(&item, feet + up * 0.239, w.items.densities.as_ref());
    let hid = w.add_unlifted(hbody);
    w.items.bodies.insert(hid, item);
    let i = w.index(eid).expect("ember body indexed");
    let j = w.index(hid).expect("heap body indexed");
    assert!(
        w.world
            .touches_body(i, j, w.heat_live.defaults.contact_margin_m),
        "the glowing solid touches the heap"
    );
    let ignition = charcoal
        .reaction
        .as_ref()
        .expect("charcoal reaction")
        .ignition_surface;
    let t0 = match &w.items.bodies[&hid] {
        Item::Bulk(b) => b.temperature,
        _ => panic!("heap"),
    };
    let s0 = w.solids.bodies[&eid].heat.surface_k;
    let mut calls = 0;
    loop {
        let t = match &w.items.bodies[&hid] {
            Item::Bulk(b) => b.temperature,
            _ => panic!("heap"),
        };
        if t >= ignition - 1e-9 || calls >= 4000 {
            break;
        }
        w.transfer_contact_ignition(10.0);
        calls += 1;
    }
    let t1 = match &w.items.bodies[&hid] {
        Item::Bulk(b) => b.temperature,
        _ => panic!("heap"),
    };
    println!(
        "ember {s0:.2} K -> {} K after {calls} calls; heap {t0:.2} -> {t1:.2} K",
        w.solids.bodies[&eid].heat.surface_k
    );
    assert!(
        t1 >= ignition - 1e-9,
        "the heap reached ignition {ignition} K, got {t1} K"
    );
    let s1 = w.solids.bodies[&eid].heat.surface_k;
    let mass = match &w.items.bodies[&hid] {
        Item::Bulk(b) => b.mass,
        _ => 0.0,
    };
    let enth = creeer_thermal::Enthalpy::new(&charcoal.specific_heat, charcoal.melting);
    let gained = mass * (enth.at(t1) - enth.at(t0));
    let wood_enth = creeer_thermal::Enthalpy::new(&wood.specific_heat, wood.melting);
    let shell_kg = 0.25 * w.solids.bodies[&eid].mass();
    let lost = shell_kg * (wood_enth.at(s0) - wood_enth.at(s1));
    println!("gained {gained:.3} J lost {lost:.3} J");
    assert!(
        (lost - gained).abs() <= 1e-6 * lost.abs().max(1.0),
        "joules conserved"
    );
    assert!(
        t1 <= w.solids.bodies[&eid].heat.surface_k + 1e-6,
        "the heap never passes the ember"
    );
}

#[test]
fn cool_solid_and_far_heap_conduct_nothing() {
    let mut w = super::tests::world();
    let spawn = w.spawn();
    let up = spawn.normalize();
    let feet = w.ground_under(spawn);
    let densities = w.items.densities.clone().expect("densities");
    let wood = densities.material("spruce_c24").expect("wood row").clone();
    let charcoal = densities
        .material("charcoal_wood")
        .expect("charcoal row")
        .clone();
    let solid = SolidBody::from_base(
        creeer_sim::solid::SolidBase::Box {
            half: DVec3::splat(0.05),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "spruce_c24",
        wood.density,
        None,
    );
    let body = super::solids::body_for_solid(
        &solid,
        feet + up * 0.05,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
    .expect("ember body");
    let eid = w.add_unlifted(body);
    w.solids.bodies.insert(eid, solid);
    w.solids.bodies.get_mut(&eid).unwrap().heat = creeer_sim::heat_state::SolidHeat::uniform(300.0);
    let mut bulk = Bulk::of(&charcoal, 0.2, 293.15);
    bulk.grain = 0.03;
    let item = Item::Bulk(bulk.clone());
    let hbody = super::item_bodies::body_of(&item, feet + up * 3.0, w.items.densities.as_ref());
    let hid = w.add_unlifted(hbody);
    w.items.bodies.insert(hid, item);
    w.transfer_contact_ignition(0.1);
    w.transfer_contact_ignition(0.1);
    let t1 = match &w.items.bodies[&hid] {
        Item::Bulk(b) => b.temperature,
        _ => panic!("heap"),
    };
    assert!((t1 - 293.15).abs() < 1e-9, "untouched heap stays cold {t1}");
}

#[test]
fn two_touching_charcoal_heaps_heat_without_the_ember_overcooling_below_them() {
    let mut w = super::tests::world();
    let spawn = w.spawn();
    let up = spawn.normalize();
    let feet = w.ground_under(spawn);
    let densities = w.items.densities.clone().expect("densities");
    let wood = densities.material("spruce_c24").expect("wood row").clone();
    let charcoal = densities
        .material("charcoal_wood")
        .expect("charcoal row")
        .clone();
    let solid = SolidBody::from_base(
        creeer_sim::solid::SolidBase::Box {
            half: DVec3::splat(0.12),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "spruce_c24",
        wood.density,
        None,
    );
    let body = super::solids::body_for_solid(
        &solid,
        feet + up * 0.12,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
    .expect("ember body");
    let eid = w.add_unlifted(body);
    w.solids.bodies.insert(eid, solid);
    w.solids.bodies.get_mut(&eid).unwrap().heat =
        creeer_sim::heat_state::SolidHeat::uniform(1200.0);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let mut ids = Vec::new();
    for dir in [east, -east] {
        let mut bulk = Bulk::of(&charcoal, 2.0, 293.15);
        bulk.grain = 0.03;
        let item = Item::Bulk(bulk.clone());
        let hbody = super::item_bodies::body_of(
            &item,
            feet + up * 0.239 + dir * 0.16,
            w.items.densities.as_ref(),
        );
        let hid = w.add_unlifted(hbody);
        w.items.bodies.insert(hid, item);
        ids.push(hid);
    }
    let i = w.index(eid).expect("ember body indexed");
    for &hid in &ids {
        let j = w.index(hid).expect("heap body indexed");
        assert!(
            w.world
                .touches_body(i, j, w.heat_live.defaults.contact_margin_m),
            "the glowing solid touches heap {hid:?}"
        );
    }
    let t0s: Vec<f64> = ids
        .iter()
        .map(|&hid| match &w.items.bodies[&hid] {
            Item::Bulk(b) => b.temperature,
            _ => panic!("heap"),
        })
        .collect();
    let s0 = w.solids.bodies[&eid].heat.surface_k;
    w.transfer_contact_ignition(10.0);
    let t1s: Vec<f64> = ids
        .iter()
        .map(|&hid| match &w.items.bodies[&hid] {
            Item::Bulk(b) => b.temperature,
            _ => panic!("heap"),
        })
        .collect();
    let s1 = w.solids.bodies[&eid].heat.surface_k;
    println!("ember {s0:.2} -> {s1:.2} K; heaps {t0s:?} -> {t1s:?} K");
    assert!(
        (t1s[0] - t1s[1]).abs() < 0.05,
        "the two identical touching heaps heat symmetrically ({t1s:?} K)"
    );
    for &t in &t1s {
        assert!(t > 293.15 + 1.0, "every touching heap heated ({t} K)");
        assert!(
            s1 >= t - 1e-6,
            "the ember never cools below a touching heap ({s1} K vs {t} K)"
        );
    }
    let enth = creeer_thermal::Enthalpy::new(&charcoal.specific_heat, charcoal.melting);
    let wood_enth = creeer_thermal::Enthalpy::new(&wood.specific_heat, wood.melting);
    let shell_kg = creeer_sim::heat_state::SHELL_FRACTION * w.solids.bodies[&eid].mass();
    let lost = shell_kg * (wood_enth.at(s0) - wood_enth.at(s1));
    let gained: f64 = t1s
        .iter()
        .zip(&t0s)
        .map(|(&t1, &t0)| 2.0 * (enth.at(t1) - enth.at(t0)))
        .sum();
    println!("gained {gained:.3} J lost {lost:.3} J");
    assert!(
        (lost - gained).abs() <= 1e-6 * lost.abs().max(1.0),
        "joules conserved across the touching heaps"
    );
}
