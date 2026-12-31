//! G3.2 forge E2E test 3: molten bronze pour into the hollow fired-clay bar
//! mould -> solidified `SolidBody` with conserved mass and synthesized alloy
//! `MatterLaw` (`alloy_curves.ron`) -> plus `advance_sleep` overnight burn.

use super::forge_preview::ForgeSite;
use super::sleep_skip::SleepStop;
use super::tests::world;
use super::*;
use creeer_math::glam::{DMat3, DQuat};
use creeer_physics::structure::Support;
use creeer_sim::heat_state::{AmbientLink, Lump};
use creeer_sim::items::pool::LiquidPool;
use creeer_sim::items::pour::{DrainParams, drain};
use creeer_sim::items::{Bulk, Form, Item};

pub(super) const AMBIENT_K: f64 = 293.15;

pub(super) fn settle_player(w: &mut ServerWorld, ada: EntityId, ticks: u32) {
    let idle = AvatarInput::default();
    for _ in 0..ticks {
        w.steer(ada, &idle);
        w.step();
    }
}

pub(super) fn frame_quat(east: DVec3, up: DVec3, north: DVec3) -> DQuat {
    DQuat::from_mat3(&DMat3::from_cols(east, up, north)).normalize()
}

pub(super) fn set_pose(w: &mut ServerWorld, id: EntityId, pos: DVec3, turn: DQuat) {
    let i = w.index(id).expect("body exists");
    let b = &mut w.world.bodies[i];
    b.structure.position[0] = pos;
    b.structure.orientation[0] = turn;
    b.structure.velocity[0] = DVec3::ZERO;
    b.structure.angular_velocity[0] = DVec3::ZERO;
    b.solver.reset_history(&b.structure);
    b.wake();
}

pub(super) fn clamp_id(w: &mut ServerWorld, id: EntityId) {
    let i = w.index(id).expect("body exists");
    w.world.bodies[i].structure.set_support(0, Support::Clamped);
    w.world.bodies[i].wake();
}

pub(super) fn bronze_bulk(w: &ServerWorld, mass: f64, temp_k: f64) -> Bulk {
    let d = w.items.densities.as_ref().expect("densities loaded");
    LiquidPool::from_element_masses(
        &[
            ("copper_c11000".to_owned(), 0.9 * mass),
            ("tin_white".to_owned(), 0.1 * mass),
        ],
        temp_k,
        d.materials(),
    )
    .expect("bronze pool")
    .into_bulk()
}

pub(super) fn load_crucible(w: &mut ServerWorld, crucible_id: EntityId, charge: Bulk) {
    let Item::Piece(_, inside) = w.items.bodies.get_mut(&crucible_id).expect("crucible") else {
        panic!("crucible must be Item::Piece");
    };
    inside.clear();
    inside.push(Item::Bulk(charge));
    let mass = w.items.bodies[&crucible_id].mass();
    if let Some(i) = w.index(crucible_id) {
        let b = &mut w.world.bodies[i];
        b.solver.set_mass(&mut b.structure, 0, mass);
    }
}

pub(super) fn bulk_of(w: &ServerWorld, id: EntityId) -> Bulk {
    match &w.items.bodies[&id] {
        Item::Bulk(b) => b.clone(),
        other => panic!("expected Item::Bulk, got {other:?}"),
    }
}

pub(super) fn charge_of(w: &ServerWorld, crucible_id: EntityId) -> Bulk {
    match &w.items.bodies[&crucible_id] {
        Item::Piece(_, inside) => match &inside[0] {
            Item::Bulk(b) => b.clone(),
            other => panic!("expected charge bulk, got {other:?}"),
        },
        other => panic!("expected crucible piece, got {other:?}"),
    }
}

pub(super) fn staged_forge() -> (ServerWorld, ForgeSite, EntityId) {
    let mut w = world();
    let site = w.prepare_forge_preview();
    // The tinder laid already between the coals and the wall.
    let q = frame_quat(site.east, site.up(), site.north);
    set_pose(&mut w, site.tinder, site.at(0.249, 0.0495, 0.05), q);
    (0..30).for_each(|_| w.step());
    let ada = w.avatar_of("forge_e2e");
    (w, site, ada)
}

#[test]
fn forge_e2e_pour_solidify_alloy_matterlaw_and_overnight_sleep() {
    let (mut w, site, _ada) = staged_forge();
    let densities = w.items.densities.clone().expect("densities loaded");
    let table = densities.materials().clone();

    let molten = bronze_bulk(&w, 0.50, 1400.0);
    load_crucible(&mut w, site.crucible, molten);
    let (mould_size, mould_wall) = match &w.items.bodies[&site.bar_mould] {
        Item::Piece(p, _) => match p.form {
            Form::Block { size } => (size, p.wall),
            other => panic!("expected Block bar_mould, got {other:?}"),
        },
        other => panic!("expected bar_mould piece, got {other:?}"),
    };
    let inner = mould_size - DVec3::splat(2.0 * mould_wall);
    let capacity = inner.x * inner.y * inner.z;

    // Pour via sim lumped drain (no player pour Command exists yet in G3.2).
    let (mut src, mut dst) = (
        LiquidPool::from_bulk(charge_of(&w, site.crucible)),
        LiquidPool::from_bulk(Bulk {
            mass: 0.0,
            composition: vec![("copper_c11000".to_owned(), 1.0)],
            temperature: AMBIENT_K,
            specific_heat: 385.0,
            grain: 0.0,
            bulk_density: 8743.0,
            phase_fraction_solid: 0.0,
        }),
    );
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
        let moved = drain(&mut src, &mut dst, &table, &params);
        poured_kg += moved;
        if moved <= 0.0 {
            break;
        }
    }
    assert!(poured_kg > 0.1, "poured molten bronze: {poured_kg:.4} kg");
    if let Some(Item::Piece(_, inside)) = w.items.bodies.get_mut(&site.crucible) {
        inside[0] = Item::Bulk(src.into_bulk());
    }
    if let Some(Item::Piece(_, inside)) = w.items.bodies.get_mut(&site.bar_mould) {
        inside.push(Item::Bulk(dst.into_bulk()));
    }

    // Step normal 60 Hz ticks first to verify casting_member prevents lay_resting
    // from stealing the active mould, then finish cooling at the 10 Hz thermal rate
    // (a thick fired-clay bar mould takes minutes to solidify by Chvorinov's rule).
    let mut born = None;
    for _ in 0..300 {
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
    assert!(
        born.is_some() || w.items.bodies.contains_key(&site.bar_mould),
        "active molten mould must not be laid to sleep by lay_resting"
    );
    let mut extra_s = 0.0_f64;
    if born.is_none() {
        for _ in 0..6000 {
            w.hot_casts_step(0.1);
            extra_s += 0.1;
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
    }
    if born.is_none()
        && let Item::Piece(_, inside) = &w.items.bodies[&site.bar_mould]
    {
        eprintln!(
            "Test 3 DIAG after {:.1}s: mould inside={:?}",
            5.0 + extra_s,
            inside
                .iter()
                .map(|it| match it {
                    Item::Bulk(b) => (b.mass, b.temperature, b.phase_fraction_solid),
                    _ => (0.0, 0.0, 0.0),
                })
                .collect::<Vec<_>>()
        );
    }
    eprintln!(
        "Test 3 solidification took {:.1} s total (5.0s live ticks + {extra_s:.1}s 10Hz)",
        5.0 + extra_s
    );
    let (_born_id, casting) = born.expect("mould pool froze into a Cu-Sn SolidBody");
    let sound = densities
        .alloys()
        .sound_density(&casting.alloy)
        .expect("Cu-Sn sound density from alloy_curves.ron");
    let porosity = 1.0 - casting.density / sound;
    let law = densities
        .law_for_solid(&casting)
        .expect("cast solid synthesizes real alloy MatterLaw");
    eprintln!(
        "Test 3 cast: mat={} poured={poured_kg:.5} kg born={:.5} kg density={:.1} sound={sound:.1} porosity={porosity:.4} yield={:.1} MPa UTS={:.1} MPa H={:.2} GPa",
        casting.material,
        casting.mass(),
        casting.density,
        law.yield_strength * 1e-6,
        law.ultimate * 1e-6,
        law.hardness * 1e-9,
    );
    assert!((casting.mass() - poured_kg).abs() < 1e-6 * poured_kg.max(1.0));
    assert!((-1e-9..=0.20).contains(&porosity), "porosity {porosity}");
    assert!(
        law.yield_strength > 50.0e6 && law.ultimate > law.yield_strength && law.hardness > 0.4e9
    );

    let bronze_row = densities
        .material("bronze_sn10_cast")
        .expect("bronze")
        .clone();
    let mut lump = Lump::from_solid(
        &casting,
        &bronze_row,
        AMBIENT_K,
        AMBIENT_K,
        101_325.0,
        9.81,
        AmbientLink::StillAir,
    );
    let t_born = lump.core_k();
    for _ in 0..600 {
        lump.step(0.1);
    }
    assert!(lump.core_k() < t_born - 100.0);

    // Overnight sleep burn on a fresh lit forge charcoal charge.
    let (mut w, site, ada) = staged_forge();
    let char_row = densities
        .material("charcoal_wood")
        .expect("charcoal")
        .clone();
    let mut hot_bed = Bulk::of(&char_row, 0.50, 950.0);
    hot_bed.grain = 0.03;
    *w.items.bodies.get_mut(&site.charcoal_bed).unwrap() = Item::Bulk(hot_bed);
    let sleep_chg = bronze_bulk(&w, 0.20, AMBIENT_K);
    load_crucible(&mut w, site.crucible, sleep_chg);
    let q = frame_quat(site.east, site.up(), site.north);
    set_pose(&mut w, site.crucible, site.at(0.14, 0.085, 0.05), q);
    clamp_id(&mut w, site.hearth_floor);
    clamp_id(&mut w, site.crucible);
    clamp_id(&mut w, site.charcoal_bed);
    settle_player(&mut w, ada, 30);
    assert_eq!(w.hot.entries.len(), 1, "forge site active for sleep");
    w.hot.entries[0].site.set_airflow_m3_s(300.0 * 1e-3 / 60.0);
    let (m0, t0, c0) = {
        let e = &w.hot.entries[0].site;
        (
            e.bed_mass_kg(),
            e.bed_temperature_k(),
            e.charge_bulk().clone(),
        )
    };
    if let Item::Bulk(b) = w.items.bodies.get_mut(&site.charcoal_bed).unwrap() {
        b.mass = m0;
        b.temperature = t0;
    }
    if let Item::Piece(_, inside) = w.items.bodies.get_mut(&site.crucible).unwrap() {
        inside[0] = Item::Bulk(c0.clone());
    }
    let report = w.advance_sleep(8.0 * 3600.0).expect("overnight sleep");
    let bed1 = bulk_of(&w, site.charcoal_bed);
    let chg1 = charge_of(&w, site.crucible);
    eprintln!(
        "Test 3 sleep (8h): stop={:?} steps={} bed_mass {m0:.4}->{:.4} kg bed_T {t0:.1}->{:.1} K charge_T {:.1}->{:.1} K",
        report.stop, report.steps, bed1.mass, bed1.temperature, c0.temperature, chg1.temperature,
    );
    assert_eq!(report.stop, SleepStop::Completed);
    assert!(bed1.mass < m0 && bed1.mass >= 0.0 && bed1.mass.is_finite());
    assert!((chg1.mass - c0.mass).abs() < 1e-12);
    assert!(bed1.temperature.is_finite() && chg1.temperature.is_finite());
}

/// Sustained hand-blast rate (300 L/min, research 2.5 / heat_scene band) on a
/// compact 10 cm fired-clay hearth block raises bed past 1300 K and melts the
/// bronze crucible charge (`phase_fraction_solid < 1.0`).
pub(super) fn verify_sustained_blast_melts_crucible(
    d: &creeer_sim::items::kit::Densities,
    char_row: &creeer_materials::Material,
) {
    let (mut wm, sitem, adam) = staged_forge();
    let cell_m = creeer_sim::solid::shapes::cell_box(
        DVec3::ZERO,
        DVec3::new(0.075, 0.05, 0.075),
        creeer_sim::solid::FaceSurface::Natural,
    )
    .expect("compact hearth cell");
    let mut hm = creeer_sim::solid::SolidBody::from_cells(
        vec![cell_m],
        "fired_clay",
        d.of("fired_clay").expect("fired_clay"),
        None,
    );
    let hs = hm.recenter();
    let qm = frame_quat(sitem.east, sitem.up(), sitem.north);
    let hb = super::solids::body_for_solid(
        &hm,
        sitem.at(0.0, 0.05, -0.5) + qm * hs,
        qm,
        wm.items.densities.as_ref(),
    )
    .expect("hearth body");
    let hid = wm.add_unlifted(hb);
    wm.solids.bodies.insert(hid, hm);
    clamp_id(&mut wm, hid);
    let mut mb = Bulk::of(char_row, 1.0, 950.0);
    mb.grain = 0.03;
    let mbi = Item::Bulk(mb.clone());
    let mbh = mb.mound().middle();
    let mut mbb = super::item_bodies::body_of(
        &mbi,
        sitem.at(0.05, 0.10 + mbh + 0.002, -0.5),
        wm.items.densities.as_ref(),
    );
    mbb.structure.orientation[0] = qm;
    let mbid = wm.add_unlifted(mbb);
    clamp_id(&mut wm, mbid);
    wm.items.bodies.insert(mbid, mbi);
    let mut cp = creeer_sim::items::Piece::solid(
        "fired_clay",
        d.of("fired_clay").expect("fired_clay"),
        Form::Block {
            size: DVec3::splat(0.06),
        },
    );
    cp.wall = 0.005;
    let ci = Item::Piece(cp, vec![Item::Bulk(bronze_bulk(&wm, 0.2, AMBIENT_K))]);
    let mut cb = super::item_bodies::body_of(
        &ci,
        sitem.at(-0.05, 0.13, -0.5),
        wm.items.densities.as_ref(),
    );
    cb.structure.orientation[0] = qm;
    let cid = wm.add_unlifted(cb);
    clamp_id(&mut wm, cid);
    wm.items.bodies.insert(cid, ci);
    settle_player(&mut wm, adam, 60);
    let e_m = wm
        .hot
        .entries
        .iter_mut()
        .find(|e| e.bed == mbid)
        .expect("compact hearth discovered");
    e_m.site.set_airflow_m3_s(300.0 * 1e-3 / 60.0);
    let (mut melt_peak_k, mut melt_min_solid) = (0.0_f64, 1.0_f64);
    for _ in 0..1800 {
        wm.hot_sites_step(0.1);
        if let Some(e) = wm.hot.entries.iter().find(|e| e.bed == mbid) {
            melt_peak_k = melt_peak_k.max(e.site.bed_temperature_k());
            melt_min_solid = melt_min_solid.min(e.site.charge_bulk().phase_fraction_solid);
            if melt_min_solid < 0.99 {
                break;
            }
        }
    }
    let melt_chg = charge_of(&wm, cid);
    eprintln!(
        "Test 2 melt (300 L/min): peak_bed={melt_peak_k:.1} K charge_T={:.1} K min_solid_frac={melt_min_solid:.3}",
        melt_chg.temperature
    );
    assert!(
        melt_peak_k > 1300.0,
        "hearth reached smelting temp ({melt_peak_k:.1} K)"
    );
    assert!(
        melt_min_solid < 1.0,
        "crucible bronze charge melted ({melt_min_solid:.3})"
    );
}
