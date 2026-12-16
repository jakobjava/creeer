//! Live-hook hosted tests, part 3: shaft-chamber consumption,
//! the live enclosure feed, save round-trip, and the tick gate.

use super::heat_live_tests::{
    BOARD_L, BOARD_THICK, BOARD_W, Forge, box_solid, settle, stage_forge,
};
use super::heat_live_tests2::pump_for;
use super::solids::body_for_solid;
use super::tests4::stage_forge_reservoir;
use super::*;
use creeer_math::det;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::message::{Command, MechCommand};
use creeer_sim::heat_state::SolidHeat;
use creeer_sim::items::kit::Densities;
use creeer_sim::mech_world::{CrankBoardGeom, MechKind, MountHost};
use creeer_sim::solid::{FaceSurface, SolidBody, shapes};
use std::f64::consts::TAU;
use std::time::Instant;

/// The step-6 crank layout (settled sweep, same numbers as the sim rig).
fn crank_geom(grip_lever_m: f64) -> CrankBoardGeom {
    let probe = CrankBoardGeom {
        crank_radius_m: 0.07,
        rod_len_m: 0.80,
        hinge_m: [0.498, 0.418],
        closed_angle_rad: 0.0,
    };
    let mut min_a = f64::INFINITY;
    for k in 0..720 {
        let th = f64::from(k) * TAU / 720.0;
        let a = probe.board_angle(th, grip_lever_m).expect("assembles");
        min_a = min_a.min(a);
    }
    CrankBoardGeom {
        closed_angle_rad: min_a - det::asin(0.02 / BOARD_L),
        ..probe
    }
}

/// Shaft consumption: booked nozzle moles route into the joined site.
#[test]
fn shaft_chamber_flows_route_into_the_joined_site() {
    let (mut w, f) = stage_forge(true);
    settle(&mut w, f.ada, 30);
    assert_eq!(w.hot.entries.len(), 1, "site discovered");
    let geom = w.chambers[0].chamber.geom.clone();
    let axle_pos = f.hinge + f.east * 0.7 + f.up * 0.3;
    let mw = &mut w.mech.world;
    let axle = mw.mount_axle(MountHost::World, axle_pos, f.axis, 0.04, 0.6);
    let crank = mw
        .attach_to_axle(axle, MechKind::Crank { arm_radius: 0.35 }, 0.0)
        .expect("crank part");
    // Oak board weight referred to train: m*g/2 at the tip coordinate.
    let oak_density = w
        .items
        .densities
        .as_ref()
        .unwrap()
        .material("oak_green")
        .unwrap()
        .density;
    let bias_n = -(oak_density * BOARD_L * BOARD_W * BOARD_THICK) * 9.806_65 * 0.5;
    // Tuyere bore sized for the crank (hand bore over-blows at crank cadence).
    let mut geom = geom;
    geom.nozzle.area_m2 = 2.0e-4;
    let asm = mw
        .mount_shaft_chamber(
            axle,
            geom.clone(),
            crank_geom(geom.grip_lever_m),
            bias_n,
            0.0,
            101_325.0,
        )
        .expect("mounts");
    w.bind_shaft_nozzle(asm, f.nozzle);
    w.apply(
        &Command::Mech(MechCommand::Crank { crank, dir: 1 }),
        Some(f.ada),
    )
    .expect("ada cranks");
    for _ in 0..3600 {
        settle(&mut w, f.ada, 1);
    }
    let routed = w.heat_live.shaft_routed_mol;
    let bed_k = w.hot.entries[0].site.bed_temperature_k();
    println!(
        "shaft: routed {routed:.3} mol/60s bed {bed_k:.0}K vented {:.3}",
        w.heat_live.shaft_vented_mol
    );
    assert!(routed > 0.5, "shaft nozzle moles routed: {routed}");
    assert!(w.heat_live.shaft_pending_mol.is_empty(), "pending drained");
    assert!(bed_k > 950.0, "the bed responded to routed air: {bed_k} K");
    w.apply(
        &Command::Mech(MechCommand::Crank { crank: 0, dir: 0 }),
        Some(f.ada),
    )
    .expect("ada lets go");
    for _ in 0..600 {
        settle(&mut w, f.ada, 1);
    }
    let after = w.heat_live.shaft_routed_mol;
    println!("shaft after crank-off +10 s: routed {after:.3} (was {routed:.3})");
    assert!(
        after - routed < 0.05 * routed.max(1.0),
        "stopped (grew {})",
        after - routed
    );
}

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
    for layer in 0..layers {
        for iz in -1..=1 {
            for _ix in -1..=1 {
                #[allow(clippy::cast_precision_loss)]
                let c =
                    ground + f0.north * (iz as f64 * 0.06) + f0.up * (0.045 + layer as f64 * 0.09);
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

/// Save round-trip (brief test 5): re-form + bit-exact resume + reroute.
#[test]
fn a_saved_forge_resumes_bit_exact_and_reforms_its_chamber() {
    let (mut w, f) = stage_forge_reservoir();
    settle(&mut w, f.ada, 30);
    let books = pump_for(&mut w, &f, 60.0);
    assert!(books.routed_mol > 0.5, "routed flow ran before the save");
    let geom_before = w
        .chambers
        .iter()
        .find(|a| a.free_board == f.upper)
        .expect("pump")
        .chamber
        .geom
        .clone();
    // Align to a hot boundary with the book fully consumed.
    for _ in 0..6 {
        settle(&mut w, f.ada, 1);
    }
    let snapshot_of = |w: &ServerWorld| w.hot.entries[0].site.hearth_snapshot();
    let _mid = snapshot_of(&w);
    let bytes = w.to_save().to_bytes();
    let save = creeer_sim::save::Save::from_bytes(&bytes).expect("reads");
    let mut loaded = ServerWorld::from_save(w.data.clone(), save, w.terrain.clone());
    // One hot call each from the same state: snapshots stay equal.
    w.hot_sites_step(0.1);
    loaded.hot_sites_step(0.1);
    assert_eq!(
        snapshot_of(&loaded),
        snapshot_of(&w),
        "restored site steps identically"
    );
    for _ in 0..600 {
        w.hot_sites_step(0.1);
        loaded.hot_sites_step(0.1);
    }
    assert_eq!(
        snapshot_of(&loaded),
        snapshot_of(&w),
        "continuation bit-exact"
    );
    assert_eq!(
        loaded.hot.entries[0].site.charge_bulk(),
        w.hot.entries[0].site.charge_bulk(),
        "charge bulk bit-exact after continuation"
    );
    // Loaded world: the chamber re-forms with identical geometry
    // and routed flow resumes under the hand.
    for _ in 0..60 {
        loaded.step();
    }
    let (geom, free) = {
        let a = loaded
            .chambers
            .iter()
            .find(|a| a.free_board == f.upper && a.formed)
            .expect("pump chamber re-formed after load");
        (a.chamber.geom.clone(), a.free_board)
    };
    assert_eq!(geom, geom_before, "re-formed geometry identical");
    // A fresh avatar stands in the loaded world (the original's
    // person travelled fallen through the pump run).
    let lada = loaded.avatar_of("bob");
    let lupper = free;
    let mut lf = f.clone();
    lf.ada = lada;
    lf.upper = lupper;
    let books2 = pump_for(&mut loaded, &lf, 23.0);
    println!(
        "loaded resume: routed {:.3} mol in 23 s, peak bed {:.0} C",
        books2.routed_mol, books2.peak_bed_c
    );
    assert!(books2.routed_mol > 0.5, "routed flow resumed after load");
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
    fn cluster_of<'a>(
        w: &'a ServerWorld,
        member: EntityId,
    ) -> &'a super::heat_live_enclosure::Cluster {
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
    // Mutate one house post: only the house cluster rebuilds.
    w.solids.bodies.get_mut(&posts[0]).expect("post").revision += 1;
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
