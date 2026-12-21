//! Percussion spark deposit tests (brief requirement 2): striking a
//! spark-yield pair deposits the yield of the strike's energy onto nearby
//! combustible receivers before any cut refusal, conserving energy
//! (booked <= the spark budget) with deterministic ordered distribution.

use super::trees_tests::{put, wait};
use super::*;
use creeer_sim::items::kit::Densities;
use creeer_sim::items::{Bulk, Form, Item, Piece};
use creeer_sim::solid::SolidBody;

fn densities() -> Densities {
    Densities::from_data(&creeer_data::Data::base()).expect("packs load")
}

/// A hollow fired-clay cube crucible (0.06 m, 5 mm wall) holding `inside`
/// (the hot-site tests' rig piece).
fn crucible(inside: Vec<Item>) -> Item {
    let mut piece = Piece::solid(
        "fired_clay",
        1900.0,
        Form::Block {
            size: DVec3::splat(0.06),
        },
    );
    piece.wall = 0.005;
    Item::Piece(piece, inside)
}

/// One staged world: slab solid, crucible item and bed bulk seated on it
/// and settled (the hot-site tests' staging, self-contained here).
#[allow(dead_code)]
struct Staged {
    solid_id: EntityId,
    crucible_id: EntityId,
    bed_id: EntityId,
}

fn stage(crucible_item: Item, bed: Bulk) -> (ServerWorld, Staged) {
    let mut w = super::tests::world();
    let spawn = w.spawn();
    let up = spawn.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let mut feet = w.ground_under(spawn);
    let mut best = f64::INFINITY;
    for a in -4..=4 {
        for b in -4..=4 {
            #[allow(clippy::cast_precision_loss)]
            let c = spawn + east * (0.5 * a as f64) + north * (0.5 * b as f64);
            let h = |q: DVec3| w.ground_under(q).dot(up);
            let score = (h(c + east * 0.5) - h(c - east * 0.5)).abs()
                + (h(c + north * 0.5) - h(c - north * 0.5)).abs();
            if score < best {
                best = score;
                feet = w.ground_under(c);
            }
        }
    }
    let cell = creeer_sim::solid::shapes::cell_box(
        DVec3::ZERO,
        DVec3::new(0.3, 0.05, 0.3),
        creeer_sim::solid::FaceSurface::CutWood,
    )
    .expect("a box cell");
    let mut solid = SolidBody::from_cells(vec![cell], "fired_clay", 1900.0, None);
    let turn = crate::things::upright(feet);
    let shift = solid.recenter();
    let pos = feet + up * 0.055 + turn * shift;
    let body = super::solids::body_for_solid(&solid, pos, turn, w.items.densities.as_ref())
        .expect("hearth body");
    let solid_id = w.add_unlifted(body);
    w.solids.bodies.insert(solid_id, solid);
    for _ in 0..60 {
        w.step();
    }
    let (spos, sturn) = {
        let s = &w.world.bodies[w.index(solid_id).unwrap()].structure;
        (s.position[0], s.orientation[0])
    };
    let (blo, bhi) = w.solids.bodies[&solid_id].bounds().expect("slab bounds");
    let top_centre = spos + sturn * DVec3::new(0.5 * (blo.x + bhi.x), bhi.y, 0.5 * (blo.z + bhi.z));
    let up2 = spos.normalize();
    let densities = w.items.densities.clone();
    let crucible_body =
        super::item_bodies::body_of(&crucible_item, top_centre + up2 * 0.05, densities.as_ref());
    let crucible_id = w.add_unlifted(crucible_body);
    w.items.bodies.insert(crucible_id, crucible_item);
    let bed_item = Item::Bulk(bed);
    let bed_body = super::item_bodies::body_of(
        &bed_item,
        top_centre + east * 0.15 + up2 * 0.08,
        densities.as_ref(),
    );
    let bed_id = w.add_unlifted(bed_body);
    w.items.bodies.insert(bed_id, bed_item);
    for _ in 0..60 {
        w.step();
    }
    (
        w,
        Staged {
            solid_id,
            crucible_id,
            bed_id,
        },
    )
}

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
fn striking_steel_on_chert_sparks_nearby_fuel_past_ignition_and_wakes_the_site() {
    let d = densities();
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let mut bed = Bulk::of(charcoal, 0.2, 293.15);
    bed.grain = 0.03;
    let (mut w, staged) = stage(
        crucible(vec![Item::Bulk(Bulk::of(bronze, 0.05, 293.15))]),
        bed,
    );
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let bed_at = w.world.bodies[w.index(staged.bed_id).unwrap()]
        .structure
        .position[0];
    let chert_at = bed_at + east * 0.05;
    let id = chert_lump(&mut w, chert_at);
    let head = steel_head(&w);
    let t0 = match &w.items.bodies[&staged.bed_id] {
        Item::Bulk(b) => b.temperature,
        other => panic!("bed bulk expected {other:?}"),
    };
    let cpos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let strike_at = cpos + up * 0.4;
    let done = w.work_entity(Some(ada), id, (strike_at, -up), (3000000.0, 0.0, &head));
    let notes = std::mem::take(&mut w.items.notes);
    println!("strike done {done:?} notes {notes:?}");
    let t1 = match &w.items.bodies[&staged.bed_id] {
        Item::Bulk(b) => b.temperature,
        other => panic!("bed bulk expected {other:?}"),
    };
    println!("bed {t0:.2} K -> {t1:.2} K");
    assert!(t1 > 723.15, "fuel past its ignition surface ({t1} K)");
    assert!(
        t1 > super::hot_site::SLEEP_K,
        "fuel past the sleep threshold"
    );
    let row = w
        .items
        .densities
        .clone()
        .expect("d")
        .material("charcoal_wood")
        .expect("row")
        .clone();
    let cp = row.specific_heat.at(t0);
    let mass = match &w.items.bodies[&staged.bed_id] {
        Item::Bulk(b) => b.mass,
        _ => 0.0,
    };
    let gained = mass * cp * (t1 - t0);
    println!("gained {gained:.3} J of budget 120000 J");
    assert!(
        gained <= 120000.0 * 1.000001,
        "booked {gained} J over budget"
    );
    w.hot_sites_step(0.1);
    let entry = w
        .hot
        .entries
        .iter()
        .find(|e| e.bed == staged.bed_id)
        .expect("the bed's site");
    assert!(
        entry.site.bed_temperature_k() >= super::hot_site::SLEEP_K,
        "the site woke burning"
    );
}

#[test]
fn striking_wood_on_chert_sparks_nothing() {
    let mut w = super::tests::world();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = feet + east * 0.5 + up * 0.2;
    let id = chert_lump(&mut w, at);
    let fuel = fuel_heap(&mut w, at + east * 0.15, 0.2);
    let law = w
        .items
        .densities
        .clone()
        .expect("d")
        .law("oak_green")
        .expect("wood row");
    let head = super::locked_head::LockedHead {
        entity: None,
        profile: creeer_sim::items::ContactProfile::Blunt { tip_radius: 0.01 },
        hardness_pa: law.hardness,
        material: "oak_green".into(),
        edge_axis_piece: DVec3::ZERO,
        mark_style: None,
    };
    let cpos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    w.work_entity(None, id, (cpos + up * 0.4, -up), (3000000.0, 0.0, &head));
    let t1 = match &w.items.bodies[&fuel] {
        Item::Bulk(b) => b.temperature,
        _ => 0.0,
    };
    assert_eq!(t1, 293.15, "wood on chert sparks nothing ({t1} K)");
}

#[test]
fn fuel_half_a_metre_away_receives_nothing() {
    let mut w = super::tests::world();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = feet + east * 0.5 + up * 0.2;
    let id = chert_lump(&mut w, at);
    let fuel = fuel_heap(&mut w, at + east * 0.5, 0.2);
    let head = steel_head(&w);
    let cpos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    w.work_entity(None, id, (cpos + up * 0.4, -up), (3000000.0, 0.0, &head));
    let t1 = match &w.items.bodies[&fuel] {
        Item::Bulk(b) => b.temperature,
        _ => 0.0,
    };
    assert_eq!(t1, 293.15, "far fuel receives nothing ({t1} K)");
}

#[test]
fn invented_pair_spark_yield_sparks_with_zero_rust_changes() {
    let mut base = creeer_data::Data::base().packs()[0].clone();
    let friction = base
        .files
        .get_mut("friction.ron")
        .expect("the base friction pack");
    let last = friction.rfind(']').expect("the list closes");
    friction.insert_str(
        last,
        "\n    // Law-2 test pair: an invented head on chert sparks 10 %.\n    (a: \"zz_park_head\", b: \"chert\", mu: 0.5, spark_yield: 0.1),\n",
    );
    let data = creeer_data::Data::from_packs(base, Vec::new()).expect("the packs");
    let mut w = ServerWorld::new(
        std::sync::Arc::new(data),
        super::tests::terrain(),
        "planets/home.ron",
    );
    w.creative = true;
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = feet + east * 0.5 + up * 0.2;
    let id = chert_lump(&mut w, at);
    let fuel = fuel_heap(&mut w, at + east * 0.15, 0.2);
    let head = super::locked_head::LockedHead {
        entity: None,
        profile: creeer_sim::items::ContactProfile::Blunt { tip_radius: 0.01 },
        hardness_pa: 6.0e9,
        material: "zz_park_head".into(),
        edge_axis_piece: DVec3::ZERO,
        mark_style: None,
    };
    let cpos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    w.work_entity(None, id, (cpos + up * 0.4, -up), (3000000.0, 0.0, &head));
    let t1 = match &w.items.bodies[&fuel] {
        Item::Bulk(b) => b.temperature,
        _ => 0.0,
    };
    assert!(t1 > 293.15 + 100.0, "the invented pair sparks ({t1} K)");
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
