//! Generic pricing tests (GS-7, ADR-0071): disc closed forms for the
//! elastic junction, the twin-law bracket for the plastic hinge, the v33
//! Bond codec gate, and the compound load against `Tree::load_at`'s
//! gravity+wind algebra recomputed here.

use super::*;
use crate::items::kit::Densities;
use creeer_materials::MatterLaw;
use creeer_math::codec::{Reader, Writer};
use creeer_math::det;
use creeer_math::glam::{DVec2, DVec3};

fn spruce() -> MatterLaw {
    Densities::from_data(&creeer_data::Data::base())
        .expect("base pack")
        .law("spruce_green")
        .expect("spruce law")
}

/// The analytic disc section of radius `r` (m): area `πr²` and second
/// moments `πr⁴/4` stated exactly, vertices on the circle. A sliced
/// faceted stem cannot state a circle to 1e-9 (its polygon differs at
/// O(1/n²)), so the closed form is pinned on the section the formulae
/// price; `slice_section` itself is pinned in `bonds_tests`.
fn disc_slice(r: f64) -> CrossSection {
    let n = 128usize;
    #[allow(clippy::cast_precision_loss)]
    let vertices: Vec<DVec2> = (0..n)
        .map(|k| {
            let t = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
            DVec2::new(r * det::cos(t), r * det::sin(t))
        })
        .collect();
    CrossSection {
        origin: DVec3::ZERO,
        u: DVec3::X,
        v: DVec3::Y,
        normal: DVec3::Z,
        area: std::f64::consts::PI * r * r,
        centroid: DVec2::ZERO,
        i_uu: std::f64::consts::FRAC_PI_4 * r * r * r * r,
        i_vv: std::f64::consts::FRAC_PI_4 * r * r * r * r,
        i_uv: 0.0,
        polygons: vec![vertices.clone()],
        vertices,
    }
}

#[test]
fn disc_junction_matches_the_closed_form() {
    // σ = |F|/A at pure force, σ = |M|/W at pure moment, A = πr²,
    // W = πr³/4, over f_m_par — to 1e-9 relative.
    let law = spruce();
    let r = 0.15;
    let slice = disc_slice(r);
    let area = std::f64::consts::PI * r * r;
    let w = std::f64::consts::FRAC_PI_4 * r * r * r;
    let force = 40_000.0;
    let got = junction_utilisation(&law, &slice, DVec3::ZERO, DVec3::new(force, 0.0, 0.0), 0.0);
    let want = force / area / law.f_m_par;
    assert!((got / want - 1.0).abs() < 1e-9, "force: {got} vs {want}");
    let moment = 900.0;
    let got = junction_utilisation(&law, &slice, DVec3::ZERO, DVec3::ZERO, moment);
    let want = moment / w / law.f_m_par;
    assert!((got / want - 1.0).abs() < 1e-9, "moment: {got} vs {want}");
    // About an anchor offset along x the parallel-axis transfer leaves
    // the weakest principal value at the centroidal I (gradient along
    // y, farthest vertex still r away): same W, same utilisation.
    let got = junction_utilisation(
        &law,
        &slice,
        DVec3::new(0.05, 0.0, 0.0),
        DVec3::ZERO,
        moment,
    );
    assert!(
        (got / want - 1.0).abs() < 1e-9,
        "offset moment: {got} vs {want}"
    );
}

#[test]
fn twin_laws_bracket_the_hinge() {
    // Small axial load (1% of the crushing resultant) so the section is
    // bending-dominated: there the plastic block is homogeneous in its
    // two plateaus, and doubling both f_m_par and f_c_par halves the
    // utilisation. Doubling f_m_par alone cannot halve it — the
    // compression plateau still prices its share (ADR-0071 GS-7) — it
    // only moves the utilisation down, between the two.
    let law = spruce();
    let slice = disc_slice(0.15);
    let area = std::f64::consts::PI * 0.15 * 0.15;
    let weight = 0.01 * law.f_c_par * area;
    let load_at = DVec3::new(0.10, 0.0, 0.0);
    let (base, (pivot, way)) = hinge_utilisation(&law, &slice, DVec3::ZERO, weight, load_at);
    let direct = slice.utilisation(weight, DVec2::new(0.10, 0.0), law.f_m_par, law.f_c_par);
    assert!(
        (base - direct).abs() < 1e-12 * direct.max(1.0),
        "wrapper: {base} vs {direct}"
    );
    assert!(way.dot(DVec3::X) > 1.0 - 1e-12, "way {way}");
    assert!(
        (pivot.x + 0.15).abs() < 1e-9 && pivot.y.abs() < 1e-9,
        "pivot {pivot}"
    );

    let mut both = law;
    both.f_m_par *= 2.0;
    both.f_c_par *= 2.0;
    let (halved, _) = hinge_utilisation(&both, &slice, DVec3::ZERO, weight, load_at);
    let ratio = halved / base;
    assert!(
        (ratio - 0.5).abs() < 0.02,
        "both plateaus doubled: ratio {ratio}"
    );

    let mut tension_only = law;
    tension_only.f_m_par *= 2.0;
    let (less, _) = hinge_utilisation(&tension_only, &slice, DVec3::ZERO, weight, load_at);
    assert!(
        less < base && less > halved,
        "f_m_par alone brackets: {less} between {halved} and {base}"
    );
}

#[test]
fn bond_codec_round_trips_at_v33_and_defaults_below_it() {
    let bond = Bond {
        a: BondEnd::Cell(0),
        b: BondEnd::Ground,
        area: 0.02,
        normal: DVec3::NEG_Z,
        centroid: DVec3::new(0.0, 0.0, -1.0),
        t_peak: 30e6,
        g_c: 9_000.0,
        damage: 0.0,
        slip: DVec3::ZERO,
        a_at: DVec3::new(0.01, 0.02, -1.0),
        b_at: DVec3::new(3.0, 4.0, 5.0),
        carried_kg: 12.5,
        drag_area: 0.75,
    };
    let mut w = Writer::new();
    w.put(&bond);
    let bytes = w.finish();
    let mut r = Reader::new(&bytes);
    assert_eq!(r.get::<Bond>().expect("standalone round-trips"), bond);
    let mut r = Reader::versioned(&bytes, 33);
    assert_eq!(r.get::<Bond>().expect("v33 round-trips"), bond);

    // The same values in the pre-v33 layout (no trailing fields) decode
    // at v32 with anchors at the centroid and zero mass/area.
    let mut w = Writer::new();
    w.put(&bond.a);
    w.put(&bond.b);
    w.f64(bond.area);
    w.put(&bond.normal);
    w.put(&bond.centroid);
    w.f64(bond.t_peak);
    w.f64(bond.g_c);
    w.f64(bond.damage);
    w.put(&bond.slip);
    let old = w.finish();
    let mut r = Reader::versioned(&old, 32);
    let decoded = r.get::<Bond>().expect("v32 bytes decode");
    assert_eq!(decoded.a_at, bond.centroid);
    assert_eq!(decoded.b_at, bond.centroid);
    assert_eq!(decoded.carried_kg, 0.0);
    assert_eq!(decoded.drag_area, 0.0);
    assert_eq!(decoded.centroid, bond.centroid);
    assert_eq!(decoded.t_peak, bond.t_peak);
}

#[test]
fn derived_internal_bonds_carry_centroid_anchors_and_zeros() {
    let law = spruce();
    let stem = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -1.0),
                    radius: 0.15,
                },
                StemRing {
                    center: DVec3::ZERO,
                    radius: 0.15,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 1.0),
                    radius: 0.15,
                },
            ],
            sides: 12,
            bark: true,
            r#gen: STEM_GEN,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    let bonds = stem.bonds(&law);
    assert_eq!(bonds.len(), 1);
    assert_eq!(bonds[0].a_at, bonds[0].centroid);
    assert_eq!(bonds[0].b_at, bonds[0].centroid);
    assert_eq!(bonds[0].carried_kg, 0.0);
    assert_eq!(bonds[0].drag_area, 0.0);
}

#[test]
fn compound_load_matches_the_tree_gravity_wind_algebra() {
    // Tree::load_at without lean/bow/crown asymmetry (trees.rs:160):
    // weight = Σm·g, line through the mass centre, wind from
    // wind_on_crown (trees.rs:142) on an outline area of 3.7 m² acting
    // 7 m above the station, shift = F·h/weight. Recomputed here.
    let masses = [
        WeightedPoint {
            mass_kg: 120.0,
            centre: DVec3::new(0.1, -0.05, 6.0),
        },
        WeightedPoint {
            mass_kg: 80.0,
            centre: DVec3::new(-0.2, 0.1, 7.5),
        },
    ];
    let carried = [WeightedPoint {
        mass_kg: 25.0,
        centre: DVec3::new(0.0, 0.0, 8.0),
    }];
    let drags = [DragPoint {
        area_m2: 3.7,
        centre: DVec3::new(0.0, 0.0, 9.0),
    }];
    let station = DVec3::new(0.0, 0.0, 2.0);
    let wind = DVec3::new(8.0, -3.0, 2.0);
    let (weight, at) = compound_load(&masses, &carried, &drags, station, DVec3::Z, wind);

    let total: f64 = masses.iter().chain(carried.iter()).map(|p| p.mass_kg).sum();
    let want_weight = total * 9.806_65;
    let cx: f64 = masses
        .iter()
        .chain(carried.iter())
        .map(|p| p.mass_kg * p.centre.x)
        .sum::<f64>()
        / total;
    let cy: f64 = masses
        .iter()
        .chain(carried.iter())
        .map(|p| p.mass_kg * p.centre.y)
        .sum::<f64>()
        / total;
    let flat = DVec2::new(8.0, -3.0);
    let force = flat * (0.5 * 1.2 * 0.35 * 3.7 * flat.length());
    let shift = force * (7.0 / want_weight);
    assert!(
        (weight - want_weight).abs() < 1e-9 * want_weight,
        "weight {weight}"
    );
    assert!(
        (at.x - (cx + shift.x)).abs() < 1e-9,
        "x {} vs {}",
        at.x,
        cx + shift.x
    );
    assert!(
        (at.y - (cy + shift.y)).abs() < 1e-9,
        "y {} vs {}",
        at.y,
        cy + shift.y
    );
    assert_eq!(at.z, 2.0);

    // No wind: the line is the mass centre's, met at the station plane.
    let (weight0, at0) = compound_load(&masses, &carried, &drags, station, DVec3::Z, DVec3::ZERO);
    assert_eq!(weight0, weight);
    assert!(
        (at0.x - cx).abs() < 1e-12 && (at0.y - cy).abs() < 1e-12,
        "calm {at0}"
    );
}

#[test]
fn pricing_endpoint_guards_do_not_divide_by_zero() {
    let law = spruce();
    let empty = CrossSection {
        origin: DVec3::ZERO,
        u: DVec3::X,
        v: DVec3::Y,
        normal: DVec3::Z,
        area: 0.0,
        centroid: DVec2::ZERO,
        i_uu: 0.0,
        i_vv: 0.0,
        i_uv: 0.0,
        vertices: Vec::new(),
        polygons: Vec::new(),
    };
    assert_eq!(
        junction_utilisation(&law, &empty, DVec3::ZERO, DVec3::ZERO, 0.0),
        0.0
    );
    assert!(
        junction_utilisation(&law, &empty, DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0), 0.0)
            .is_infinite(),
        "positive force on a zero-area slice prices +inf, never NaN"
    );
    let slice = disc_slice(0.15);
    let (util, (pivot, _)) = hinge_utilisation(&law, &slice, DVec3::ZERO, 0.0, DVec3::ZERO);
    assert_eq!(util, 0.0);
    assert!(pivot.is_finite());
    let station = DVec3::new(1.0, 2.0, 3.0);
    assert_eq!(
        compound_load(&[], &[], &[], station, DVec3::Z, DVec3::new(5.0, 0.0, 0.0)),
        (0.0, station)
    );
}
