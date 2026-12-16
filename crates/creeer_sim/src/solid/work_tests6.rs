//! Round-1 peel sizing (g3-peel-species fix round 1, ADR-0046 addendum):
//! energy-metered peel depth against the law's `bark_separation`, the
//! directionless-contact guard, and the fixed-patch control proving
//! inset follows `bark_thickness`. Split from `work_tests5` (400-line
//! limit); helpers duplicated as in the sibling suites.

use super::*;
use crate::items::{ContactProfile, Edge};
use crate::solid::{SolidBase, SolidHit, StemRing};
use creeer_math::glam::DVec3;

use crate::items::kit::Densities;
use creeer_materials::MatterLaw;

/// The shipped densities, once (laws and pairs come from pack data).
fn base() -> &'static Densities {
    static BASE: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    BASE.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("base pack"))
}

fn wood_law(id: &str) -> MatterLaw {
    base().law(id).expect("shipped wood law")
}

/// A Ø300 mm bark-on stem of `material`, grain along +Z (as `work_tests2`).
fn stem(material: &str, density: f64) -> SolidBody {
    SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -0.6),
                    radius: 0.15,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.6),
                    radius: 0.15,
                },
            ],
            sides: 12,
            bark: true,
            r#gen: crate::solid::STEM_GEN,
        },
        material,
        density,
        Some(DVec3::Z),
    )
}

fn side_hit(log: &SolidBody) -> SolidHit {
    log.raycast(DVec3::new(0.6, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit")
}

/// One contact through the shared entry point, on a clone.
fn contact_cut(
    solid: &SolidBody,
    law: &MatterLaw,
    hit: SolidHit,
    aim: DVec3,
    edge: DVec3,
    tool: Contact,
) -> Result<WorkOutcome, &'static str> {
    apply_contact(
        &mut solid.clone(),
        law,
        hit,
        &Contact {
            aim_dir: aim,
            edge_dir: edge,
            ..tool
        },
    )
}

/// A bark spud's working face from the packs (`bark_spud`: blunt face, tip
/// radius 20 mm) on `wood`, at `energy` J.
fn spud(wood: &str, energy: f64) -> Contact {
    Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Blunt { tip_radius: 0.02 },
        hardness_pa: 6.0e9,
        energy_j: energy,
        friction: base().friction("steel_s235", wood).expect("steel pair"),
    }
}

/// Catalogue steel axe contact on `wood` (as `work_tests`'s `steel`).
fn steel(wood: &str, energy: f64) -> Contact {
    Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1.0e-5,
        }),
        hardness_pa: 6.0e9,
        energy_j: energy,
        friction: base().friction("steel_s235", wood).expect("steel pair"),
    }
}

/// Tangential travel on the side hit: mostly along the grain (+Z), banking
/// 0.2 into the surface, so `|aim · normal| ≈ 0.2 < 0.42` (the grazing seam).
fn tangential() -> DVec3 {
    DVec3::new(-0.2, 0.0, 0.98).normalize()
}

fn peel_depth(plan: &WorkOutcome) -> f64 {
    match plan.cut {
        SolidCut::Peel { depth, .. } => depth,
        _ => panic!("expected a peel cut, got {:?}", plan.cut),
    }
}

/// Wide-edge wedge at `energy` (0.20 m edge ⇒ patch radius clamped 0.28 m).
fn wide_wedge(wood: &str, energy: f64) -> Contact {
    Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.20,
            radius: 1.0e-5,
        }),
        hardness_pa: 6.0e9,
        energy_j: energy,
        friction: base().friction("steel_s235", wood).expect("steel pair"),
    }
}

#[test]
fn a_tangential_pat_pays_only_the_separation_it_can_afford() {
    // Round 1: depth = thickness x clamp(W_tang / (G_bark x area), 0, 1),
    // area = pi r^2 at the branch radius, W_tang = E x (1-(aim.n)^2) —
    // the tangential share, complement of the wedge branch's E cos^2.
    // At r = 0.28 m on oak the full layer costs 12 x pi x 0.28^2 = 2.956 J;
    // a 0.01 J pat buys ~0.3% of it, not the whole 20 mm.
    let log = stem("oak_green", 1000.0);
    let hit = side_hit(&log);
    let law = wood_law("oak_green");
    let pat = contact_cut(
        &log,
        &law,
        hit,
        tangential(),
        DVec3::Y,
        wide_wedge("oak_green", 0.01),
    )
    .expect("a pat peels a little");
    assert!(matches!(pat.cut, SolidCut::Peel { .. }));
    let cos = tangential().dot(hit.normal);
    let expect = 0.020
        * (0.01 * (1.0 - cos * cos) / (12.0 * std::f64::consts::PI * 0.28 * 0.28)).clamp(0.0, 1.0);
    let depth = peel_depth(&pat);
    println!("0.01 J pat at r=0.28: depth {depth:.6} m (expect {expect:.6})");
    assert!((depth - expect).abs() <= 1e-12, "{depth} vs {expect}");
    assert!(depth < 0.001, "a pat is no spud pass: {depth} m");
    // A strong pass still pays the full layer, exactly.
    let strong = contact_cut(
        &log,
        &law,
        hit,
        tangential(),
        DVec3::Y,
        wide_wedge("oak_green", 50.0),
    )
    .expect("strong pass peels");
    assert!((peel_depth(&strong) - 0.020).abs() <= 1e-12);
    // Small pats walking along the stem strip a band progressively;
    // no station ever exceeds the law thickness (+ facet tolerance).
    let mut grown = log.clone();
    for z in [-0.14, -0.10, -0.06, -0.02, 0.02, 0.06, 0.10, 0.14] {
        let h = grown
            .raycast(DVec3::new(0.6, 0.0, z), DVec3::NEG_X, 2.0)
            .expect("walk hit");
        if let Ok(p) = contact_cut(
            &grown,
            &law,
            h,
            tangential(),
            DVec3::Y,
            spud("oak_green", 0.05),
        ) {
            grown.apply(p.cut);
        }
    }
    let mut max_inset = 0.0_f64;
    for z in [-0.14, -0.07, 0.0, 0.07, 0.14] {
        let now = grown
            .raycast(DVec3::new(0.6, 0.0, z), DVec3::NEG_X, 2.0)
            .expect("peeled face");
        let refer = log
            .raycast(DVec3::new(0.6, 0.0, z), DVec3::NEG_X, 2.0)
            .expect("uncut face");
        max_inset = max_inset.max(refer.point.x - now.point.x);
    }
    println!("walked pats: max inset {max_inset:.4} m");
    assert!(max_inset > 0.001, "the walk strips bark: {max_inset}");
    assert!(max_inset <= 0.022, "never past the law layer: {max_inset}");
}

#[test]
fn a_directionless_blunt_contact_on_bark_removes_nothing() {
    // Round 1: with no travel direction the grazing test passes trivially
    // (dot = 0) while `into` falls back square — a directionless blunt
    // contact must bruise, not peel. A wedge with no aim falls through
    // to the ordinary rules likewise (never a peel).
    let log = stem("oak_green", 1000.0);
    let hit = side_hit(&log);
    let law = wood_law("oak_green");
    let still = Contact {
        aim_dir: DVec3::ZERO,
        ..spud("oak_green", 50.0)
    };
    let mut struck = log.clone();
    assert!(
        apply_contact(&mut struck, &law, hit, &still).is_err(),
        "zero-aim blunt must not peel"
    );
    assert_eq!(struck.volume(), log.volume(), "nothing removed");
    if let Ok(out) = contact_cut(
        &log,
        &law,
        hit,
        DVec3::ZERO,
        DVec3::Y,
        steel("oak_green", 50.0),
    ) {
        assert!(
            !matches!(out.cut, SolidCut::Peel { .. }),
            "zero-aim wedge must not peel"
        );
    }
}

#[test]
fn peel_inset_tracks_law_thickness_at_fixed_patch() {
    // Round-1 control (item 4): fixed stem, tool, stance and energy
    // (50 J pays the full layer at either thickness); only the law's
    // bark_thickness varies — invented values no shipped species states
    // (5 mm and 12.5 mm). Inset along the side normal against the uncut
    // reference must track the law, ratio ≈ thickness ratio 2.5.
    let inset = |thickness: f64| {
        let mut law = wood_law("spruce_green");
        law.bark_thickness = Some(thickness);
        let log = stem("spruce_green", 800.0);
        let hit = side_hit(&log);
        let plan = contact_cut(
            &log,
            &law,
            hit,
            tangential(),
            DVec3::Y,
            spud("spruce_green", 50.0),
        )
        .expect("peel");
        assert!(matches!(plan.cut, SolidCut::Peel { .. }));
        let mut grown = log.clone();
        grown.apply(plan.cut);
        let now = grown
            .raycast(DVec3::new(0.6, 0.0, 0.0), DVec3::NEG_X, 2.0)
            .expect("peeled");
        (hit.point.x - now.point.x).abs()
    };
    let thin = inset(0.005);
    let thick = inset(0.0125);
    println!("control insets: 5 mm law -> {thin:.4} m, 12.5 mm law -> {thick:.4} m");
    assert!((thin - 0.005).abs() <= 0.002, "thin inset {thin}");
    assert!((thick - 0.0125).abs() <= 0.004, "thick inset {thick}");
    let ratio = thick / thin;
    assert!(
        (2.0..=3.0).contains(&ratio),
        "inset ratio {ratio} vs thickness ratio 2.5"
    );
}

/// T02 remainder 1: no 0.42 angle cliff. A graze steeper than the old seam
/// (`|aim . normal| > 0.42`, shear-dominated so the tangential share beats
/// the normal one) still peels when its tangential work pays part of the
/// separation cost over the patch — partially (fraction < 1 at this
/// energy), by exactly the work formula, and the depth shrinks
/// continuously with the tangential share toward square-on (share 0
/// there: the square blunt bruise above). Same 1 J, wide patch
/// (r = 0.28 m): cost 12 x pi x 0.28^2 = 2.956 J on oak.
#[test]
fn a_work_paying_graze_beyond_the_old_seam_peels_partially_by_its_work() {
    let log = stem("oak_green", 1000.0);
    let hit = side_hit(&log);
    let law = wood_law("oak_green");
    let steep = DVec3::new(-0.6, 0.0, 0.8);
    assert!(
        steep.dot(hit.normal).abs() > 0.42,
        "precondition: beyond the old seam, got {}",
        steep.dot(hit.normal)
    );
    let depth_at = |aim: DVec3| {
        let plan = contact_cut(&log, &law, hit, aim, DVec3::Y, wide_wedge("oak_green", 1.0))
            .expect("a work-paying graze peels at any angle");
        assert!(matches!(plan.cut, SolidCut::Peel { .. }), "{aim:?}");
        peel_depth(&plan)
    };
    let share = |aim: DVec3| {
        let cos = aim.dot(hit.normal);
        (1.0 - cos * cos).clamp(0.0, 1.0)
    };
    assert!(
        share(steep) > 0.5,
        "precondition: shear-dominated, share {}",
        share(steep)
    );
    let cost = 12.0 * std::f64::consts::PI * 0.28 * 0.28;
    let steep_depth = depth_at(steep);
    let expect = 0.020 * (1.0 * share(steep) / cost).clamp(0.0, 1.0);
    println!("steep graze depth {steep_depth:.6} m (expect {expect:.6})");
    assert!(
        (steep_depth - expect).abs() <= 1e-12,
        "{steep_depth} vs {expect}"
    );
    assert!(
        steep_depth > 0.0 && steep_depth < 0.020,
        "partial (fraction < 1), no cliff: {steep_depth} m"
    );
    // Continuity across the old seam: the tangential graze at the same
    // energy peels deeper in exact proportion to its tangential share,
    // with no jump at |aim . normal| = 0.42.
    let tang_depth = depth_at(tangential());
    let ratio = tang_depth / steep_depth;
    let expect_ratio = share(tangential()) / share(steep);
    assert!(
        (ratio - expect_ratio).abs() <= 1e-9 * expect_ratio,
        "depth ratio {ratio} vs share ratio {expect_ratio} (no cliff)"
    );
}
