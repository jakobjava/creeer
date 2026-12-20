//! The mesher's cut faces (ADR-0046 addendum): partial cuts stay inside their
//! patch, through holes open on both sides with no stale faces left inside,
//! and a second change to an already modified object replaces what it removes.

use crate::solid_meshes::solid_to_meshes;
use crate::solid_view::entity_paint;
use creeer_math::glam::{DVec3, Vec3};
use creeer_net::entity::EntityId;
use creeer_sim::solid::{FaceSurface, PlaneExtent, SolidBase, SolidBody, SolidCut};

fn box_solid() -> SolidBody {
    SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.3, 0.2, 0.2),
            surface: FaceSurface::Natural,
        },
        "spruce_green",
        450.0,
        None,
    )
}

/// A through bore opens on both ends: end annuli are cut wood, the walls are
/// radial cut faces, and no natural face remains inside the hole's radius.
#[test]
fn a_through_hole_opens_on_both_sides_with_no_stale_faces_inside() {
    let mut s = box_solid();
    assert!(
        s.apply(SolidCut::Bore {
            point: DVec3::new(-10.0, 0.0, 0.0),
            axis: DVec3::X,
            radius: 0.05,
            depth: 30.0,
            sides: 8,
            surface: FaceSurface::CutWood,
        })
        .changed
    );
    let paint = entity_paint(EntityId(1), &s, None);
    let (bark, cut, nat, _) = solid_to_meshes(&s, &paint);
    let _ = bark;
    // End annuli: cut triangles lying in the two end planes x = ±0.3.
    let ends: usize = cut
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|tri| {
            tri.iter()
                .all(|&i| (cut.vertices[i as usize].position[0].abs() - 0.3).abs() < 1e-3)
        })
        .count();
    assert!(ends >= 16, "both end annuli draw as cut wood ({ends})");
    // Walls: cut triangles whose normal is radial about the X axis.
    let walls: usize = cut
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|tri| {
            let n = Vec3::from(cut.vertices[tri[0] as usize].normal);
            n.x.abs() < 0.99
        })
        .count();
    assert!(walls > 0, "the hole's walls draw");
    // Nothing natural inside the hole's radius at either end.
    let inside: usize = nat
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|tri| {
            tri.iter().all(|&i| {
                let p = Vec3::from(nat.vertices[i as usize].position);
                p.x.abs() > 0.29 && (p.y * p.y + p.z * p.z).sqrt() < 0.051
            })
        })
        .count();
    assert_eq!(inside, 0, "no stale natural face inside the hole");
}

/// A bounded partial kerf stays inside its slab: every cut vertex lies within the
/// kerf, and the natural faces outside the patch are untouched.
#[test]
fn a_partial_cut_stays_inside_its_slab() {
    let mut s = box_solid();
    assert!(
        s.apply(SolidCut::Plane {
            point: DVec3::ZERO,
            normal: DVec3::X,
            kerf: 0.002,
            extent: Some(PlaneExtent {
                center: DVec3::ZERO,
                along: DVec3::Y,
                half_along: 0.1,
                across: DVec3::Z,
                half_across: 0.1,
            }),
            surface: FaceSurface::CutWood,
        })
        .changed
    );
    let paint = entity_paint(EntityId(1), &s, None);
    let (bark, cut, nat, _) = solid_to_meshes(&s, &paint);
    let _ = bark;
    assert!(!cut.indices.is_empty(), "the kerf draws");
    for &i in &cut.indices {
        let x = cut.vertices[i as usize].position[0];
        assert!(
            x.abs() <= 0.002 + 1e-6,
            "cut vertex outside the kerf slab x={x}"
        );
    }
    // Outside the patch the faces are still natural: triangles wholly beyond the
    // patch's rect (|y| > 0.1 + tol or |z| > 0.1 + tol, away from the slab) remain.
    let outside: usize = nat
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|tri| {
            tri.iter().all(|&i| {
                let p = Vec3::from(nat.vertices[i as usize].position);
                p.x.abs() > 0.01 && (p.y.abs() > 0.11 || p.z.abs() > 0.11)
            })
        })
        .count();
    assert!(
        outside > 0,
        "the faces outside the patch still draw natural"
    );
}

/// A second change to an already modified object: the second kerf widens the first
/// cut's patch, and no stale face from the first kerf survives inside the new slab.
#[test]
fn a_second_change_replaces_what_it_removes() {
    let mut s = box_solid();
    let kerf_at = |point: f64, kerf: f64, half: f64| SolidCut::Plane {
        point: DVec3::new(point, 0.0, 0.0),
        normal: DVec3::X,
        kerf,
        extent: Some(PlaneExtent {
            center: DVec3::new(point, 0.0, 0.0),
            along: DVec3::Y,
            half_along: half,
            across: DVec3::Z,
            half_across: half,
        }),
        surface: FaceSurface::CutWood,
    };
    assert!(s.apply(kerf_at(0.05, 0.002, 0.1)).changed);
    let paint = entity_paint(EntityId(1), &s, None);
    let (_, cut1, _, _) = solid_to_meshes(&s, &paint);
    assert!(!cut1.indices.is_empty(), "the first kerf draws");
    // The second change to the already-modified object: same place, wider kerf and
    // patch, so it takes the first kerf's walls with it.
    assert!(s.apply(kerf_at(0.05, 0.006, 0.15)).changed);
    let paint = entity_paint(EntityId(1), &s, None);
    let (_, cut2, _, _) = solid_to_meshes(&s, &paint);
    assert!(!cut2.indices.is_empty(), "the second kerf draws");
    for &i in &cut2.indices {
        let x = cut2.vertices[i as usize].position[0];
        assert!(
            (x - 0.05).abs() <= 0.003 + 1e-6,
            "stale cut face outside the new slab at x={x}"
        );
    }
    // The first kerf's own walls (x = 0.049/0.051) are gone with it.
    let stale: usize = cut2
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|tri| {
            tri.iter().all(|&i| {
                let v = &cut2.vertices[i as usize];
                let p = Vec3::from(v.position);
                p.y.abs() < 0.149 && p.z.abs() < 0.149
            }) && tri.iter().any(|&i| {
                let x = cut2.vertices[i as usize].position[0];
                (x - 0.049).abs() < 1e-3 || (x - 0.051).abs() < 1e-3
            })
        })
        .count();
    assert_eq!(stale, 0, "the old kerf's walls do not survive");
}
