//! Bond graph tests (ADR-0059): shared-face derivation against analytics,
//! Hankinson strength at a grain angle, sever-by-load with no blow, and
//! bit-identical client/server replay of the same change messages.

use super::*;
use crate::items::kit::Densities;
use creeer_materials::MatterLaw;
use creeer_math::codec::{Reader, Writer};
use creeer_math::det;
use creeer_math::glam::DVec3;

fn spruce() -> MatterLaw {
    Densities::from_data(&creeer_data::Data::base())
        .expect("base pack")
        .law("spruce_green")
        .expect("spruce law")
}

fn stem3(radius: f64, sides: u8) -> SolidBody {
    SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -1.0),
                    radius,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.0),
                    radius,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 1.0),
                    radius,
                },
            ],
            sides,
            bark: true,
            r#gen: STEM_GEN,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    )
}

#[test]
fn derived_bond_on_a_two_cell_stem_has_the_shared_face_area() {
    // 3 rings = 2 frustum cells = 1 shared face at z = 0. Frustum caps are
    // area-exact (ADR-0052 H8: vertices scaled so the polygon area is the
    // circle's), so the shared area is πr² = π·0.15² m².
    let law = spruce();
    let stem = stem3(0.15, 12);
    let bonds = stem.bonds(&law);
    assert_eq!(bonds.len(), 1, "one interface, one bond: {bonds:?}");
    let bond = &bonds[0];
    let expected = std::f64::consts::PI * 0.15 * 0.15;
    assert!((bond.area - expected).abs() < 1e-9, "area {}", bond.area);
    assert_eq!((bond.a, bond.b), (BondEnd::Cell(0), BondEnd::Cell(1)));
    assert!(
        (bond.centroid.z).abs() < 1e-12,
        "centroid {:?}",
        bond.centroid
    );
    assert!(
        bond.normal.dot(DVec3::Z) > 1.0 - 1e-12,
        "normal ∥ grain: {:?}",
        bond.normal
    );
    // Normal ∥ grain: Hankinson tension is the parallel value (× scatter)
    // and the crack opens across the grain (×g_cross).
    let scatter = bonds::scatter_factor((0, 1));
    assert!(
        (bond.t_peak - law.f_t_par * scatter).abs() < 1e-9 * law.f_t_par,
        "t_peak {} want {}",
        bond.t_peak,
        law.f_t_par * scatter
    );
    assert_eq!(bond.g_c, law.g_cross);
    assert_eq!(bond.damage, 0.0);
    assert_eq!(bond.slip, DVec3::ZERO);
    // Deterministic: re-derivation is bit-identical, and scatter stays in
    // its stated band [1−0.866…, 1+0.866…] (CoV 0.25 uniform).
    assert_eq!(stem.bonds(&law), bonds);
    assert!((0.56..=1.44).contains(&scatter), "scatter {scatter}");
}

#[test]
fn hankinson_at_45_degrees_matches_wood_handbook_formula() {
    // Two frustums along the (1,1,0) diagonal share a face whose normal is
    // at 45° to the grain (x̂). Expected peak traction is the Handbook
    // formula P·Q/(P·sinⁿ45° + Q·cosⁿ45°) computed here from law fields,
    // times the bond's scatter factor.
    let law = spruce();
    let lo = shapes::cell_box(
        DVec3::new(-0.1, 0.0, 0.0),
        DVec3::new(0.1, 0.1, 0.1),
        FaceSurface::CutWood,
    )
    .expect("lo cell");
    let hi = shapes::cell_box(
        DVec3::new(0.1, 0.0, 0.0),
        DVec3::new(0.1, 0.1, 0.1),
        FaceSurface::CutWood,
    )
    .expect("hi cell");
    let grain45 = DVec3::new(1.0, 1.0, 0.0).normalize_or_zero();
    let body = SolidBody::from_cells(vec![lo, hi], "spruce_green", 800.0, Some(grain45));
    let bonds = body.bonds(&law);
    assert_eq!(bonds.len(), 1, "{bonds:?}");
    let bond = &bonds[0];
    let (p, q, n) = (law.f_t_par, law.f_t_perp, law.hankinson_n[0]);
    let (s, c) = (
        det::sin(std::f64::consts::FRAC_PI_4),
        det::cos(std::f64::consts::FRAC_PI_4),
    );
    let expected_mean = p * q / (p * det::pow(s, n) + q * det::pow(c, n));
    let expected = expected_mean * bonds::scatter_factor((0, 1));
    assert!(
        (bond.t_peak - expected).abs() < 1e-9 * expected,
        "t_peak {} want {expected} (mean {expected_mean})",
        bond.t_peak
    );
    // (n·g)² = ½ at 45°: g_c is the mean of the split and cross energies.
    assert!((bond.g_c - 0.5 * (law.g_split + law.g_cross)).abs() < 1e-9 * law.g_cross);
}

#[test]
fn partial_plane_cut_leaves_an_area_weighted_bond() {
    // A bounded kerf over the y<0 half of a 0.20×0.20 section at z=0 leaves
    // the y>0 half shared: bonded area 0.20·0.10 = 0.020 m², still one piece.
    let law = spruce();
    let mut beam = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.10, 0.10, 1.0),
            surface: FaceSurface::Bark,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    let v0 = beam.volume();
    let res = beam.apply(SolidCut::Plane {
        point: DVec3::ZERO,
        normal: DVec3::Z,
        kerf: 0.004,
        extent: Some(PlaneExtent {
            center: DVec3::new(0.0, -0.05, 0.0),
            along: DVec3::X,
            half_along: 0.10,
            across: DVec3::Y,
            half_across: 0.05,
        }),
        surface: FaceSurface::CutWood,
    });
    assert!(res.changed);
    assert!((v0 - (beam.volume() + res.removed_volume)).abs() < 1e-10);
    assert_eq!(
        beam.components(&law).len(),
        1,
        "half the section still holds"
    );
    // Subtraction decomposes the beam into below/middle/above pieces: the
    // ligament is two faces in series (z=∓kerf/2), each the unkerfed half
    // section 0.20·0.10 = 0.020 m² — the load-carrying area is 0.020 m².
    let faces: Vec<f64> = beam
        .bonds(&law)
        .iter()
        .filter(|b| b.centroid.z.abs() < 0.01 && b.normal.z.abs() > 0.99)
        .map(|b| b.area)
        .collect();
    assert_eq!(faces.len(), 2, "kerf faces in series: {faces:?}");
    for area in faces {
        assert!(
            (area - 0.020).abs() < 1e-9,
            "ligament face {area} want 0.020"
        );
    }
}

#[test]
fn sever_by_load_splits_a_notched_stem_with_no_blow() {
    // A 3-ring spruce stem notched at its bonded interface (z=0) from +X
    // until only a hinge strip remains there; then load alone, with the
    // ADR-0047 validation load (5.93 kN whose line meets the section at
    // x=+0.252 m — a leaning crown's resultant): compression on the notch
    // side, tension tearing from the hinge back. The tick must sever the
    // interface bond and split the stem without any cut.
    let law = spruce();
    let mut stem = stem3(0.15, 12);
    let res = stem.apply(SolidCut::Wedge {
        point: DVec3::new(0.15, 0.0, 0.0),
        into: DVec3::NEG_X,
        edge: DVec3::Y,
        depth: 0.26,
        half_angle: std::f64::consts::FRAC_PI_6,
        half_width: 0.30,
        surface: FaceSurface::CutWood,
    });
    assert!(res.changed);
    assert_eq!(stem.components(&law).len(), 1, "notched but still one stem");
    let v_notched = stem.volume();
    let weight = 5_930.0;
    let load_at = DVec3::new(0.252, 0.0, 0.0);
    let sevs = stem.structural_severances(&law, weight, load_at, DVec3::Z);
    assert!(!sevs.is_empty(), "load alone must sever the notched ring");
    // The severed bond is the interface bond in the hinge remnant (x<0,
    // the back of the notch), and the hinge way falls toward the notch
    // (+X) — the same physical fact the wedge test pins for utilisation.
    let all_bonds = stem.bonds(&law);
    let bond = all_bonds
        .iter()
        .find(|b| (b.a, b.b) == (BondEnd::Cell(sevs[0].bond.0), BondEnd::Cell(sevs[0].bond.1)))
        .expect("severed bond exists");
    assert!(
        bond.centroid.x < 0.0,
        "hinge remnant bond: {:?}",
        bond.centroid
    );
    assert!(
        sevs[0].hinge.1.x > 0.5,
        "must fall toward the notch: {:?}",
        sevs[0].hinge.1
    );
    for sev in &sevs {
        let applied = stem.apply(SolidCut::Sever {
            a: sev.bond.0,
            b: sev.bond.1,
        });
        assert!(applied.changed && applied.removed_volume == 0.0);
    }
    // Nothing was cut away by severing: volume is exactly the notched one,
    // now in two pieces.
    assert_eq!(stem.volume(), v_notched);
    let comps = stem.components(&law);
    assert_eq!(comps.len(), 2, "severed stem must be two pieces");
    let v_sum: f64 = comps.iter().map(SolidBody::volume).sum();
    assert!(
        (v_sum - v_notched).abs() < 1e-12,
        "mass conserved: {v_sum} vs {v_notched}"
    );
    // Negative twin: the same weight centred on the section never severs.
    let mut centred = stem3(0.15, 12);
    centred.apply(SolidCut::Wedge {
        point: DVec3::new(0.15, 0.0, 0.0),
        into: DVec3::NEG_X,
        edge: DVec3::Y,
        depth: 0.26,
        half_angle: std::f64::consts::FRAC_PI_6,
        half_width: 0.30,
        surface: FaceSurface::CutWood,
    });
    // Load on the section centroid (x from the slice at z=0).
    let c = centred
        .slice_section(DVec3::ZERO, DVec3::Z)
        .expect("section")
        .centroid;
    let mut doubled = law;
    doubled.f_m_par *= 2.0;
    doubled.f_c_par *= 2.0;
    doubled.f_t_par *= 2.0;
    doubled.f_t_perp *= 2.0;
    assert!(
        centred
            .structural_severances(&law, weight, DVec3::new(c.x, c.y, 0.0), DVec3::Z)
            .is_empty(),
        "centred load must not sever"
    );
    assert!(
        centred
            .structural_severances(&doubled, weight, load_at, DVec3::Z)
            .is_empty(),
        "twice-strength law must carry the load that severs spruce"
    );
}

#[test]
fn same_messages_give_bit_identical_cells_and_bonds() {
    // Server and client apply the same change messages (one copy reaching
    // the other by spec codec round-trip): cells, bonds and revision must
    // match bit for bit (rule e, LAWS 10).
    let law = spruce();
    let wedge = SolidCut::Wedge {
        point: DVec3::new(0.15, 0.0, -0.5),
        into: DVec3::NEG_X,
        edge: DVec3::Y,
        depth: 0.10,
        half_angle: std::f64::consts::FRAC_PI_6,
        half_width: 0.12,
        surface: FaceSurface::CutWood,
    };
    let plane = SolidCut::Plane {
        point: DVec3::new(0.0, -0.04, 0.0),
        normal: DVec3::Z,
        kerf: 0.003,
        extent: Some(PlaneExtent {
            center: DVec3::new(0.0, -0.04, 0.0),
            along: DVec3::X,
            half_along: 0.10,
            across: DVec3::Y,
            half_across: 0.06,
        }),
        surface: FaceSurface::CutWood,
    };
    let peel = SolidCut::Peel {
        point: DVec3::new(0.14, 0.0, 0.4),
        radius: 0.30,
        depth: 0.004,
    };
    let bore = SolidCut::Bore {
        point: DVec3::new(0.05, 0.0, -0.9),
        axis: DVec3::Z,
        radius: 0.03,
        depth: 0.6,
        sides: 8,
        surface: FaceSurface::CutWood,
    };
    let mut server = stem3(0.15, 12);
    let mut w = Writer::new();
    w.put(&server.spec());
    let bytes = w.finish();
    let mut r = Reader::new(&bytes);
    let spec: codec::SolidSpec = r.get().expect("spec decodes");
    let mut client = SolidBody::from_spec(spec);
    for cut in [wedge, plane, peel, bore] {
        assert!(server.apply(cut.clone()).changed);
        assert!(client.apply(cut).changed);
    }
    let sever = server
        .bonds(&law)
        .first()
        .map(|b| {
            let (BondEnd::Cell(a), BondEnd::Cell(b)) = (b.a, b.b) else {
                panic!("internal bond")
            };
            SolidCut::Sever { a, b }
        })
        .expect("a bond to sever");
    assert!(server.apply(sever.clone()).changed);
    assert!(client.apply(sever).changed);
    assert_eq!(server.revision, client.revision);
    assert_eq!(server.cells().len(), client.cells().len());
    for (a, b) in server.cells().iter().zip(client.cells().iter()) {
        assert_eq!(a.vertices, b.vertices, "cells must be bit-identical");
        assert_eq!(a.faces, b.faces, "cells must be bit-identical");
    }
    assert_eq!(server.bonds(&law), client.bonds(&law));
}

#[test]
fn sever_and_external_bond_codec_round_trip() {
    // Tag 6 round-trips; an unknown tag still errors; a hand-built external
    // Ground bond survives the spec codec field-exact.
    let cut = SolidCut::Sever { a: 3, b: 7 };
    let mut w = Writer::new();
    w.put(&cut);
    let bytes = w.finish();
    let mut r = Reader::new(&bytes);
    assert_eq!(r.get::<SolidCut>().expect("sever decodes"), cut);
    let mut w = Writer::new();
    w.u8(9);
    let bytes = w.finish();
    let mut r = Reader::new(&bytes);
    assert!(r.get::<SolidCut>().is_err(), "unknown tag must error");

    let external = Bond {
        a: BondEnd::Cell(0),
        b: BondEnd::Ground,
        area: 0.02,
        normal: DVec3::NEG_Z,
        centroid: DVec3::new(0.0, 0.0, -1.0),
        t_peak: 30e6,
        g_c: 9_000.0,
        damage: 0.0,
        slip: DVec3::ZERO,
        a_at: DVec3::new(0.0, 0.0, -1.0),
        b_at: DVec3::new(0.0, 0.0, -1.0),
        carried_kg: 0.0,
        drag_area: 0.0,
    };
    let mut body = stem3(0.15, 12);
    body.external = vec![external.clone()];
    let mut w = Writer::new();
    w.put(&body.spec());
    let bytes = w.finish();
    let mut r = Reader::new(&bytes);
    let spec: codec::SolidSpec = r.get().expect("spec decodes");
    assert_eq!(spec.external, vec![external.clone()]);
    assert_eq!(SolidBody::from_spec(spec).external, vec![external]);
}
