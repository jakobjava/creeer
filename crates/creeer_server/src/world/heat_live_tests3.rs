//! Live-hook hosted tests, part 3: shaft-chamber consumption,
//! the live enclosure feed, save round-trip, and the tick gate.

use super::heat_live_tests::{Forge, box_solid, settle, stage_forge};
use super::heat_live_tests2::pump_for;
use super::tests4::stage_forge_reservoir;
use super::*;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_sim::heat_state::SolidHeat;
use creeer_sim::items::kit::Densities;

/// One clamp pile of spruce log solids, covered per `sealed`, lit once settled.
pub(super) fn stage_clamp_pile(
    w: &mut ServerWorld,
    f0: &Forge,
    centre: DVec3,
    sealed: bool,
    layers: usize,
) -> Vec<EntityId> {
    let d = Densities::from_data(&creeer_data::Data::base()).expect("packs");
    let spruce = d.material("spruce_c24").expect("spruce row").density;
    let turn = DQuat::from_mat3(&DMat3::from_cols(f0.east, f0.up, -f0.north)).normalize();
    let ground = w.ground_under(centre);
    let mut logs = Vec::new();
    // Nine abreast. (Three were put in each of three places, one in the other, and burst apart to lie
    // so, or half out from under their cover: it burned or did not as they fell.)
    for layer in 0..layers {
        for iz in -4..=4 {
            #[allow(clippy::cast_precision_loss)]
            let c = ground + f0.north * (iz as f64 * 0.06) + f0.up * (0.045 + layer as f64 * 0.09);
            logs.push(box_solid(
                w,
                DVec3::new(0.225, 0.045, 0.0295),
                "spruce_c24",
                spruce,
                c,
                turn,
            ));
        }
    }
    settle(w, f0.ada, 120);
    // Covers: sealed slab over the pile; vented banks leave the top open.
    #[allow(clippy::cast_precision_loss)]
    let pile_c = ground + f0.up * (layers as f64 * 0.045);
    let mut cover = |half: DVec3, at: DVec3| {
        let id = box_solid(w, half, "clay_unfired", 1600.0, at, turn);
        if sealed {
            let idx = w.index(id).unwrap();
            w.world.bodies[idx]
                .structure
                .set_support(0, creeer_physics::structure::Support::Clamped);
        }
        id
    };
    if sealed {
        // Slab resting on the pile top (centre = pile top + half
        // thickness), clamped as laid earth; banks stand free.
        cover(DVec3::new(0.5, 0.075, 0.4), pile_c + f0.up * 0.165);
    } else {
        cover(
            DVec3::new(0.075, 0.15, 0.25),
            pile_c + f0.east * 0.42 + f0.up * 0.06,
        );
        cover(
            DVec3::new(0.075, 0.15, 0.25),
            pile_c - f0.east * 0.42 + f0.up * 0.06,
        );
    }
    // Kindling state (step-4 rig: lit at 425 C, virgin, oven-dry).
    let lit = SolidHeat {
        surface_k: 425.0 + 273.15,
        core_k: 425.0 + 273.15,
        moisture_dry: 0.0,
        charred: 0.0,
    };
    for id in &logs {
        if let Some(s) = w.solids.bodies.get_mut(id) {
            s.heat = lit;
        }
    }
    logs
}

/// One enclosure arm (brief test 3): a hosted clamp pile in its own world.
fn enclosure_arm(sealed: bool) -> (f64, f64, f64) {
    let (mut w, f) = stage_forge(true);
    let centre = w.world.bodies[w.index(f.ada).unwrap()].structure.position[0];
    let logs = stage_clamp_pile(&mut w, &f, centre + f.east * 1.6, sealed, 2);
    settle(&mut w, f.ada, 60);
    let cluster = w
        .heat_live
        .clusters
        .iter()
        .find(|c| c.members.contains(&logs[0]))
        .expect("the pile forms its own cluster");
    assert_eq!(cluster.registry.len(), 1, "the pile forms one enclosure");
    for _ in 0..300 * 60 {
        settle(&mut w, f.ada, 1);
    }
    let cluster = w
        .heat_live
        .clusters
        .iter()
        .find(|c| c.members.contains(&logs[0]))
        .expect("clamp cluster persists");
    let enc = &cluster.registry.enclosures()[0];
    let h = enc.hearth();
    (
        h.lumps.iter().map(|x| x.lump.char_kg()).sum::<f64>(),
        h.lumps.iter().map(|x| x.lump.virgin_kg()).sum::<f64>(),
        enc.ports().leak_area_m2,
    )
}

/// Live enclosure (brief test 3): sealed chars, vented brands.
#[test]
fn live_enclosures_char_sealed_and_brand_vented() {
    let (ch_s, vg_s, leak_s) = enclosure_arm(true);
    println!("sealed arm: char {ch_s:.2} kg virgin {vg_s:.2} kg leak {leak_s:.3} m2");
    let (ch_v, vg_v, leak_v) = enclosure_arm(false);
    println!("vented arm: char {ch_v:.2} kg virgin {vg_v:.2} kg leak {leak_v:.3} m2");
    assert_eq!(leak_s, 0.0, "sealed pile leak ports from full cover");
    assert!(leak_v > 0.15, "vented leak measured: {leak_v}");
    assert!(ch_s >= 4.5, "sealed char {ch_s:.2} kg (step-4 band ~5.2)");
    assert!(vg_s <= 1.0, "sealed brands {vg_s:.2} kg (step-4: ~0)");
    assert!(vg_v >= 5.0, "vented brands {vg_v:.2} kg (step-4 arm: ~7.3)");
    assert!(ch_v <= 4.0, "vented char {ch_v:.2} kg (step-4 arm: ~3.2)");
}

/// Save round-trip (brief test 5, R-M10): BOTH assemblies (pump +
/// reservoir) re-form with identical geometry after load, and
/// the continuation runs through hosted
/// ticks with the joined routing override active — bit-exact
/// between two restores driven identically. (Uninterrupted-vs-loaded
/// hosted pumping is NOT bit-exact and is not claimed: avatar grips
/// and steer inputs are not save state — `persist.rs` saves no
/// carrying/grips — measured in the ADR addendum.)
#[test]
fn a_saved_forge_resumes_bit_exact_and_reforms_its_chamber() {
    let (mut w, f) = stage_forge_reservoir();
    settle(&mut w, f.ada, 30);
    let books = pump_for(&mut w, &f, 60.0);
    assert!(books.routed_mol > 0.5, "routed flow ran before the save");
    assert_eq!(
        w.chambers.iter().filter(|a| a.formed).count(),
        2,
        "pump + reservoir formed before the save"
    );
    let geom_of = |w: &ServerWorld, free: EntityId| {
        w.chambers
            .iter()
            .find(|a| a.free_board == free && a.formed)
            .expect("formed assembly")
            .chamber
            .geom
            .clone()
    };
    let pump_geom_before = geom_of(&w, f.upper);
    let res_geom_before = geom_of(&w, f.res_upper.expect("reservoir free board"));
    // Align to a hot boundary with the book fully consumed.
    for _ in 0..6 {
        settle(&mut w, f.ada, 1);
    }
    let snapshot_of = |w: &ServerWorld| w.hot.entries[0].site.hearth_snapshot();
    let bytes = w.to_save().to_bytes();
    let mut loaded = ServerWorld::from_save(
        w.data.clone(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("reads"),
        w.terrain.clone(),
    );
    // Both chambers re-form after load with identical geometry.
    let pump_free = |w: &ServerWorld| {
        let a = w
            .chambers
            .iter()
            .find(|x| x.formed && x.transfer_target.is_some())
            .expect("pump re-formed and re-linked after load");
        (a.free_board, a.transfer_target.unwrap())
    };
    for _ in 0..60 {
        loaded.step();
    }
    let (lupper, res_free) = pump_free(&loaded);
    assert_eq!(
        geom_of(&loaded, lupper),
        pump_geom_before,
        "pump geometry identical after load"
    );
    assert_eq!(
        geom_of(&loaded, res_free),
        res_geom_before,
        "reservoir geometry identical after load"
    );
    // Hosted continuation, override live: restore the same bytes
    // again and pump both identically; the runs must agree bit for
    // bit while routed flow actually moves under the override.
    let ride = |w: &mut ServerWorld, f: &Forge| {
        let (upper, res) = pump_free(w);
        let mut lf = f.clone();
        lf.ada = w.avatar_of("bob");
        lf.upper = upper;
        lf.res_upper = Some(res);
        pump_for(w, &lf, 23.0)
    };
    let books_a = ride(&mut loaded, &f);
    let mut loaded2 = ServerWorld::from_save(
        w.data.clone(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("reads"),
        w.terrain.clone(),
    );
    for _ in 0..60 {
        loaded2.step();
    }
    let books_b = ride(&mut loaded2, &f);
    println!(
        "loaded resume: routed {:.3} mol in 23 s, peak bed {:.0} C",
        books_a.routed_mol, books_a.peak_bed_c
    );
    assert!(books_a.routed_mol > 0.5, "routed flow resumed after load");
    assert_eq!(
        books_a.routed_mol, books_b.routed_mol,
        "hosted continuations route bit-identically (override active)"
    );
    assert_eq!(
        snapshot_of(&loaded),
        snapshot_of(&loaded2),
        "hosted continuation bit-exact between restores"
    );
    assert_eq!(
        loaded.hot.entries[0].site.charge_bulk(),
        loaded2.hot.entries[0].site.charge_bulk(),
        "charge bulk bit-exact after hosted continuation"
    );
}

/// R-B3: per-cluster enclosures — an oak house (more reaction-row
/// lumps than the clamp) neither excludes the charcoal clamp nor
/// rebuilds/resyncs it when timber elsewhere moves.
#[test]
fn clusters_isolate_house_timber_from_the_clamp() {
    let (mut w, f) = stage_forge(true);
    let centre = w.world.bodies[w.index(f.ada).unwrap()].structure.position[0];
    let logs = stage_clamp_pile(&mut w, &f, centre - f.east * 1.6, true, 2);
    // Oak house: 25 posts (more reaction lumps than the pile's 18).
    let oak_density = Densities::from_data(&creeer_data::Data::base())
        .expect("packs")
        .material("oak_green")
        .expect("oak row")
        .density;
    let turn = DQuat::from_mat3(&DMat3::from_cols(f.east, f.up, -f.north)).normalize();
    let mut posts = Vec::new();
    for ix in -2..=2 {
        for iz in -2..=2 {
            #[allow(clippy::cast_precision_loss)]
            let c = w.ground_under(
                centre + f.east * 2.4 + f.east * (ix as f64 * 0.15) + f.north * (iz as f64 * 0.15),
            );
            posts.push(box_solid(
                &mut w,
                DVec3::new(0.075, 0.6, 0.075),
                "oak_green",
                oak_density,
                c + f.up * 0.6,
                turn,
            ));
        }
    }
    settle(&mut w, f.ada, 120);
    settle(&mut w, f.ada, 60);
    fn cluster_of(w: &ServerWorld, member: EntityId) -> &super::heat_live_enclosure::Cluster {
        w.heat_live
            .clusters
            .iter()
            .find(|c| c.members.contains(&member))
            .expect("cluster")
    }
    let (clamp_key, clamp_rebuilds, house_rebuilds) = (
        cluster_of(&w, logs[0]).key.clone(),
        cluster_of(&w, logs[0]).rebuilds,
        cluster_of(&w, posts[0]).rebuilds,
    );
    assert!(
        !cluster_of(&w, logs[0]).registry.is_empty(),
        "clamp encloses beside house"
    );
    // Mutate one house post (its matter moves): only the house
    // cluster rebuilds. (A bare revision bump no longer keys a
    // rebuild — mark/spec commits must not buy one, round 2.)
    let post0 = w.index(posts[0]).unwrap();
    w.world.bodies[post0].structure.position[0] += f.up * 0.10;
    w.heat_live.enclosure_credit_s = 0.0;
    w.enclosure_live_step(1.0);
    assert_eq!(
        cluster_of(&w, logs[0]).key,
        clamp_key,
        "clamp key untouched"
    );
    assert_eq!(
        cluster_of(&w, logs[0]).rebuilds,
        clamp_rebuilds,
        "clamp not rebuilt"
    );
    assert!(
        cluster_of(&w, posts[0]).rebuilds > house_rebuilds,
        "house rebuilt"
    );
    // And the clamp still chars on the sealed bands (300 s).
    for _ in 0..300 * 60 {
        settle(&mut w, f.ada, 1);
    }
    let clamp = cluster_of(&w, logs[0]);
    let enc = &clamp.registry.enclosures()[0];
    let h = enc.hearth();
    let (ch, vg) = (
        h.lumps.iter().map(|x| x.lump.char_kg()).sum::<f64>(),
        h.lumps.iter().map(|x| x.lump.virgin_kg()).sum::<f64>(),
    );
    println!(
        "house+clamp: char {ch:.2} virgin {vg:.2} leak {:.3}",
        enc.ports().leak_area_m2
    );
    assert!(
        ch >= 4.5 && vg <= 1.0,
        "clamp charred beside house ({ch:.2}/{vg:.2})"
    );
}
