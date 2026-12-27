//! Regression tests for the solid-engine audit findings C2, C3, C4, H8, M1, M3, M8
//! (`docs/audits/review-7571bdc-a5c339e.md` on `agent/gemini-review`, ADR-0052).
//! Each test states the physical expectation from first principles and failed on
//! the pre-fix code for the reason its comment names.

use super::*;
use crate::items::{ContactProfile, Edge};
use creeer_materials::MatterLaw;
use creeer_math::glam::DVec3;

fn stem(radius: f64, half_len: f64, sides: u8) -> SolidBody {
    SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -half_len),
                    radius,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, half_len),
                    radius,
                },
            ],
            sides,
            bark: true,
            r#gen: STEM_GEN,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    )
}

fn hit_at(point: DVec3, normal: DVec3) -> SolidHit {
    SolidHit {
        distance: 0.0,
        point,
        normal,
        surface: FaceSurface::Bark,
        cell: 0,
    }
}

/// C2: `f64::clamp(min, max)` panics when the physical cap drops below the
/// invented minimum. An 8 mm kindling offcut cleaved along the grain
/// (diagonal ~82 mm < 100 mm) and a ~9 mm splinter sawn (diagonal < 10 mm)
/// both panicked in the server strike path.
/// One contact through the shared entry point, on a clone (plans never mutate
/// the caller's solid in these tests; the outcome carries the cut).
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

#[test]
fn c2_small_solids_do_not_panic_the_saw_or_cleave_reach_clamps() {
    let densities =
        crate::items::kit::Densities::from_data(&creeer_data::Data::base()).expect("base pack");
    let wood = densities.law("spruce_green").expect("spruce law");
    let axe = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1e-5,
        }),
        hardness_pa: 6.0e9,
        energy_j: 95.0,
        friction: densities
            .friction("steel_s235", "spruce_green")
            .expect("steel pair"),
    };
    let kindling = stem(0.01, 0.04, 10);
    let plan = contact_cut(
        &kindling,
        &wood,
        hit_at(DVec3::new(0.01, 0.0, 0.0), DVec3::X),
        DVec3::NEG_X,
        DVec3::Z,
        axe,
    )
    .expect("cleave plan on an 80 mm offcut");
    assert!(matches!(
        plan.cut,
        SolidCut::Plane {
            surface: FaceSurface::Split,
            ..
        }
    ));

    let splinter = stem(0.002, 0.004, 10);
    let saw = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Toothed {
            kerf: 0.0022,
            pitch: 0.008,
            length: 0.607,
            tip_radius: 0.008,
        },
        hardness_pa: 6.0e9,
        energy_j: 60.0,
        friction: densities
            .friction("steel_s235", "spruce_green")
            .expect("steel pair"),
    };
    let plan = contact_cut(
        &splinter,
        &wood,
        hit_at(DVec3::new(0.002, 0.0, 0.0), DVec3::X),
        DVec3::NEG_X,
        DVec3::Y,
        saw,
    )
    .expect("saw plan on a splinter");
    assert!(matches!(
        plan.cut,
        SolidCut::Plane {
            surface: FaceSurface::CutWood,
            ..
        }
    ));
}

/// C3: a bore whose plug is below `MIN_CELL_VOL` (0.5 cm3 of dust) was
/// discarded together with its complement pieces, resurrecting the whole
/// cell: a 6 mm auger blinked at the surface forever. The plug here is
/// pi * (3 mm)^2 * 15 mm = 4.2e-7 m3 < 5e-7, so the bore must still cut
/// (as chips of exactly the removed mass).
#[test]
fn c3_bore_smaller_than_the_dust_volume_still_bores() {
    let mut block = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::splat(0.10),
            surface: FaceSurface::CutWood,
        },
        "oak",
        700.0,
        Some(DVec3::Z),
    );
    let res = block.apply(SolidCut::Bore {
        point: DVec3::new(0.0, 0.0, -0.10),
        axis: DVec3::Z,
        radius: 0.003,
        depth: 0.015,
        sides: 8,
        surface: FaceSurface::CutWood,
    });
    assert!(res.changed, "small bore must register");
    // The plug is pi r^2 L = 4.2e-7 m3 (inscribed octagon: 3.8e-7).
    // Dust culling may also drop the one corner-wedge sliver below
    // MIN_CELL_VOL where the last side plane closes the prism, and the
    // sliver rule (g, ADR-0057) dusts any remaining
    // sub-`SLIVER_VOL` shard the bore leaves behind. Both leave as chips
    // inside `removed_volume`, so world mass stays exact and the removal
    // exceeds the plug by at most the dust/sliver resolution bounds.
    let expected = std::f64::consts::PI * 0.003 * 0.003 * 0.015;
    let bound = expected + 2.0 * MIN_CELL_VOL + super::ops::SLIVER_VOL;
    assert!(
        res.removed_volume > 0.5 * expected && res.removed_volume < bound,
        "removed {} m3, bore plug {expected} m3, bound {bound} m3",
        res.removed_volume
    );
}

/// C4 (overreach): one 1 m frustum cell peeled at mid-log must shave a
/// local patch, not the whole metre of bark face. A slice 0.45 m away
/// from the peel point keeps its full cross-section.
#[test]
fn c4_peel_is_a_local_patch_not_the_whole_face() {
    let mut log = stem(0.12, 0.5, 10);
    let before = log
        .slice_section(DVec3::new(0.0, 0.0, 0.45), DVec3::Z)
        .expect("far section");
    assert!(log.volume() > 0.0);
    let res = log.apply(SolidCut::Peel {
        point: DVec3::new(0.12, 0.0, 0.0),
        radius: 0.16,
        depth: 0.004,
    });
    assert!(res.changed && res.removed_volume > 0.0);
    // The patch reaches at most radius along the stem: z = 0.45 is untouched.
    let far = log
        .slice_section(DVec3::new(0.0, 0.0, 0.45), DVec3::Z)
        .expect("far section after peel");
    assert!(
        (far.area - before.area).abs() < 1e-9,
        "peel changed a section {} m away: {} -> {} m2",
        0.45,
        before.area,
        far.area
    );
    // Depth 4 mm over at most the bark inside the 0.32 m box: a generous
    // bound the whole-face shave (3 faces x 1 m x 4 mm) violates.
    assert!(
        res.removed_volume < 4.0e-4,
        "peel removed {} m3, more than a local patch can",
        res.removed_volume
    );
}

/// C4 (deletion): peeling a 4 mm bark plate or a 6 mm twig must leave the
/// remaining core. The old code dropped the whole cell whenever a split
/// was not exactly `(Some, Some)`.
#[test]
fn c4_peel_never_drops_the_remaining_core() {
    let mut plate = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.002, 0.10, 0.10),
            surface: FaceSurface::Bark,
        },
        "spruce_bast",
        450.0,
        None,
    );
    let v0 = plate.volume();
    let res = plate.apply(SolidCut::Peel {
        point: DVec3::new(0.002, 0.0, 0.0),
        radius: 0.03,
        depth: 0.004,
    });
    assert!(res.changed);
    assert!(
        plate.volume() > 0.8 * v0,
        "plate peel removed {} of {} m3 (whole plate dropped?)",
        v0 - plate.volume(),
        v0
    );

    let mut twig = stem(0.006, 0.10, 6);
    let v0 = twig.volume();
    let res = twig.apply(SolidCut::Peel {
        point: DVec3::new(0.006, 0.0, 0.0),
        radius: 0.05,
        depth: 0.002,
    });
    assert!(res.changed);
    assert!(
        twig.volume() > 0.3 * v0 && twig.volume() < v0,
        "twig core {} of {} m3 after peel (core dropped or nothing cut)",
        twig.volume(),
        v0
    );
}

/// H8: a stem whose ring radius is `r` is a round log of section pi r^2.
/// Inscribed 10-gon (log) and 8-gon (rod) vertices on the circle lose
/// 6.5% and 10% of that mass at promotion. The frustum volume must equal
/// the analytic pi r^2 L at any side count.
#[test]
fn h8_stem_volume_matches_the_round_log_it_replaces() {
    for sides in [8u8, 10, 12, 20] {
        let log = stem(0.12, 0.5, sides);
        let analytic = std::f64::consts::PI * 0.12 * 0.12 * 1.0;
        let rel = (log.volume() - analytic).abs() / analytic;
        assert!(
            rel < 1e-9,
            "sides {sides}: volume {} vs analytic {analytic} (rel {rel})",
            log.volume()
        );
    }
}

#[test]
fn a_poles_bark_is_peeled_anywhere_along_it() {
    // Between the middle and the end of a pole's 1.6 m faces: 40 cm from their middles and from
    // their corners alike, it peeled nothing (ADR-0152).
    for along in [0.0, 0.4, 0.75] {
        let mut pole = stem(0.025, 1.6, 8);
        let (lo, hi) = pole.bounds().expect("a pole");
        let v0 = pole.volume();
        let res = pole.apply(SolidCut::Peel {
            point: DVec3::new(0.025, 0.0, 0.5 * (lo.z + hi.z) + along),
            radius: 0.1,
            depth: 0.002,
        });
        assert!(res.changed && res.bark_removed > 0.0, "nothing at {along}");
        assert!(pole.volume() < v0 && pole.volume() > 0.9 * v0);
    }
}
