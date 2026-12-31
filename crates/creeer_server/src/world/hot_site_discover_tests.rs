//! Discovery tests (G3.2 S2): the seated rule as geometry, and discovery
//! -> tick -> write-back against real world matter (a fired-clay slab
//! solid, a hollow crucible piece holding a bronze bulk, a charcoal bulk
//! bed — all seated by dropping them and letting them settle, as placed
//! matter does). `stage` is the shared staging for the fix-round tests
//! (`hot_site_fix_tests.rs`).

use super::super::hot_site_seat::Seat;
use super::super::item_bodies::body_of;
use super::super::solids::body_for_solid;
use super::super::tests::world;
use super::*;
use creeer_sim::items::kit::Densities;
use creeer_sim::items::{Bulk, Form, Item, Piece};
use creeer_sim::solid::{FaceSurface, SolidBody, shapes};

#[test]
fn seated_rule_centre_over_top_within_the_band() {
    // Frame coords are (east, north, up): footprint in x/y, height in z.
    let seat = |rel_centre: DVec3, bottom: f64| Seat {
        solid_lo: DVec3::new(-0.3, -0.3, -0.05),
        solid_hi: DVec3::new(0.3, 0.3, 0.05),
        rel_centre,
        lo: DVec3::new(-0.03, -0.03, bottom),
    };
    // Centre over the footprint, bottom on the top (gap 0): seated.
    assert!(seat(DVec3::new(0.0, 0.0, 0.08), -0.03).seated());
    // Centre past the edge: not seated.
    assert!(!seat(DVec3::new(0.31, 0.0, 0.08), -0.03).seated());
    assert!(!seat(DVec3::new(0.0, 0.31, 0.08), -0.03).seated());
    // Floating 15 cm above the top: not seated.
    assert!(!seat(DVec3::new(0.0, 0.0, 0.23), -0.03).seated());
    // Sunk 1 cm into the top (resting solver penetration, inside band).
    assert!(seat(DVec3::new(0.0, 0.0, 0.07), -0.03).seated());
    // Sunk 5 cm (through it): not seated.
    assert!(!seat(DVec3::new(0.0, 0.0, 0.03), -0.03).seated());
}

/// One staged world: slab solid, crucible item and bed bulk seated on it
/// and settled 60 ticks (several 10 Hz hot passes included).
pub(crate) struct Staged {
    pub(crate) solid_id: EntityId,
    pub(crate) crucible_id: EntityId,
    pub(crate) bed_id: EntityId,
}

pub(crate) fn stage(crucible_item: Item, bed: Bulk) -> (ServerWorld, Staged) {
    let mut w = world();
    let spawn = w.spawn();
    let up = spawn.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    // Flattest staging spot near the spawn (the bench tests' pattern).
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
    // The hearth solid: one fired-clay slab cell, 0.6 x 0.1 x 0.6 m.
    let cell = shapes::cell_box(
        DVec3::ZERO,
        DVec3::new(0.3, 0.05, 0.3),
        FaceSurface::CutWood,
    )
    .expect("a box cell");
    let mut solid = SolidBody::from_cells(vec![cell], "fired_clay", 1900.0, None);
    let turn = crate::things::upright(feet);
    let shift = solid.recenter();
    let pos = feet + up * 0.055 + turn * shift;
    let body = body_for_solid(&solid, pos, turn, w.items.densities.as_ref()).expect("hearth body");
    let solid_id = w.add_unlifted(body);
    w.solids.bodies.insert(solid_id, solid);
    for _ in 0..60 {
        w.step();
    }
    // The settled top centre and radial up there.
    let (spos, sturn) = {
        let s = &w.world.bodies[w.index(solid_id).unwrap()].structure;
        (s.position[0], s.orientation[0])
    };
    let (blo, bhi) = w.solids.bodies[&solid_id].bounds().expect("slab bounds");
    let top_centre = spos + sturn * DVec3::new(0.5 * (blo.x + bhi.x), bhi.y, 0.5 * (blo.z + bhi.z));
    let up2 = spos.normalize();
    let densities = w.items.densities.clone();
    let crucible_body = body_of(&crucible_item, top_centre + up2 * 0.05, densities.as_ref());
    let crucible_id = w.add_unlifted(crucible_body);
    w.items.bodies.insert(crucible_id, crucible_item);
    let bed_item = Item::Bulk(bed);
    let bed_body = body_of(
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

/// Rows for staging bulks/pieces (the core tests' precedent).
pub(crate) fn densities() -> Densities {
    Densities::from_data(&creeer_data::Data::base()).expect("packs load")
}

/// A hollow fired-clay cube crucible (0.06 m, 5 mm wall) holding `inside`.
pub(crate) fn crucible(inside: Vec<Item>) -> Item {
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

/// A fired-clay slab solid, a seated crucible with a cold bronze charge
/// and a hot charcoal bed on it: after the world steps, the site is
/// discovered and the charge has gained heat through the wall book.
#[test]
fn seated_matter_forms_a_site_and_the_charge_heats() {
    let d = densities();
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let mut bed = Bulk::of(charcoal, 0.2, 950.0);
    bed.grain = 0.03;
    let (mut w, staged) = stage(
        crucible(vec![Item::Bulk(Bulk::of(bronze, 0.05, 293.15))]),
        bed,
    );
    assert_eq!(
        w.hot.entries.len(),
        1,
        "seated crucible + charge + bed on a solid forms one site"
    );
    assert_eq!(w.hot.entries[0].crucible, Some(staged.crucible_id));
    assert_eq!(w.hot.entries[0].solid, staged.solid_id);
    assert_eq!(w.hot.entries[0].bed, staged.bed_id);
    // Six more seconds beside the tick (airflow 0: no mover discovered):
    // the stored bed heat must reach the charge through the exchange.
    let charge_temp = |w: &ServerWorld| match &w.items.bodies[&staged.crucible_id] {
        Item::Piece(_, inside) => match &inside[0] {
            Item::Bulk(b) => b.temperature,
            other => panic!("charge bulk expected, got {other:?}"),
        },
        other => panic!("crucible piece expected, got {other:?}"),
    };
    let t0 = charge_temp(&w);
    for _ in 0..360 {
        w.step();
    }
    let t1 = charge_temp(&w);
    println!("world charge: {t0:.1} K -> {t1:.1} K after 6 s of hot steps");
    assert!(
        t1 > t0 + 5.0,
        "charge gained heat from the bed ({t0:.1} K -> {t1:.1} K)"
    );
    assert_eq!(w.hot.entries.len(), 1, "the site persists while seated");
}

/// A film of metal left in a poured pot (0.35 mg) is as hot as the coals and no hotter, and they
/// burn on as they did. (It swung past them, farther at every step, and the bed was told as
/// 4,000 K; 2026-12-31.)
#[test]
fn a_drop_left_in_the_pot_heats_no_bed() {
    let d = densities();
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let mut bed = Bulk::of(charcoal, 0.2, 1150.0);
    bed.grain = 0.03;
    let (mut w, _) = stage(
        crucible(vec![Item::Bulk(Bulk::of(bronze, 3.5e-7, 900.0))]),
        bed,
    );
    for _ in 0..600 {
        w.step();
        let site = &w.hot.entries[0].site;
        let (bed, drop) = (site.bed_temperature_k(), site.charge_temperature_k());
        assert!(bed < 1155.0, "no hotter than it was lit: {bed} K");
        assert!(
            (drop - bed).abs() < 25.0,
            "the drop {drop} K, the bed {bed} K"
        );
    }
}

/// What is over a hearth lying askew is over the hearth itself, not over the box round it.
#[test]
fn over_a_hearth_lying_askew() {
    let half = DVec3::new(0.4, 0.025, 0.4);
    let cell = shapes::cell_box(DVec3::ZERO, half, FaceSurface::CutWood).expect("a slab");
    let slab = SolidBody::from_cells(vec![cell], "fired_clay", 1900.0, None);
    let turn = DQuat::from_rotation_y(std::f64::consts::FRAC_PI_4);
    let over = |x: f64, z: f64| {
        let at = DVec3::new(x, 0.1, z);
        super::super::hot_site_seat::plumb_over(&slab, (DVec3::ZERO, turn), at, DVec3::Y)
    };
    assert!(over(0.0, 0.0) && over(0.5, 0.0) && over(0.0, -0.5));
    assert!(!over(0.45, 0.45) && !over(0.6, 0.0));
}
