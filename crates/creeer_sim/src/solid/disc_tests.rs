//! The thin disc against convex cells (ADR-0126).

use super::*;
use crate::solid::PlaneExtent;
use crate::solid::{FaceSurface, SolidCut, shapes};

/// A disc of 0.2 m radius and 3 mm thickness about the z axis at `centre`.
fn disc(centre: DVec3) -> Disc {
    Disc {
        centre,
        axis: DVec3::Z,
        radius: 0.2,
        thickness: 0.003,
    }
}

/// A 0.10 × 0.08 × 0.72 m block about the origin.
fn block() -> SolidBody {
    let half = DVec3::new(0.05, 0.04, 0.36);
    let cell = shapes::cell_box(DVec3::ZERO, half, FaceSurface::CutWood).unwrap();
    SolidBody::from_cells(vec![cell], "spruce_c24", 420.0, Some(DVec3::Z))
}

/// `block` with a slot `width` wide cut up into it from below to `depth`.
fn slotted(width: f64, depth: f64) -> SolidBody {
    let mut b = block();
    let cut = SolidCut::Plane {
        point: DVec3::ZERO,
        normal: DVec3::Z,
        kerf: width,
        extent: Some(PlaneExtent {
            center: DVec3::new(0.0, -0.05 + 0.5 * (depth + 0.01), 0.0),
            along: DVec3::Y,
            half_along: 0.5 * (depth + 0.01),
            across: DVec3::X,
            half_across: 0.2,
        }),
        surface: FaceSurface::CutWood,
    };
    assert!(b.apply(cut).changed);
    b
}

#[test]
fn the_rim_meets_the_nearest_matter_and_nothing_beyond_its_margin() {
    let d = disc(DVec3::new(0.0, -0.25, 0.1));
    let near = d.touch(&block(), 0.02);
    let rim = near.rim.expect("1 cm off, within the margin");
    assert!((rim.distance - 0.21).abs() < 1e-12);
    assert!((rim.into - DVec3::Y).length() < 1e-12);
    assert!((rim.point - DVec3::new(0.0, -0.04, 0.1)).length() < 1e-9);
    assert!(near.faces.is_empty());
    assert_eq!(d.touch(&block(), 0.005), DiscTouch::default());
    // Beside the matter's end: nothing in its plane, nothing beside its faces.
    let past = disc(DVec3::new(0.0, -0.2, 0.5));
    assert_eq!(past.touch(&block(), 0.02), DiscTouch::default());
}

#[test]
fn a_disc_stands_free_in_the_slot_it_cut_and_is_held_by_its_walls() {
    // 5 cm deep in a 4 mm slot: the rim meets the slot's floor, the plate has half a
    // millimetre to each wall.
    let b = slotted(0.004, 0.05);
    let d = disc(DVec3::new(0.0, 0.01 - 0.2, 0.0));
    let touch = d.touch(&b, 0.01);
    let rim = touch.rim.expect("the floor of the slot");
    assert!((rim.distance - 0.2).abs() < 1e-9, "at {}", rim.distance);
    for side in [DVec3::Z, DVec3::NEG_Z] {
        let gaps: Vec<f64> = (touch.faces.iter())
            .filter(|f| f.away == side)
            .map(|f| f.gap)
            .collect();
        assert!(!gaps.is_empty(), "the wall towards {side}");
        assert!(gaps.iter().all(|g| (g - 0.0005).abs() < 1e-9), "{gaps:?}");
    }
    // Moved 1 mm along its axis it presses 0.5 mm into one wall, not its rim into both.
    let moved = disc(d.centre + DVec3::Z * 0.001);
    let pressed = moved.touch(&b, 0.01);
    let least = |side: DVec3| {
        (pressed.faces.iter())
            .filter(|f| f.away == side)
            .map(|f| f.gap)
            .fold(f64::INFINITY, f64::min)
    };
    assert!((least(DVec3::Z) + 0.0005).abs() < 1e-9);
    assert!((least(DVec3::NEG_Z) - 0.0015).abs() < 1e-9);
    assert!((pressed.rim.expect("the floor").distance - 0.2).abs() < 1e-9);
}

#[test]
fn leaning_on_a_wall_is_not_running_into_it() {
    // A slot 5 cm deep in, the plate 0.7 mm into its wall: the rim still meets the floor, not
    // the wall's edge at the slot's mouth, and its teeth lie across the floor's width.
    let b = slotted(0.004, 0.05);
    let d = disc(DVec3::new(0.0, 0.01 - 0.199, 0.0012));
    let touch = d.touch(&b, 0.01);
    assert!((touch.rim.unwrap().distance - 0.199).abs() < 1e-9);
    let (floor, length) = d.engaged(&b, DVec3::Y, 0.001).unwrap();
    assert!((floor - 0.199).abs() < 1e-9 && (length - 0.10).abs() < 1e-9);
    // Deep in the leaf of matter as thin as its kerf that is left before it, it is the leaf the
    // rim meets, not its side.
    let deep = disc(DVec3::new(0.0, 0.03 - 0.15, 0.0)).touch(&b, 0.01);
    assert!((deep.rim.unwrap().distance - 0.13).abs() < 1e-9);
}

#[test]
fn a_centre_within_matter_has_no_way_out_to_name() {
    let rim = disc(DVec3::ZERO).touch(&block(), 0.01).rim.unwrap();
    assert_eq!((rim.into, rim.distance), (DVec3::ZERO, 0.0));
}

#[test]
fn the_teeth_lie_in_the_width_of_matter_met() {
    let d = disc(DVec3::new(0.0, -0.24, 0.0));
    let (floor, length) = d.engaged(&block(), DVec3::Y, 0.001).unwrap();
    assert!((floor - 0.2).abs() < 1e-9 && (length - 0.10).abs() < 1e-9);
    // Across the block's diagonal corner the first millimetre meets 2 mm of it.
    let corner = DVec3::new(-0.05, -0.04, 0.0);
    let into = DVec3::new(1.0, 1.0, 0.0).normalize();
    let d = disc(corner - into * 0.2);
    let (floor, length) = d.engaged(&block(), into, 0.001).unwrap();
    assert!((floor - 0.2).abs() < 1e-9 && (length - 0.002).abs() < 1e-9);
}

#[test]
fn bites_in_one_plane_take_their_own_volume_and_leave_few_cells() {
    use crate::items::ContactProfile;
    use crate::solid::work::{Contact, KerfBite, apply_kerf};
    let mut b = block();
    let teeth = Contact {
        profile: ContactProfile::Toothed {
            kerf: 0.004,
            pitch: 0.008,
            length: 0.4,
            tip_radius: 0.0,
        },
        hardness_pa: 7.0e9,
        friction: 0.3,
        aim_dir: DVec3::Y,
        edge_dir: DVec3::X,
        energy_j: 26.6,
        impulse_n_s: 0.0,
    };
    let mut taken = 0.0;
    for k in 0..70 {
        let bite = KerfBite {
            start: DVec3::new(0.0, -0.04 + 0.001 * f64::from(k), 0.0),
            into: DVec3::Y,
            axis: DVec3::Z,
            depth: 0.001,
            half_length: 0.2,
        };
        let out = apply_kerf(&mut b, &teeth, &bite).unwrap();
        // 10 cm wide, 4 mm through, 1 mm deep.
        assert!((out.removed_m3 - 4.0e-7).abs() < 1e-12, "bite {k}");
        assert!(out.wear_m3 > 0.0);
        taken += out.removed_m3;
    }
    assert!((b.mass_properties().0 / 420.0 + taken - 0.1 * 0.08 * 0.72).abs() < 1e-9);
    assert!(b.cells().len() <= 5, "{} cells", b.cells().len());
    let blunt = Contact {
        profile: ContactProfile::Blunt { tip_radius: 0.02 },
        ..teeth
    };
    let bite = KerfBite {
        start: DVec3::ZERO,
        into: DVec3::Y,
        axis: DVec3::Z,
        depth: 0.001,
        half_length: 0.2,
    };
    assert!(apply_kerf(&mut b, &blunt, &bite).is_err());
}
