//! A hole bored bite by bite (ADR-0157).

use super::*;

#[test]
fn a_hole_bored_bite_by_bite_leaves_walls_and_a_core_and_takes_no_more_than_itself() {
    let half = DVec3::new(0.16, 0.011, 0.16);
    let base = SolidBase::Box {
        half,
        surface: FaceSurface::CutWood,
    };
    let mut slab = SolidBody::from_base(base, "spruce_c24", 420.0, Some(DVec3::X));
    let (r, axis) = (0.0125, DVec3::Y);
    let was = slab.volume();
    for k in 0..25 {
        let depth = 0.9e-3 * f64::from(k + 1);
        // (Never quite where it was: a place on a planet is rounded.)
        let off = DVec3::new(1e-9, 0.0, -1e-9) * f64::from(k % 3);
        let from = DVec3::new(0.02, -half.y + depth - 0.9e-3, 0.03) + off;
        slab.apply(SolidCut::Bore {
            point: from,
            axis,
            radius: r,
            depth: 0.9e-3,
            sides: 16,
            surface: FaceSurface::Split,
        });
        let sides = 8.0 * r * r * creeer_math::det::sin(std::f64::consts::TAU / 16.0);
        // (Its floor stays to the last, however thin.)
        let hole = sides * depth.min(2.0 * half.y);
        let gone = was - slab.volume();
        assert!((gone - hole).abs() < 1e-9, "bite {k}: {gone} of {hole} m3");
        assert!(slab.cells().len() <= 17, "{} cells", slab.cells().len());
    }
}

/// Set anywhere over it, a bit goes on in the hole it is as wide as: no more is cut beside it.
#[test]
fn a_bit_set_in_its_old_hole_goes_on_in_the_middle_of_it() {
    let half = DVec3::new(0.16, 0.011, 0.16);
    let base = SolidBase::Box {
        half,
        surface: FaceSurface::CutWood,
    };
    let mut slab = SolidBody::from_base(base, "spruce_c24", 420.0, Some(DVec3::X));
    let (r, axis, on) = (0.0125, DVec3::Y, DVec3::new(0.02, -half.y, 0.03));
    let bite = |slab: &mut SolidBody, from: DVec3, depth: f64| {
        slab.apply(SolidCut::Bore {
            point: from,
            axis,
            radius: r,
            depth,
            sides: 16,
            surface: FaceSurface::Split,
        });
    };
    bite(&mut slab, on, 0.004);
    let was = slab.volume();
    for (x, z) in [(0.0, 0.0), (0.004, -0.002), (-0.006, 0.006), (0.0, 0.008)] {
        let mut went = slab.clone();
        let set = went.hole_at(on + DVec3::new(x, 0.0, z), axis, r);
        let set = set.unwrap_or_else(|| panic!("{x} {z}: no hole"));
        assert!((set - on).length() < 1e-7, "{x} {z}: {}", set - on);
        bite(&mut went, set + axis * 0.004, 0.002);
        let sides = 8.0 * r * r * creeer_math::det::sin(std::f64::consts::TAU / 16.0);
        let gone = was - went.volume();
        assert!((gone - sides * 0.002).abs() < 1e-9, "{x} {z}: {gone}");
        assert_eq!(went.cells().len(), slab.cells().len());
    }
    // Beside it, over another's, and where there is none, it is not taken in.
    let beside = on + DVec3::new(0.014, 0.0, 0.0);
    assert!(slab.hole_at(beside, axis, r).is_none());
    assert!(slab.hole_at(on, axis, 0.8 * r).is_none());
    assert!(
        slab.hole_at(DVec3::new(-0.1, -half.y, 0.0), axis, r)
            .is_none()
    );
}
