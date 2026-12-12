//! Bond derivation cost at the 48-cell cap (ADR-0059, plan §6), split from
//! `bonds_tests.rs` for the 400-line limit.

use super::*;
use crate::items::kit::Densities;
use creeer_materials::MatterLaw;
use creeer_math::codec::{Reader, Writer};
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

#[test]
fn legacy_spec_bytes_decode_without_external_bonds() {
    // Real pre-v20 SOLI spec bytes (review minor 4): the encoder's fields
    // in order, no trailing external bonds. Read at v18/v19 they decode
    // with `external` empty; read at v20 they are truncated and must
    // error — proving the version gate is what distinguishes them.
    let body = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.1, 0.2, 0.3),
            surface: FaceSurface::CutWood,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    let spec = body.spec();
    let mut w = Writer::new();
    w.put(&spec.shape);
    w.bytes_with_length(spec.material.as_bytes());
    w.f64(spec.density);
    match spec.grain {
        Some(g) => {
            w.u8(1);
            w.put(&g);
        }
        None => w.u8(0),
    }
    w.u32(spec.revision);
    let bytes = w.finish();
    for version in [18, 19] {
        let mut r = Reader::versioned(&bytes, version);
        let decoded: codec::SolidSpec = r.get().expect("legacy spec decodes");
        assert!(
            decoded.external.is_empty(),
            "v{version} has no external bonds"
        );
        assert_eq!(decoded.shape, spec.shape);
        assert_eq!(decoded.material, spec.material);
        assert_eq!(decoded.density, spec.density);
        assert_eq!(decoded.grain, spec.grain);
        assert_eq!(decoded.revision, spec.revision);
    }
    let mut r = Reader::versioned(&bytes, 20);
    assert!(
        r.get::<codec::SolidSpec>().is_err(),
        "v20 must refuse pre-v20 bytes (missing external count)"
    );
}

/// A box cell by centre/half-extents for the tick geometry tests.
fn bx(center: DVec3, half: DVec3) -> ConvexCell {
    shapes::cell_box(center, half, FaceSurface::CutWood).expect("box cell")
}

#[test]
fn tick_severs_bonds_bridging_through_a_centred_cell() {
    // Blocker 3 (crosses): two thin webs (cells centred exactly on the
    // z=-0.5 station plane, their side bond's plane) carry full-width
    // cells above. The webs' section is weak, the full section above is
    // not. Crossing must count bonds from below/above into the centred
    // webs (endpoint on the plane), or the failing station severs nothing.
    let law = spruce_law();
    let e = bx(DVec3::new(0.0, 0.0, -0.5), DVec3::new(0.01, 0.15, 0.5));
    let g = bx(DVec3::new(0.02, 0.0, -0.5), DVec3::new(0.01, 0.15, 0.5));
    let c = bx(DVec3::new(-0.15, 0.0, 0.5), DVec3::new(0.15, 0.15, 0.5));
    let d = bx(DVec3::new(0.15, 0.0, 0.5), DVec3::new(0.15, 0.15, 0.5));
    let mut body = SolidBody::from_cells(vec![e, g, c, d], "spruce_green", 800.0, Some(DVec3::Z));
    // Mechanism pin: the webs' section (z=-0.5) fails under this load while
    // the full section above (z=0) carries it — measured utils 5.7 and 0.02.
    let weak = body
        .slice_section(DVec3::new(0.0, 0.0, -0.5), DVec3::Z)
        .expect("webs section");
    assert!(
        weak.utilisation(
            60_000.0,
            creeer_math::glam::DVec2::new(0.25, 0.0),
            law.f_m_par,
            law.f_c_par
        ) >= 1.0,
        "webs section must fail"
    );
    let strong = body
        .slice_section(DVec3::ZERO, DVec3::Z)
        .expect("full section");
    assert!(
        strong.utilisation(
            60_000.0,
            creeer_math::glam::DVec2::new(0.25, 0.0),
            law.f_m_par,
            law.f_c_par
        ) < 1.0,
        "full section must carry"
    );
    let sevs = body.structural_severances(&law, 60_000.0, DVec3::new(0.25, 0.0, 0.0), DVec3::Z);
    assert!(!sevs.is_empty(), "centred webs must sever at their station");
    for sev in &sevs {
        assert!(
            body.apply(SolidCut::Sever {
                a: sev.bond.0,
                b: sev.bond.1
            })
            .changed
        );
    }
    assert_eq!(
        body.components(&law).len(),
        2,
        "webs severed from the full cells"
    );
}

#[test]
fn tick_returns_only_severances_that_split() {
    // Blocker 3 (final check): a weak interface (z=-0.5, thin middle webs)
    // severs its direct bonds, but a bypass chain on the right (cells
    // centred on that station plane) still bridges bottom to top.
    // The tick must not return severances that leave the graph in one
    // piece — applied severance marks would then diverge client/server
    // (spec() drops them). Post-fix every returned set splits.
    let law = spruce_law();
    let a = bx(DVec3::new(-0.15, 0.0, -0.75), DVec3::new(0.15, 0.15, 0.25));
    let b = bx(DVec3::new(0.175, 0.0, -0.75), DVec3::new(0.175, 0.15, 0.25));
    let h1 = bx(DVec3::new(0.4, 0.0, -0.5), DVec3::new(0.05, 0.15, 0.5));
    let e = bx(DVec3::new(0.0, 0.0, -0.25), DVec3::new(0.05, 0.15, 0.25));
    let u = bx(DVec3::new(0.0, 0.0, 0.25), DVec3::new(0.35, 0.15, 0.25));
    let h2 = bx(DVec3::new(0.4, 0.0, 0.5), DVec3::new(0.05, 0.15, 0.5));
    let c = bx(DVec3::new(-0.15, 0.0, 0.75), DVec3::new(0.15, 0.15, 0.25));
    let d = bx(DVec3::new(0.175, 0.0, 0.75), DVec3::new(0.175, 0.15, 0.25));
    let mut body = SolidBody::from_cells(
        vec![a, b, h1, e, u, h2, c, d],
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    // Mechanism pin: only the z=-0.5 interface section fails (measured
    // utilisation 1.42 there, 0.52 at z=0, 0.55 at z=-0.75/+0.5).
    let weak = body
        .slice_section(DVec3::new(0.0, 0.0, -0.5), DVec3::Z)
        .expect("weak interface section");
    assert!(
        weak.utilisation(
            1_600_000.0,
            creeer_math::glam::DVec2::new(0.35, 0.0),
            law.f_m_par,
            law.f_c_par,
        ) >= 1.0,
        "weak interface must fail"
    );
    let strong = body
        .slice_section(DVec3::ZERO, DVec3::Z)
        .expect("full section above");
    assert!(
        strong.utilisation(
            1_600_000.0,
            creeer_math::glam::DVec2::new(0.35, 0.0),
            law.f_m_par,
            law.f_c_par,
        ) < 1.0,
        "section above must carry"
    );
    let sevs = body.structural_severances(&law, 1_600_000.0, DVec3::new(0.35, 0.0, 0.0), DVec3::Z);
    assert!(!sevs.is_empty(), "the weak interface must sever something");
    for sev in &sevs {
        assert!(
            body.apply(SolidCut::Sever {
                a: sev.bond.0,
                b: sev.bond.1
            })
            .changed
        );
    }
    assert!(
        body.components(&law).len() >= 2,
        "returned severances must actually split the graph"
    );
}

#[test]
fn forest_tick_sweep_over_200_stems() {
    // Minor 5 (forest budget at scale): 200 promoted-stem solids (13 rings
    // = 12 cells each, the `ensure_solid` segment scale), each derived,
    // component-checked and tick-swept under a centred load that fails no
    // section. The printed per-stem cost is the measure for W3-9's gating
    // decision; asserts stay on correctness, never wall-clock.
    let law = spruce_law();
    let mut forest: Vec<SolidBody> = Vec::with_capacity(200);
    for i in 0..200u32 {
        let radius = 0.10 + 0.01 * f64::from(i % 11);
        let rings: Vec<StemRing> = (0..13)
            .map(|k| StemRing {
                center: DVec3::new(0.0, 0.0, -3.0 + 0.5 * f64::from(k)),
                radius,
            })
            .collect();
        forest.push(SolidBody::from_base(
            SolidBase::CurvedStem {
                rings,
                sides: 12,
                bark: true,
                r#gen: STEM_GEN,
            },
            "spruce_green",
            800.0,
            Some(DVec3::Z),
        ));
    }
    let start = std::time::Instant::now();
    for stem in &forest {
        assert_eq!(
            stem.bonds(&law).len(),
            11,
            "12-cell chain, 11 interface bonds"
        );
        assert_eq!(stem.components(&law).len(), 1);
        assert!(
            stem.structural_severances(&law, 1_000.0, DVec3::ZERO, DVec3::Z)
                .is_empty(),
            "centred 1 kN fails no stem section"
        );
    }
    let per_stem = start.elapsed() / 200;
    println!("forest tick sweep: {per_stem:?} per stem (200 stems, 12 cells each)");
}

/// The per-face statement the mesher culls by: two stacked boxes share exactly
/// one face pair at the interface area; a half-offset neighbour shares the
/// overlap area only. Bonds aggregate the same pairs (area sums must agree).
#[test]
fn shared_face_pairs_name_each_shared_face_and_its_area() {
    let lo = bx(DVec3::new(0.0, 0.0, -0.1), DVec3::new(0.15, 0.15, 0.1));
    let hi = bx(DVec3::new(0.0, 0.0, 0.1), DVec3::new(0.15, 0.15, 0.1));
    let body = SolidBody::from_cells(vec![lo, hi], "spruce_green", 800.0, Some(DVec3::Z));
    let pairs = body.shared_face_pairs();
    assert_eq!(pairs.len(), 1, "one shared face pair: {pairs:?}");
    let p = pairs[0];
    assert_eq!((p.cell_a, p.cell_b), (0, 1));
    assert!(
        (p.area - 0.09).abs() < 1e-12,
        "interface 0.3x0.3 m: {}",
        p.area
    );
    let total: f64 = pairs.iter().map(|p| p.area).sum();
    let bond_area: f64 = body.bonds_with_law(None).iter().map(|b| b.area).sum();
    assert!(
        (total - bond_area).abs() < 1e-12,
        "pairs sum to the bond area: {total} vs {bond_area}"
    );

    // Half-offset: overlap is a quarter of each 0.3x0.3 face.
    let lo = bx(DVec3::new(0.0, 0.0, -0.1), DVec3::new(0.15, 0.15, 0.1));
    let hi = bx(DVec3::new(0.15, 0.15, 0.1), DVec3::new(0.15, 0.15, 0.1));
    let body = SolidBody::from_cells(vec![lo, hi], "spruce_green", 800.0, Some(DVec3::Z));
    let pairs = body.shared_face_pairs();
    assert_eq!(pairs.len(), 1, "one partial pair: {pairs:?}");
    assert!(
        (pairs[0].area - 0.0225).abs() < 1e-12,
        "overlap 0.15x0.15 m: {}",
        pairs[0].area
    );
}
