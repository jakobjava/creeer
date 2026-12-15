//! Hot working (G3.2 S7, research 1.4.4/4 S7): a porous bloom hammered
//! above its flow-stress knee consolidates blow by blow — pores close,
//! slag squeezes out, strength rises into the wrought band — while the
//! same blows cold only chip. Hand and Cam emit the same blunt contact,
//! so both take the one path. Rig (stated): box bloom 0.20 x 0.14 x 0.14 m,
//! iron/slag 0.85/0.15 by mass (S4's bloom shape), porosity 0.30 (S4 pack
//! value), 1150 C, 50 kg hammer dropping 0.5 m (245 J, the Cam rig).

use super::*;
use crate::items::ContactProfile;
use crate::items::kit::Densities;
use crate::solid::{FaceSurface, SolidBase};
use creeer_math::glam::DVec3;
use std::time::Instant;

fn base() -> &'static Densities {
    static BASE: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    BASE.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("base pack"))
}

/// Sound density of a composition: family curve, else volume-additive mix.
fn sound_of(d: &Densities, shares: &[(String, f64)]) -> f64 {
    if let Some(s) = d.alloys().sound_density(shares) {
        return s;
    }
    let total: f64 = shares.iter().map(|(_, f)| f).sum();
    let inv: f64 = shares
        .iter()
        .map(|(n, f)| f / total / d.of(n).expect("constituent density"))
        .sum();
    1.0 / inv
}

fn porosity_of(d: &Densities, solid: &SolidBody) -> f64 {
    let shares = if solid.alloy.is_empty() {
        vec![(solid.material.clone(), 1.0)]
    } else {
        solid.alloy.clone()
    };
    1.0 - solid.density / sound_of(d, &shares)
}

fn mass_of(solid: &SolidBody, name: &str) -> f64 {
    solid
        .alloy
        .iter()
        .find(|(n, _)| n == name)
        .map_or(0.0, |(_, f)| f * solid.mass())
}

fn bloom(d: &Densities, temp_k: f64) -> SolidBody {
    let shares = vec![
        ("iron_bloom".to_owned(), 0.85),
        ("slag_fayalite".to_owned(), 0.15),
    ];
    let sound = sound_of(d, &shares);
    let mut s = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.10, 0.07, 0.07),
            surface: FaceSurface::Natural,
        },
        "iron_bloom",
        0.70 * sound,
        None,
    );
    s.alloy = shares;
    s.heat = crate::heat_state::SolidHeat::uniform(temp_k);
    s
}

/// The Cam trip hammer as a contact: 50 kg steel sphere, 0.5 m drop.
fn cam_contact(d: &Densities, solid: &SolidBody) -> Contact {
    let head = d.law("steel_hardened").expect("head steel row");
    let tip_radius =
        creeer_math::det::cbrt(3.0 * 50.0 / (4.0 * std::f64::consts::PI * head.density));
    Contact {
        profile: ContactProfile::Blunt { tip_radius },
        hardness_pa: head.hardness,
        friction: d.friction_for_solid("steel_hardened", solid).unwrap_or(0.0),
        aim_dir: DVec3::NEG_Z,
        edge_dir: DVec3::X,
        energy_j: 50.0 * 9.81 * 0.5,
        impulse_n_s: 0.0,
    }
}

/// One blow at top-face offset `(x, y)`: fresh law + hot data, fresh raycast.
fn strike(d: &Densities, solid: &mut SolidBody, c: &Contact, x: f64, y: f64) -> WorkOutcome {
    let law = d.law_for_solid(solid).expect("law resolves");
    let hot = d.hot_for_solid(solid);
    let hit = solid
        .raycast(DVec3::new(x, y, 0.5), DVec3::NEG_Z, 2.0)
        .or_else(|| solid.raycast(DVec3::new(0.0, 0.0, 0.5), DVec3::NEG_Z, 2.0))
        .expect("top hit");
    apply_contact_hot(solid, &law, hot.as_ref(), hit, c).expect("the blow lands")
}

const GRID: [(f64, f64); 9] = [
    (0.0, 0.0),
    (0.045, 0.015),
    (-0.045, 0.015),
    (0.045, -0.015),
    (-0.045, -0.015),
    (0.045, 0.0),
    (-0.045, 0.0),
    (0.0, 0.015),
    (0.0, -0.015),
];

#[test]
fn hot_blows_consolidate_a_porous_bloom_and_the_slag_books_close() {
    let d = base();
    let mut solid = bloom(d, 1150.0 + 273.15);
    let m0 = solid.mass();
    let slag0 = mass_of(&solid, "slag_fayalite");
    let rho_slag = d.of("slag_fayalite").expect("slag density");
    let p0 = porosity_of(d, &solid);
    assert!((p0 - 0.30).abs() < 1e-9, "rig porosity {p0}");
    let (y0, u0) = {
        let l = d.law_for_solid(&solid).unwrap();
        (l.yield_strength / 1e6, l.ultimate / 1e6)
    };
    let c = cam_contact(d, &solid);
    let (mut dent_kg, mut shed_kg, mut dent_slag_kg, mut blows) = (0.0, 0.0, 0.0, 0usize);
    while porosity_of(d, &solid) >= 0.03 && blows < 3000 {
        let (mb, vb, db, slagb) = (
            solid.mass(),
            solid.volume(),
            solid.density,
            mass_of(&solid, "slag_fayalite"),
        );
        let sound_b = sound_of(d, &solid.alloy);
        let (x, y) = GRID[blows % GRID.len()];
        let out = strike(d, &mut solid, &c, x, y);
        blows += 1;
        let dent = out.removed_m3 * db;
        let shed: f64 = out.shed.iter().map(|(_, k)| *k).sum();
        dent_kg += dent;
        shed_kg += shed;
        // Dent chips carry their slag share out too (ledger below).
        dent_slag_kg += dent * (slagb / mb);
        // Per-blow books from the states: mass closes; shed = pore volume
        // the compaction closed (after the dent) x slag density, capped.
        assert!(
            (mb - dent - shed - solid.mass()).abs() <= 1e-9,
            "blow {blows}: mass {mb} - dent {dent} - shed {shed} != {}",
            solid.mass()
        );
        let (m1, v1) = (mb - dent, vb - out.removed_m3);
        let vp1 = v1 - m1 / sound_b;
        let vp2 = solid.volume() - solid.mass() / sound_of(d, &solid.alloy);
        let closed = (vp1 - vp2).max(0.0);
        let expect_shed = rho_slag * (slagb * (m1 / mb) / rho_slag).min(closed);
        assert!(
            (shed - expect_shed).abs() <= 1e-9,
            "blow {blows}: shed {shed} vs pore-closed slag {expect_shed}"
        );
        if blows % 25 == 0 {
            println!(
                "blow {blows}: porosity {:.4}, slag shed cum {shed_kg:.4} kg",
                porosity_of(d, &solid)
            );
        }
    }
    let p1 = porosity_of(d, &solid);
    let slag1 = mass_of(&solid, "slag_fayalite");
    let law = d.law_for_solid(&solid).expect("consolidated law resolves");
    let (y1, u1) = (law.yield_strength / 1e6, law.ultimate / 1e6);
    println!(
        "consolidation: {blows} blows, porosity {p0:.3} -> {p1:.4}, dent {dent_kg:.3} kg, \
         slag shed {shed_kg:.4} kg (slag {slag0:.4} -> {slag1:.4} kg), mass {m0:.3} -> {:.3} kg, \
         yield {y0:.0} -> {y1:.0} MPa, UTS {u0:.0} -> {u1:.0} MPa",
        solid.mass()
    );
    assert!(p1 < 0.03, "porosity {p1} after {blows} blows");
    assert!(
        (shed_kg + dent_slag_kg - (slag0 - slag1)).abs() <= 1e-9,
        "slag ledger: shed {shed_kg} + in chips {dent_slag_kg} vs lost {}",
        slag0 - slag1
    );
    assert!(
        (m0 - dent_kg - shed_kg - solid.mass()).abs() <= 1e-9,
        "total mass ledger"
    );
    // Wrought band (research 1.4.4) via the S6 law, not the row literal.
    assert!((180.0..=250.0).contains(&y1), "yield {y1} MPa");
    assert!((270.0..=350.0).contains(&u1), "UTS {u1} MPa");
    assert!(y1 > 1.5 * y0, "yield rose {y0} -> {y1}");
    let back = SolidBody::from_spec(solid.spec());
    assert_eq!(back.density, solid.density);
    assert_eq!(back.alloy, solid.alloy);
    assert_eq!(back.heat, solid.heat);
}

#[test]
fn a_cold_bloom_only_chips_under_the_same_blows() {
    let d = base();
    let mut solid = bloom(d, 200.0 + 273.15);
    let c = cam_contact(d, &solid);
    let (db, ab, pb) = (solid.density, solid.alloy.clone(), porosity_of(d, &solid));
    for k in 0..20 {
        let (x, y) = GRID[k % GRID.len()];
        let out = strike(d, &mut solid, &c, x, y);
        assert!(out.shed.is_empty(), "cold blow {k} shed slag");
        assert!(!out.reshaped, "cold blow {k} compacted");
        if k == 0 {
            assert!(
                matches!(
                    out.cut,
                    SolidCut::Plane {
                        surface: FaceSurface::Flaked,
                        ..
                    }
                ),
                "cold blow chips as today: {:?}",
                out.cut
            );
        }
    }
    assert_eq!(solid.density, db, "cold density unchanged");
    assert_eq!(solid.alloy, ab, "cold composition unchanged");
    assert!((porosity_of(d, &solid) - pb).abs() < 1e-12, "cold porosity");
}

#[test]
fn equal_blunt_contacts_ignore_the_carried_impulse() {
    // Impulse-independence pin ONLY (sizing reads energy): the actual
    // hand-entry == Cam-entry equality is proven server-side in
    // `hot_work_tests::hand_and_cam_entries_consolidate_identically_at_equal_energy`.
    let d = base();
    let run = |hand: bool| {
        let mut solid = bloom(d, 1150.0 + 273.15);
        let mut c = cam_contact(d, &solid);
        if hand {
            c.impulse_n_s = 42.0; // a swing's carried impulse; sizing reads energy
        }
        let mut shed_total = 0.0;
        for k in 0..30 {
            let (x, y) = GRID[k % GRID.len()];
            shed_total += strike(d, &mut solid, &c, x, y)
                .shed
                .iter()
                .map(|(_, k)| *k)
                .sum::<f64>();
        }
        (solid, shed_total)
    };
    let (a, shed_a) = run(false);
    let (b, shed_b) = run(true);
    assert_eq!(a.density, b.density);
    assert_eq!(a.alloy, b.alloy);
    assert_eq!(a.volume(), b.volume());
    assert_eq!(shed_a, shed_b);
    assert!(shed_a > 0.0, "both arms shed slag: {shed_a}");
}

#[test]
fn cooling_through_the_knee_flips_consolidation_to_chipping() {
    let d = base();
    let row = d.material("iron_bloom").expect("iron row").clone();
    let mut solid = bloom(d, 1150.0 + 273.15);
    let hot = d.hot_for_solid(&solid).expect("bloom hot data");
    let knee = hot.knee_k();
    println!("iron_bloom knee {knee:.1} K ({:.0} C)", knee - 273.15);
    assert!(
        (850.0..=950.0).contains(&(knee - 273.15)),
        "knee at {:.0} C, research ~900 C",
        knee - 273.15
    );
    let c = cam_contact(d, &solid);
    let consolidates = |s: &SolidBody| {
        let mut probe = s.clone();
        let db = probe.density;
        let out = strike(d, &mut probe, &c, 0.0, 0.0);
        !out.shed.is_empty() || probe.density > db
    };
    assert!(consolidates(&solid), "hot bloom consolidates");
    // Idle cooling on the S2 lump; the flip must land at the knee.
    let (mut flip_k, mut was) = (None, true);
    for _ in 0..4000 {
        let mut lump = crate::heat_state::Lump::from_solid(
            &solid,
            &row,
            293.15,
            293.15,
            101325.0,
            9.81,
            crate::heat_state::AmbientLink::StillAir,
        );
        lump.step(2.0);
        lump.sync_into(&mut solid);
        let now = consolidates(&solid);
        if was && !now {
            flip_k = Some(solid.heat.surface_k);
            break;
        }
        was = now;
        if solid.heat.surface_k < knee - 150.0 {
            break;
        }
    }
    let flip = flip_k.expect("the cooling bloom crossed the knee");
    println!(
        "flip at surface {flip:.1} K (knee {knee:.1} K)",
        flip = flip
    );
    assert!(
        (flip - knee).abs() <= 40.0,
        "flip {flip:.0} K vs knee {knee:.0} K (2 s probe steps)"
    );
}

#[test]
fn an_invented_alloy_consolidates_and_a_curveless_metal_never_does() {
    // Invented Cu-Zn with its own hot-flow entry (LAWS 2 genericity).
    let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = creeer_data::Data::open(&repo.join("data"), &[repo.join("tests/packs/alloytest")])
        .expect("invented pack loads");
    let d = Densities::from_data(&data).expect("invented densities");
    let shares = vec![
        ("copper_c11000".to_owned(), 0.7),
        ("zinc_test".to_owned(), 0.3),
    ];
    let sound = sound_of(&d, &shares);
    let mut brass = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.08, 0.05, 0.05),
            surface: FaceSurface::Natural,
        },
        "Cu-Zn-30",
        0.75 * sound,
        None,
    );
    brass.alloy = shares;
    brass.heat = crate::heat_state::SolidHeat::uniform(900.0 + 273.15);
    assert!(
        d.hot_for_solid(&brass).is_some(),
        "invented hot data resolves"
    );
    let p_before = porosity_of(&d, &brass);
    let c = cam_contact(&d, &brass);
    for _ in 0..60 {
        let out = strike(&d, &mut brass, &c, 0.0, 0.0);
        assert!(
            out.shed.is_empty(),
            "invented brass sheds nothing (shed: None)"
        );
    }
    let p_after = porosity_of(&d, &brass);
    println!("invented Cu-Zn: porosity {p_before:.3} -> {p_after:.3}");
    assert!(p_after < 0.7 * p_before, "invented alloy consolidated");
    // No entry: steel never consolidates (no silent default knee).
    let d0 = base();
    let mut steel = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.08, 0.05, 0.05),
            surface: FaceSurface::Natural,
        },
        "steel_s235",
        0.8 * 7850.0,
        None,
    );
    steel.heat = crate::heat_state::SolidHeat::uniform(1150.0 + 273.15);
    assert!(d0.hot_for_solid(&steel).is_none(), "no entry, no hot work");
    let c = cam_contact(d0, &steel);
    let db = steel.density;
    let out = strike(d0, &mut steel, &c, 0.0, 0.0);
    assert!(out.shed.is_empty() && !out.reshaped);
    assert_eq!(steel.density, db);
}

#[test]
fn the_hot_blow_stays_inside_the_tick_budget() {
    // Clean-window estimator (casting precedent): min batch-worst.
    let d = base();
    let c = cam_contact(d, &bloom(d, 1423.15));
    let mut best = f64::INFINITY;
    for _ in 0..24 {
        let mut solid = bloom(d, 1423.15);
        let mut worst = 0.0f64;
        for _blow in 0..40 {
            let law = d.law_for_solid(&solid).unwrap();
            let hot = d.hot_for_solid(&solid);
            let hit = solid
                .raycast(DVec3::new(0.0, 0.0, 0.5), DVec3::NEG_Z, 2.0)
                .expect("hit");
            let t = Instant::now();
            let _ = apply_contact_hot(&mut solid, &law, hot.as_ref(), hit, &c).expect("blow");
            worst = worst.max(t.elapsed().as_secs_f64());
        }
        best = best.min(worst);
    }
    println!("hot blow clean-window worst: {:.4} ms", best * 1e3);
    assert!(best < 5e-3, "worst hot blow {best:.5} s vs 5 ms budget");
}
