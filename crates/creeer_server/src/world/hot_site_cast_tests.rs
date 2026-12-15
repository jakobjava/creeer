//! Server casting e2e (G3.2 S6, T7): metal poured from a crucible piece
//! into a mould piece freezes under the 10 Hz hot-site tick and is born as
//! a bronze solid carrying its composition, then cools as an ordinary hot
//! solid. The pour itself is the sim lumped drain (S5) driven on the
//! worlds' own bulks — there is no pour action in the player loop yet, and
//! this test states that where it steps the drain by hand.

use super::super::item_bodies::body_of;
use super::super::tests::world;
use super::*;
use creeer_sim::heat_state::{AmbientLink, Lump};
use creeer_sim::items::kit::Densities;
use creeer_sim::items::pool::LiquidPool;
use creeer_sim::items::pour::{DrainParams, drain};
use creeer_sim::items::{Bulk, Form, Item, Piece};

fn bronze_bulk(mass: f64, temperature_k: f64, densities: &Densities) -> Bulk {
    let table = densities.materials();
    LiquidPool::from_element_masses(
        &[
            ("copper_c11000".to_owned(), 0.9 * mass),
            ("tin_white".to_owned(), 0.1 * mass),
        ],
        temperature_k,
        table,
    )
    .expect("the bronze pool forms")
    .into_bulk()
}

#[test]
fn poured_bronze_freezes_in_the_mould_and_is_born_a_hot_solid() {
    let mut w = world();
    let densities = w.items.densities.clone().expect("densities loaded");
    let table = densities.materials().clone();
    let spawn = w.spawn();
    let up = spawn.normalize();
    let feet = w.ground_under(spawn + up * 0.0);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);

    // The crucible piece: a hollow fired-clay cube holding 0.6 kg of bronze
    // at 1400 K (well above the alloy liquidus, 1273 K).
    let mut crucible_piece = Piece::solid(
        "fired_clay",
        1900.0,
        Form::Block {
            size: DVec3::splat(0.08),
        },
    );
    crucible_piece.wall = 0.006;
    let crucible_item = Item::Piece(
        crucible_piece,
        vec![Item::Bulk(bronze_bulk(0.6, 1400.0, &densities))],
    );
    // The mould piece: a hollow steel plate block (chill mould), inside
    // 84 x 84 x 6 mm — a plate cavity.
    let mut mould_piece = Piece::solid(
        "steel_hardened",
        7850.0,
        Form::Block {
            size: DVec3::new(0.09, 0.09, 0.012),
        },
    );
    mould_piece.wall = 0.003;
    let mould_item = Item::Piece(mould_piece.clone(), Vec::new());

    let crucible_body = body_of(&crucible_item, feet + up * 0.06, Some(&densities));
    let crucible_id = w.add_unlifted(crucible_body);
    w.items.bodies.insert(crucible_id, crucible_item);
    let mould_body = body_of(
        &mould_item,
        feet + east * 0.35 + up * 0.03,
        Some(&densities),
    );
    let mould_id = w.add_unlifted(mould_body);
    w.items.bodies.insert(mould_id, mould_item);

    // Pour (sim lumped drain on the worlds' bulks, S5): crucible -> mould
    // until the cavity stops it.
    let inner = DVec3::new(0.09, 0.09, 0.012) - DVec3::splat(2.0 * 0.003);
    let capacity = inner.x * inner.y * inner.z;
    let (mut source, mut receptacle) = {
        let Item::Piece(_, inside) = &w.items.bodies[&crucible_id] else {
            panic!("crucible piece expected");
        };
        let Item::Bulk(b) = &inside[0] else {
            panic!("charge bulk expected");
        };
        (
            LiquidPool::from_bulk(b.clone()),
            LiquidPool::from_bulk(Bulk {
                mass: 0.0,
                composition: vec![("copper_c11000".to_owned(), 1.0)],
                temperature: 293.15,
                specific_heat: 385.0,
                grain: 0.0,
                bulk_density: 8743.0,
                phase_fraction_solid: 0.0,
            }),
        )
    };
    let params = DrainParams {
        discharge: 0.8,
        lip_area_m2: 3.0e-5,
        gravity_m_s2: 9.81,
        head_m: 0.3,
        dt_s: 0.1,
        capacity_m3: capacity,
        vented: true,
        sealed_fill_fraction: 0.9,
        retained_fraction: 0.1,
    };
    let mut poured_kg = 0.0;
    for _ in 0..200 {
        let moved = drain(&mut source, &mut receptacle, &table, &params);
        poured_kg += moved;
        if moved <= 0.0 {
            break;
        }
    }
    assert!(poured_kg > 0.2, "the pour moved metal: {poured_kg} kg");
    // Write the pour back into the pieces' bulks.
    if let Some(Item::Piece(_, inside)) = w.items.bodies.get_mut(&crucible_id) {
        inside[0] = Item::Bulk(source.into_bulk());
    }
    if let Some(Item::Piece(_, inside)) = w.items.bodies.get_mut(&mould_id) {
        inside.push(Item::Bulk(receptacle.into_bulk()));
    }

    // Step the world: the 10 Hz hot-site tick (step.rs) steps mould pools
    // and converts at solid fraction 1 through the ordinary solid path.
    let mut born = None;
    for _ in 0..900 {
        w.step();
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
    let (_, casting) = born.expect("the mould pool froze into a born bronze solid");
    assert!(
        casting
            .alloy
            .iter()
            .any(|(n, f)| n == "copper_c11000" && (f - 0.9).abs() < 0.02),
        "copper share on the born solid: {:?}",
        casting.alloy
    );
    assert!(
        casting
            .alloy
            .iter()
            .any(|(n, f)| n == "tin_white" && (f - 0.1).abs() < 0.02),
        "tin share on the born solid: {:?}",
        casting.alloy
    );
    assert!(
        casting.heat.surface_k > 1000.0,
        "born hot at the solidus: {} K",
        casting.heat.surface_k
    );
    assert!(
        (casting.mass() - poured_kg).abs() < 1e-9 * poured_kg.max(1.0),
        "born mass {} is the poured mass {poured_kg} (no riser in the server rig)",
        casting.mass()
    );
    // Round-1 item 4 (density pin): the drain filled the cavity at the
    // pool's bulk density (~solid mix); the born density must still not
    // exceed the sound density, and porosity must book the deficit in
    // [0, 0.20], consistent with the born mass/volume.
    let sound = densities
        .alloys()
        .sound_density(&casting.alloy)
        .expect("the born alloy's sound density");
    assert!(
        casting.density <= sound * (1.0 + 1e-9),
        "born density {:.1} must not exceed sound {sound:.1}",
        casting.density
    );
    // Porosity in [0, 0.20] up to the born-volume rounding (the cell
    // scale's cube vs the target volume differs by ~1e-13 relative).
    let porosity = 1.0 - casting.density / sound;
    assert!(
        (-1e-9..=0.20).contains(&porosity),
        "born porosity {porosity} in [0, 0.20] (to rounding)"
    );
    assert!(
        (casting.density - casting.mass() / casting.volume()).abs() < 1e-6,
        "density is the born mass over the born volume"
    );
    // The mould's pool is gone: its matter is the casting now.
    if let Item::Piece(_, inside) = &w.items.bodies[&mould_id] {
        let left: f64 = inside.iter().map(Item::mass).sum();
        assert!(left < 1e-9, "the mould pool left {left} kg behind");
    }
    // It cools as an ordinary hot solid: one lump of the casting in still
    // air loses its heat through the same thermal network every solid uses.
    let bronze_row = densities
        .material("bronze_sn10_cast")
        .expect("bronze reference row")
        .clone();
    let mut lump = Lump::from_solid(
        &casting,
        &bronze_row,
        293.15,
        293.15,
        101325.0,
        9.81,
        AmbientLink::StillAir,
    );
    let born_k = lump.core_k();
    for _ in 0..600 {
        lump.step(0.1);
    }
    println!(
        "born casting: {} K -> {:.0} K after 60 s of lump cooling",
        born_k,
        lump.core_k()
    );
    assert!(
        lump.core_k() < born_k - 150.0,
        "the hot casting cooled by {} K",
        born_k - lump.core_k()
    );
    let _ = mould_piece;
}
