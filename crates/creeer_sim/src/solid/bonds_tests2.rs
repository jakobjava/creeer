//! Bond derivation cost at the 48-cell cap (ADR-00XX, plan §6), split from
//! `bonds_tests.rs` for the 400-line limit.

use super::*;
use crate::items::kit::Densities;
use creeer_materials::MatterLaw;
use creeer_math::glam::DVec3;

/// Spruce's shipped law from pack data alone.
fn spruce_law() -> MatterLaw {
    Densities::from_data(&creeer_data::Data::base())
        .expect("base pack")
        .law("spruce_green")
        .expect("spruce law")
}

#[test]
fn made_up_material_doubles_bond_strength() {
    // LAWS 2 (plan §5): an invented test-local law with spruce's tensile
    // strengths doubled must double the derived bond's peak traction
    // exactly — scatter is seeded by bond id, so the factor cancels.
    let law = spruce_law();
    let mut doubled = law;
    doubled.f_t_par *= 2.0;
    doubled.f_t_perp *= 2.0;
    let lo = shapes::cell_box(
        DVec3::new(0.0, 0.0, -0.1),
        DVec3::splat(0.1),
        FaceSurface::CutWood,
    )
    .expect("lo cell");
    let hi = shapes::cell_box(
        DVec3::new(0.0, 0.0, 0.1),
        DVec3::splat(0.1),
        FaceSurface::CutWood,
    )
    .expect("hi cell");
    let body = SolidBody::from_cells(vec![lo, hi], "spruce_green", 800.0, Some(DVec3::Z));
    let base = body.bonds(&law);
    let strong = body.bonds(&doubled);
    assert_eq!(base.len(), 1, "{base:?}");
    assert_eq!(strong.len(), 1, "{strong:?}");
    let ratio = strong[0].t_peak / base[0].t_peak;
    assert!((ratio - 2.0).abs() < 1e-12, "t_peak ratio {ratio} want 2");
    assert_eq!(strong[0].g_c, base[0].g_c, "strengths do not move g_c");
}

#[test]
fn bond_derivation_scales_over_a_48_cell_stem() {
    // Budget evidence: a 49-ring stem is 48 frustum cells in a chain — 47
    // interface bonds. Derivation + components + a full tick sweep are
    // timed over 200 repetitions; the printed per-call cost is the measure
    // (asserts stay on correctness, never wall-clock).
    let law: MatterLaw = Densities::from_data(&creeer_data::Data::base())
        .expect("base pack")
        .law("spruce_green")
        .expect("spruce law");
    let rings: Vec<StemRing> = (0..49)
        .map(|k| StemRing {
            center: DVec3::new(0.0, 0.0, -1.2 + 0.05 * f64::from(k)),
            radius: 0.15,
        })
        .collect();
    let stem = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings,
            sides: 12,
            bark: true,
            r#gen: STEM_GEN,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    assert_eq!(stem.cells().len(), 48);
    let bonds = stem.bonds(&law);
    assert_eq!(bonds.len(), 47, "chain of 48 cells: {bonds:?}");
    assert!(
        bonds
            .windows(2)
            .all(|w| (w[0].a, w[0].b) < (w[1].a, w[1].b))
    );
    assert_eq!(stem.components(&law).len(), 1);
    let start = std::time::Instant::now();
    for _ in 0..200 {
        let derived = stem.bonds(&law);
        assert_eq!(derived.len(), 47);
        assert_eq!(stem.components(&law).len(), 1);
        // A centred 1 kN load fails no station: the tick sweeps all rows.
        assert!(
            stem.structural_severances(&law, 1_000.0, DVec3::ZERO, DVec3::Z)
                .is_empty()
        );
    }
    let per_call = start.elapsed() / 200;
    println!("48-cell bonds+components+tick sweep: {per_call:?} per call");
}
