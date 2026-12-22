//! Shaft discovery staging + test (G3.2 S4 T6, round-1 R2):
//! a placed stack — support slab, tall hollow shaft piece holding
//! node bulks, bed bulk at its base — forms a shaft site through
//! the world tick (discovery asserted on the placed matter), then
//! a rig-scale site built through the production build path is
//! swapped into the formed entry (the `hot_site_fix_tests`
//! item-3 precedent: the production slab geometry exposes the
//! whole slab top to radiation, which drains a small bed cold in
//! seconds — the S2 v1 geometry limit) with the airflow seam
//! stated, and bloom grows in the written-back bloom bulk.
//! This is a discovery + rig-swap test, **not** production
//! end-to-end: true stack->site->bloom on production geometry
//! (discovered airflow from a mover/nozzle) is owned by the
//! `g3-heat-live-hook` follow-up task (R2 ruling), sequenced
//! after the scene/bloomery/solidify merges.

use super::super::hot_site_data::ReductionTable;
use super::super::hot_site_shaft_discover::{ShaftDiscovered, build_shaft_site};
use super::super::item_bodies::body_of;
use super::super::solids::body_for_solid;
use super::super::tests::world;
use super::tests::{densities, kg, node_bulk, shaft_params};
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_sim::items::{Bulk, Form, Item, Piece};
use creeer_sim::solid::{FaceSurface, SolidBody, shapes};

/// The placed stack settled: slab solid, shaft piece and bed bulk
/// as bodies+items, 120 settling ticks run. Returns the world and
/// (piece, solid, bed, staged bed volume).
pub(super) fn staged_shaft_world() -> (super::super::ServerWorld, EntityId, EntityId, EntityId, f64)
{
    let d = densities();
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let mut w = world();
    let spawn = w.spawn();
    let up = spawn.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    // Flattest staging spot near spawn (the discover tests' pattern).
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
    // Support slab: one fired-clay cell, 0.9 x 0.1 x 0.9 m.
    let cell = shapes::cell_box(
        DVec3::ZERO,
        DVec3::new(0.45, 0.05, 0.45),
        FaceSurface::CutWood,
    )
    .expect("a box cell");
    let mut solid = SolidBody::from_cells(vec![cell], "fired_clay", 1900.0, None);
    let turn = crate::things::upright(feet);
    let shift = solid.recenter();
    let pos = feet + up * 0.055 + turn * shift;
    let body = body_for_solid(&solid, pos, turn, w.items.densities.as_ref()).expect("slab body");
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
    let densities_opt = w.items.densities.clone();
    // The shaft piece: tall hollow clay block (0.34 x 0.34 x 0.85 m,
    // 30 mm wall) holding four node bulks top-first, preheated
    // (the furnace already running: this proves
    // discovery-to-bloom, not ignition).
    let node_temps = [750.0, 950.0, 1150.0, 1300.0];
    let inside: Vec<Item> = node_temps
        .iter()
        .map(|t| Item::Bulk(node_bulk(0.4, 0.25, 0.2, *t)))
        .collect();
    let mut piece_block = Piece::solid(
        "fired_clay",
        1900.0,
        Form::Block {
            size: DVec3::new(0.34, 0.34, 0.85),
        },
    );
    piece_block.wall = 0.03;
    let shaft_item = Item::Piece(piece_block, inside);
    let piece_body = body_of(
        &shaft_item,
        top_centre + up2 * (0.425 + 0.03),
        densities_opt.as_ref(),
    );
    let piece_id = w.add_unlifted(piece_body);
    w.items.bodies.insert(piece_id, shaft_item);
    // The bed: charcoal bulk at the shaft base on the same slab.
    let mut bed = Bulk::of(charcoal, 0.3, 1400.0);
    bed.grain = 0.03;
    let staged_bed_volume = bed.volume();
    let bed_item = Item::Bulk(bed);
    let bed_body = body_of(
        &bed_item,
        top_centre + east * 0.31 + up2 * 0.10,
        densities_opt.as_ref(),
    );
    let bed_id = w.add_unlifted(bed_body);
    w.items.bodies.insert(bed_id, bed_item);
    for _ in 0..120 {
        w.step();
    }
    (w, piece_id, solid_id, bed_id, staged_bed_volume)
}

/// Swaps a rig-scale shaft site (production build path, stated
/// geometry) into the formed entry and syncs the world matter to
/// its snapshot bit-for-bit (the fix-test item-3 arrangement).
pub(super) fn swap_rig_site(
    w: &mut super::super::ServerWorld,
    piece_id: EntityId,
    solid_id: EntityId,
    bed_id: EntityId,
    staged_bed_volume: f64,
    airflow_l_min: f64,
) {
    let d = densities();
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let table = d.materials().clone();
    let reduction =
        ReductionTable::from_data(&creeer_data::Data::base(), &table).expect("table loads");
    let mut bed1 = Bulk::of(charcoal, 4.0, 950.0);
    bed1.grain = 0.0;
    let rig_temps = [900.0, 1100.0, 1250.0, 1400.0];
    let rig_nodes: Vec<Bulk> = rig_temps
        .iter()
        .map(|t| node_bulk(1.5, 1.0, 0.75, *t))
        .collect();
    let piece_clone = match &w.items.bodies[&piece_id] {
        Item::Piece(p, _) => p.clone(),
        other => panic!("shaft piece expected, got {other:?}"),
    };
    let disc = ShaftDiscovered {
        piece_id,
        solid: solid_id,
        bed: bed_id,
        inside_bulks: rig_nodes,
        piece: piece_clone,
        bed_bulk: bed1,
        bed_row: "charcoal_wood".to_string(),
        solid_row: "fired_clay".to_string(),
        top_area_m2: 0.20,
        solid_volume_m3: 0.02,
        surface_area_m2: 0.125,
        thickness_m: 0.1,
    };
    let (site, snapshot) = build_shaft_site(&disc, &d, &table, Some(&reduction), &shaft_params())
        .expect("rig-scale shaft builds");
    let rig_bed_mass = site.bed_mass_kg();
    let entry = &mut w.hot.shaft_entries[0];
    entry.site = site;
    entry.snapshot = snapshot.clone();
    entry.bed_row = "charcoal_wood".to_string();
    entry.site.set_airflow_m3_s(airflow_l_min * 1e-3 / 60.0);
    if let Item::Piece(_, inside) = &mut w.items.bodies.get_mut(&piece_id).unwrap() {
        *inside = snapshot.iter().cloned().map(Item::Bulk).collect();
    }
    if let Item::Bulk(b) = &mut w.items.bodies.get_mut(&bed_id).unwrap() {
        b.mass = rig_bed_mass;
        b.temperature = 950.0;
        // Same heap volume as the settled staged bed (seat-stable).
        b.bulk_density = rig_bed_mass / staged_bed_volume;
        b.specific_heat = charcoal.specific_heat.at(950.0);
    }
    if let Some(i) = w.index(bed_id) {
        let mass = w.items.bodies[&bed_id].mass();
        let body = &mut w.world.bodies[i];
        body.solver.set_mass(&mut body.structure, 0, mass);
    }
    if let Some(i) = w.index(piece_id) {
        let mass = w.items.bodies[&piece_id].mass();
        let body = &mut w.world.bodies[i];
        body.solver.set_mass(&mut body.structure, 0, mass);
    }
}

#[test]
#[allow(clippy::cast_possible_truncation)] // diagnostic print in whole degrees
fn placed_shaft_stack_forms_a_site_and_grows_bloom() {
    let (mut w, piece_id, solid_id, bed_id, staged_bed_volume) = staged_shaft_world();
    assert_eq!(
        w.hot.shaft_entries.len(),
        1,
        "placed stack forms one shaft site"
    );
    assert_eq!(w.hot.shaft_entries[0].piece, piece_id);
    assert_eq!(w.hot.shaft_entries[0].solid, solid_id);
    assert_eq!(w.hot.shaft_entries[0].bed, bed_id);
    assert!(
        w.hot.entries.iter().all(|e| e.crucible != Some(piece_id)),
        "the shaft piece forms no crucible site"
    );
    swap_rig_site(&mut w, piece_id, solid_id, bed_id, staged_bed_volume, 800.0);
    for _ in 0..36000 {
        w.step();
    }
    let bloom_kg = match &w.items.bodies[&piece_id] {
        Item::Piece(_, inside) => {
            let bloom = inside
                .iter()
                .filter_map(|i| match i {
                    Item::Bulk(b) => Some(b),
                    _ => None,
                })
                .nth_back(2)
                .expect("bloom bulk written back");
            kg(bloom, "iron_bloom")
        }
        other => panic!("shaft piece expected, got {other:?}"),
    };
    println!(
        "T6: bloom iron_bloom in written-back piece = {bloom_kg:.5} kg after 600 s; \
         bed {:.0} C, nodes {:?} C, site book reduced {:.4} mol, formed {:.4} mol",
        w.hot.shaft_entries[0].site.bed_temperature_k() - 273.15,
        w.hot.shaft_entries[0]
            .site
            .nodes()
            .iter()
            .map(|n| (n.temperature - 273.15) as i64)
            .collect::<Vec<_>>(),
        w.hot.shaft_entries[0].site.book().reduced_mol,
        w.hot.shaft_entries[0].site.book().formed_mol
    );
    assert!(
        bloom_kg > 0.0005,
        "bloom grows end to end through discovery ({bloom_kg:.5} kg)"
    );
    assert_eq!(w.hot.shaft_entries.len(), 1, "the shaft site persists");
}
