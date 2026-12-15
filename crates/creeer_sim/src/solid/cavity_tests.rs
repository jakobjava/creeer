//! The prism builder and cavity subtraction (G3.2 S5): area-exact
//! pattern volumes, removed-mass closure (LAWS 3), and the vented/sealed
//! geometry the gas lock reads.

use super::shapes::cell_prism;
use super::{FaceSurface, SolidBase, SolidBody, cavity_is_open};
use crate::solid::codec::SolidSpec;
use creeer_math::codec::{Reader, Writer};
use creeer_math::glam::DVec3;
use std::f64::consts::PI;

fn rel(got: f64, want: f64) -> f64 {
    if want == 0.0 {
        got.abs()
    } else {
        (got - want).abs() / want.abs()
    }
}

fn host_box() -> SolidBody {
    SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.12, 0.06),
            surface: FaceSurface::Natural,
        },
        "fired_clay",
        1900.0,
        None,
    )
}

#[test]
fn prism_volume_is_its_polygon_area_times_length() {
    // Area-exact like cell_frustum: the scaled n-gon area is pi r^2 at
    // every side count, so the cell volume is pi r^2 L (the pattern
    // presses its full displaced volume out of the host).
    for (sides, radius, length) in [(6u8, 0.05, 0.02), (36, 0.06, 0.025), (3, 0.04, 0.05)] {
        let cell = cell_prism(
            DVec3::new(0.01, -0.02, 0.03),
            radius,
            length,
            sides,
            FaceSurface::Natural,
        )
        .expect("a prism cell");
        let want = PI * radius * radius * length;
        let err = rel(cell.volume, want);
        eprintln!(
            "prism n={sides}: volume {} vs area-exact {want} (rel {err:e})",
            cell.volume
        );
        assert!(err < 1e-9, "n={sides}: {} vs {want}", cell.volume);
        // Centred where asked (mass properties read the same cells).
        assert!((cell.centroid - DVec3::new(0.01, -0.02, 0.03)).length() < 1e-12);
    }
    assert!(cell_prism(DVec3::ZERO, 0.0, 0.02, 6, FaceSurface::Natural).is_none());
    assert!(cell_prism(DVec3::ZERO, 0.05, 0.0, 6, FaceSurface::Natural).is_none());
}

#[test]
fn a_prism_pattern_solid_persists_as_cells_with_no_new_variant() {
    // Builder-only decision (ADR-0056 addendum): a pattern born from
    // cell_prism saves as tagged cells in the existing spec codec — the
    // subtraction reads cells either way.
    let cell = cell_prism(DVec3::ZERO, 0.05, 0.02, 6, FaceSurface::Natural).unwrap();
    let body = SolidBody::from_cells(vec![cell], "fired_clay", 1900.0, None);
    let mut w = Writer::new();
    w.put(&body.spec());
    let bytes = w.finish();
    let mut r = Reader::new(&bytes);
    let back: SolidSpec = r.get().unwrap();
    r.end().unwrap();
    let restored = SolidBody::from_spec(back);
    assert!(rel(restored.volume(), body.volume()) < 1e-12);
}

#[test]
fn an_enclosed_pattern_removes_exactly_its_own_volume_and_mass() {
    let host = host_box();
    let before_mass = host.mass();
    let pattern = cell_prism(
        DVec3::new(0.02, -0.01, 0.0),
        0.04,
        0.03,
        6,
        FaceSurface::Natural,
    )
    .unwrap();
    let pattern_volume = pattern.volume;
    let (holed, removed_kg) =
        host.subtract_cells(std::slice::from_ref(&pattern), FaceSurface::Natural);
    let removed_volume = host.volume() - holed.volume();
    let err = rel(removed_volume, pattern_volume);
    eprintln!(
        "enclosed cavity: removed {removed_volume} vs pattern {pattern_volume} (rel {err:e})"
    );
    assert!(err < 1e-6, "clip tolerance: {err:e}");
    assert!(removed_kg > 0.0);
    // LAWS 3 closes in the caller: host + removed clay, nothing lost.
    let closure = rel(before_mass, holed.mass() + removed_kg);
    assert!(closure < 1e-12, "mass closure {closure:e}");
    assert!((removed_kg - 1900.0 * removed_volume).abs() < 1e-12 * removed_kg);
    // A fully enclosed cavity: sealed (the gas lock's geometry).
    assert!(!cavity_is_open(&host, std::slice::from_ref(&pattern)));
}

#[test]
fn a_pattern_poking_through_the_surface_opens_the_cavity() {
    let host = host_box();
    // Centred on the top face (z = +0.06): exactly half the prism lies
    // in the host, the rest pokes out — the sprue the player cut.
    let pattern = cell_prism(
        DVec3::new(0.0, 0.0, 0.06),
        0.04,
        0.04,
        6,
        FaceSurface::Natural,
    )
    .unwrap();
    let (holed, removed_kg) =
        host.subtract_cells(std::slice::from_ref(&pattern), FaceSurface::Natural);
    let removed_volume = host.volume() - holed.volume();
    let err = rel(removed_volume, 0.5 * pattern.volume);
    eprintln!(
        "surface cavity: removed {removed_volume} vs half pattern {} (rel {err:e})",
        0.5 * pattern.volume
    );
    assert!(err < 1e-6, "clip tolerance: {err:e}");
    assert!(removed_kg > 0.0);
    assert!(cavity_is_open(&host, &[pattern]));
}

#[test]
fn a_flush_cap_reads_open() {
    // Fix round 1, item 4: a pattern whose cap lies exactly on the
    // host's top face (z = +0.06) reaches the surface — on-surface
    // vertices count as open, not sealed. The subtraction itself
    // removes the whole prism (it lies inside, flush).
    let host = host_box();
    let pattern = cell_prism(
        DVec3::new(0.0, 0.0, 0.04),
        0.04,
        0.04,
        6,
        FaceSurface::Natural,
    )
    .unwrap();
    assert!(
        cavity_is_open(&host, std::slice::from_ref(&pattern)),
        "flush with the surface reads open"
    );
    let (holed, removed_kg) =
        host.subtract_cells(std::slice::from_ref(&pattern), FaceSurface::Natural);
    let removed_volume = host.volume() - holed.volume();
    let err = rel(removed_volume, pattern.volume);
    eprintln!(
        "flush cavity: removed {removed_volume} vs pattern {} (rel {err:e})",
        pattern.volume
    );
    assert!(err < 1e-6, "clip tolerance: {err:e}");
    assert!(removed_kg > 0.0);
}

#[test]
fn a_pattern_missing_the_host_changes_nothing() {
    let host = host_box();
    let pattern = cell_prism(
        DVec3::new(1.0, 0.0, 0.0),
        0.04,
        0.03,
        6,
        FaceSurface::Natural,
    )
    .unwrap();
    let (same, removed_kg) = host.subtract_cells(&[pattern], FaceSurface::Natural);
    assert_eq!(removed_kg, 0.0);
    assert_eq!(same, host, "untouched host returns bit-identical");
}
