//! Live-hook hosted tests, part 3: shaft-chamber consumption,
//! the live enclosure feed, save round-trip, and the tick gate.

use super::heat_live_tests::{
    BOARD_L, BOARD_THICK, BOARD_W, Forge, settle, stage_forge, stage_forge_reservoir,
};
use super::heat_live_tests2::pump_for;
use super::solids::body_for_solid;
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

/// Shaft consumption (brief interface 2): a shaft chamber's booked
/// nozzle moles are consumed after the mech step and routed into
/// the joined site; stopping the crank stops the routing.
#[test]
fn shaft_chamber_flows_route_into_the_joined_site() {
    let (mut w, f) = stage_forge(true);
    settle(&mut w, f.ada, 30);
    assert_eq!(w.hot.entries.len(), 1, "site discovered");
    let geom = w.chambers[0].chamber.geom.clone();
    let axle_pos = f.hinge + f.east * 0.7 + f.up * 0.3;
    let axle = w
        .mech
        .world
        .mount_axle(MountHost::World, axle_pos, f.axis, 0.04, 0.6);
    let crank = w
        .mech
        .world
        .attach_to_axle(axle, MechKind::Crank { arm_radius: 0.35 }, 0.0)
        .expect("crank part");
    // Oak board weight referred to train: m*g/2 at the tip coordinate.
    let oak_density = Densities::from_data(&creeer_data::Data::base())
        .expect("packs")
        .material("oak_green")
        .expect("oak row")
        .density;
    let bias_n = -(oak_density * BOARD_L * BOARD_W * BOARD_THICK) * 9.806_65 * 0.5;
    // Tuyere bore sized for the crank (the hand bellows' bore at
    // crank cadence over-blows the bed past its quench cliff).
    let mut geom = geom;
    geom.nozzle.area_m2 = 2.0e-4;
    let asm = w
        .mech
        .world
        .mount_shaft_chamber(
            axle,
            geom.clone(),
            crank_geom(geom.grip_lever_m),
            bias_n,
            0.0,
            101_325.0,
        )
        .expect("shaft chamber mounts");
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
        "shaft: routed {routed:.3} mol in 60 s, pending {:?}, bed {bed_k:.0} K, vented {:.3}",
        w.heat_live.shaft_pending_mol, w.heat_live.shaft_vented_mol
    );
    assert!(routed > 0.5, "shaft nozzle moles routed: {routed}");
    assert!(
        w.heat_live.shaft_pending_mol.is_empty(),
        "pending drained at the hot boundary"
    );
    assert!(bed_k > 950.0, "the bed responded to routed air: {bed_k} K");
    w.apply(
        &Command::Mech(MechCommand::Crank { crank: 0, dir: 0 }),
        Some(f.ada),
    )
    .expect("ada lets go of the crank");
    for _ in 0..600 {
        settle(&mut w, f.ada, 1);
    }
    let after = w.heat_live.shaft_routed_mol;
    println!("shaft after crank-off +10 s: routed {after:.3} (was {routed:.3})");
    assert!(
        after - routed < 0.05 * routed.max(1.0),
        "routing stopped with the crank (grew {})",
        after - routed
    );
}

/// One clamp pile of spruce log solids (18 x ~1 kg, 3x3x2) at a
/// ground spot east `offset` of `centre`, covered per `sealed`,
/// lit at the step-4 rig's kindling state once settled.
fn stage_clamp_pile(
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
                let cell = shapes::cell_box(
                    DVec3::ZERO,
                    DVec3::new(0.225, 0.045, 0.0295),
                    FaceSurface::CutWood,
                )
                .expect("log cell");
                let mut solid = SolidBody::from_cells(vec![cell], "spruce_c24", spruce, None);
                let shift = solid.recenter();
                let body =
                    body_for_solid(&solid, c + turn * shift, turn, w.items.densities.as_ref())
                        .expect("log body");
                let id = w.add_unlifted(body);
                w.solids.bodies.insert(id, solid);
                logs.push(id);
            }
        }
    }
    settle(w, f0.ada, 120);
    // Cover solids (clay_unfired earth): sealed = one great slab
    // over the pile; vented = two banks leaving the top open (the
    // step-4 shell-below geometry: leaks exhaust at the top).
    #[allow(clippy::cast_precision_loss)]
    let pile_c = ground + f0.up * (layers as f64 * 0.045);
    let mut cover = |half: DVec3, at: DVec3| {
        let cell = shapes::cell_box(DVec3::ZERO, half, FaceSurface::CutWood).expect("cover cell");
        let mut solid = SolidBody::from_cells(vec![cell], "clay_unfired", 1600.0, None);
        let shift = solid.recenter();
        let body = body_for_solid(&solid, at + turn * shift, turn, w.items.densities.as_ref())
            .expect("cover body");
        let id = w.add_unlifted(body);
        if sealed {
            let idx = w.index(id).unwrap();
            w.world.bodies[idx]
                .structure
                .set_support(0, creeer_physics::structure::Support::Clamped);
        }
        w.solids.bodies.insert(id, solid);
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

/// One enclosure arm (brief test 3): a hosted clamp pile, sealed
/// or vented, in its own world (the registry's v1 ports are shared
/// across components in one rebuild, so arms run separately).
fn enclosure_arm(sealed: bool) -> (f64, f64, f64) {
    let (mut w, f) = stage_forge(true);
    let centre = w.world.bodies[w.index(f.ada).unwrap()].structure.position[0];
    stage_clamp_pile(&mut w, &f, centre + f.east * 1.6, sealed, 2);
    settle(&mut w, f.ada, 60);
    assert_eq!(
        w.heat_live.enclosures.len(),
        1,
        "the pile forms one enclosure"
    );
    for _ in 0..300 * 60 {
        settle(&mut w, f.ada, 1);
    }
    let enc = &w.heat_live.enclosures.enclosures()[0];
    let h = enc.hearth();
    (
        h.lumps.iter().map(|x| x.lump.char_kg()).sum::<f64>(),
        h.lumps.iter().map(|x| x.lump.virgin_kg()).sum::<f64>(),
        enc.ports().leak_area_m2,
    )
}

/// Live enclosure (brief test 3): sealed chars (step-4 bands)
/// while the vented arm stands as brands, registry rebuilt from
/// live matter in both.
#[test]
fn live_enclosures_char_sealed_and_brand_vented() {
    let (ch_s, vg_s, leak_s) = enclosure_arm(true);
    println!("sealed arm: char {ch_s:.2} kg virgin {vg_s:.2} kg leak {leak_s:.3} m2");
    let (ch_v, vg_v, leak_v) = enclosure_arm(false);
    println!("vented arm: char {ch_v:.2} kg virgin {vg_v:.2} kg leak {leak_v:.3} m2");
    assert_eq!(leak_s, 0.0, "sealed pile leak ports from full cover");
    assert!(
        leak_v > 0.15,
        "vented leak ports measured from cover gaps: {leak_v}"
    );
    assert!(
        ch_s >= 4.5,
        "sealed char yield {ch_s:.2} kg (step-4 band ~5.2)"
    );
    assert!(vg_s <= 1.0, "sealed brands {vg_s:.2} kg (step-4: ~0)");
    assert!(vg_v >= 5.0, "vented brands {vg_v:.2} kg (step-4 arm: ~7.3)");
    assert!(ch_v <= 4.0, "vented char {ch_v:.2} kg (step-4 arm: ~3.2)");
}

/// Save round-trip (brief test 5): mid-burn save/load re-forms the
/// chamber identically, the site resumes bit-exact (step 9), and
/// routed flow resumes on the loaded world.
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
        .expect("pump formed")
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
    let mut loaded = ServerWorld::from_save(
        w.data.clone(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("reads"),
        w.terrain.clone(),
    );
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
    let (lada, lupper) = {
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
        (loaded.avatar_of("bob"), free)
    };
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

/// Perf (brief test 6): worst hosted tick with formation, routing
/// (pumping) and the live enclosure all live, clean-window gate.
#[test]
fn hosted_tick_stays_in_budget_with_live_heat_bookkeeping() {
    let (mut w, f) = stage_forge_reservoir();
    let centre = w.world.bodies[w.index(f.ada).unwrap()].structure.position[0];
    stage_clamp_pile(&mut w, &f, centre - f.east * 1.6, true, 1);
    settle(&mut w, f.ada, 30);
    assert_eq!(w.heat_live.enclosures.len(), 1, "clamp enclosure live");
    assert!(
        w.chambers.iter().filter(|a| a.formed).count() >= 2,
        "chambers formed"
    );
    // Evidence print: hand-pumping tick cost with hooks live
    // (base avatar/group physics dominates; profiled separately,
    // ADR addendum) — then the gate itself runs in the scene
    // forest form (no avatar body): formation scan per tick,
    // reservoir outflow routing at each hot call, enclosure
    // rebuild-check + 1 Hz steps all live, avatar physics absent.
    let t_pump = Instant::now();
    let _ = pump_for(&mut w, &f, 2.0);
    println!(
        "pumping ticks: {:.2} ms/tick average over the run (avatar + hooks live)",
        t_pump.elapsed().as_secs_f64() * 1e3 / 216.0
    );
    let map = w.world.retain_bodies(|i, _| w.ids[i] != f.ada);
    w.surroundings.retain(&map);
    (w.ids, w.players) = (
        map.iter()
            .zip(&w.ids)
            .filter_map(|(m, id)| m.map(|_| *id))
            .collect(),
        map.iter()
            .zip(&w.players)
            .filter_map(|(m, p)| m.map(|_| p.clone()))
            .collect(),
    );
    w.reindex();
    for _ in 0..120 {
        w.step();
    }
    let mut samples: Vec<f64> = Vec::with_capacity(3600);
    for _ in 0..3600 {
        let t0 = Instant::now();
        w.step();
        samples.push(t0.elapsed().as_secs_f64() * 1e3);
    }
    println!(
        "hosted ticks: p50 {:.3} ms p99 {:.3} ms max {:.3} ms clean60={}",
        crate::world::heat_scene::percentile(&samples, 50.0),
        crate::world::heat_scene::percentile(&samples, 99.0),
        samples.iter().copied().fold(0.0, f64::max),
        crate::world::heat_scene::tick_gates_pass(&samples, 60)
    );
    assert!(
        crate::world::heat_scene::tick_gates_pass(&samples, 60),
        "some 60-tick window inside both gates (worst <=5 ms, p99 <=2 ms)"
    );
}
