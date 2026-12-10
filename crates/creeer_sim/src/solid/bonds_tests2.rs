//! Bond derivation cost at the 48-cell cap (ADR-00XX, plan §6), split from
//! `bonds_tests.rs` for the 400-line limit.

use super::*;
use crate::items::kit::Densities;
use creeer_materials::MatterLaw;
use creeer_math::glam::DVec3;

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
