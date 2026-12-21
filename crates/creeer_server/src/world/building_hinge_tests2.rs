//! Focused strip-detection tests for small boards (forge-preview dimensions)
//! and genuine point/area contact refusals (G3.2 playability seam fix).

use super::super::building_tests::{centre, fasten, wait};
use super::super::hinge::{hinge_axis, pair_contacts};
use super::super::tests::world;
use super::hinges;
use super::*;
use creeer_math::glam::{DMat3, DQuat};
use creeer_physics::world::Body;
use creeer_physics::world::joint::Kind as JointKind;
use creeer_physics::world::shape::Shape;
use creeer_sim::items::{Form, Item, Piece};

/// Exact `forge_preview` board size: 0.48 × 0.22 × 0.025 m.
fn small_plank() -> Item {
    Item::Piece(
        Piece::solid(
            "spruce_c24",
            420.0,
            Form::Block {
                size: DVec3::new(0.22, 0.025, 0.48),
            },
        ),
        Vec::new(),
    )
}

/// Unit hinge axis of the single hinge joint in `w`.
fn hinge_axis_world(w: &ServerWorld) -> DVec3 {
    let j = (w.world.joints().iter())
        .find(|j| matches!(j.kind, JointKind::Hinge { .. }))
        .expect("the hinge");
    let sa = &w.world.bodies[j.a.0].structure;
    (sa.orientation[j.a.1] * j.frame_a * DVec3::X).normalize()
}

/// Two 0.48 × 0.22 × 0.025 m loose boards placed side by side along their
/// 0.48 m edge hinge cleanly via `Command::Fasten(..., "bast_hinge")` even
/// when aimed right at one end (where `World::touching` collapsed the adjacent
/// half-hull to a midpoint and filtered out the second hull past `NEAR`).
#[test]
fn small_boards_hinge_cleanly_at_one_end_along_shared_edge() {
    let mut w = world();
    w.creative = true;
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let me = centre(&w, ada);
    let up = character::plumb(&w.world, me);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let north = up.cross(east);
    let ground = w.ground_under(me + east * 0.9);
    // Right-handed frame (det = +1): local X=east, Y=up, Z=-north.
    let lie = DQuat::from_mat3(&DMat3::from_cols(east, up, -north)).normalize();
    let a = w.add_item(small_plank(), ground + up * 0.013, true);
    let b = w.add_item(small_plank(), ground + up * 0.013 + east * 0.22, true);
    for id in [a, b] {
        let i = w.index(id).expect("there");
        w.world.bodies[i].structure.orientation[0] = lie;
    }
    wait(&mut w, ada, 120);
    // Aim right at the south end of the shared 0.48 m seam (0.24 m from centre).
    let end_at = (centre(&w, a) + centre(&w, b)) * 0.5 - north * 0.22;
    fasten(&mut w, ada, b, end_at, "bast_hinge").expect("begins");
    wait(&mut w, ada, 1300);
    assert!(
        w.take_notes().iter().any(|(_, n)| n.contains("fastened")),
        "the end-aimed small-board hinge was made"
    );
    assert_eq!(hinges(&w), 1, "exactly one hinge joint");
    let axis = hinge_axis_world(&w);
    let alignment = axis.dot(north).abs();
    assert!(
        alignment > 0.99,
        "hinge axis {axis:?} must lie along shared north edge {north:?} (dot {alignment:.4})"
    );
}

/// Two 0.48 × 0.22 × 0.025 m loose boards placed end-to-end along their
/// 0.22 m face produce a single narrow face patch (only one hull pair touches):
/// `World::touching` collapsed that patch to one midpoint and refused it,
/// while expanding the real overlap patch corners finds the true east edge.
#[test]
fn small_boards_hinge_cleanly_end_to_end_on_single_face_patch() {
    let mut w = world();
    w.creative = true;
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let me = centre(&w, ada);
    let up = character::plumb(&w.world, me);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let north = up.cross(east);
    let ground = w.ground_under(me + east * 0.9);
    // Right-handed frame (det = +1): local X=east, Y=up, Z=-north.
    let lie = DQuat::from_mat3(&DMat3::from_cols(east, up, -north)).normalize();
    let a = w.add_item(small_plank(), ground + up * 0.013, true);
    let b = w.add_item(small_plank(), ground + up * 0.013 + north * 0.48, true);
    for id in [a, b] {
        let i = w.index(id).expect("there");
        w.world.bodies[i].structure.orientation[0] = lie;
    }
    wait(&mut w, ada, 120);
    let seam = (centre(&w, a) + centre(&w, b)) * 0.5;
    fasten(&mut w, ada, b, seam, "bast_hinge").expect("begins");
    wait(&mut w, ada, 1300);
    assert!(
        w.take_notes().iter().any(|(_, n)| n.contains("fastened")),
        "the end-to-end small-board hinge was made"
    );
    assert_eq!(hinges(&w), 1, "exactly one hinge joint");
    let axis = hinge_axis_world(&w);
    let alignment = axis.dot(east).abs();
    assert!(
        alignment > 0.99,
        "hinge axis {axis:?} must lie along shared east edge {east:?} (dot {alignment:.4})"
    );
}

/// Two genuinely point-touching spheres still produce a single non-patch
/// contact and are refused by `hinge_axis`.
#[test]
fn point_touching_spheres_are_still_refused() {
    let mut pw = creeer_physics::world::World::new(DT);
    let a = pw.add(Body::rigid(
        Shape::Sphere { radius: 0.1 },
        1.0,
        DVec3::ZERO,
        DT,
    ));
    let b = pw.add(Body::rigid(
        Shape::Sphere { radius: 0.1 },
        1.0,
        DVec3::X * 0.2,
        DT,
    ));
    let contacts = pair_contacts(&pw, a, b, 0.03);
    assert_eq!(contacts.len(), 1, "two spheres touch at one point");
    let err = hinge_axis(&contacts, DVec3::X * 0.1, 4.0).expect_err("must refuse point contact");
    assert!(err.contains("strip"), "unexpected error: {err}");
}

/// Two square faces touching flat over an equal-aspect area are still refused.
#[test]
fn square_area_contact_is_still_refused() {
    let mut pw = creeer_physics::world::World::new(DT);
    let half = DVec3::splat(0.1);
    let a = pw.add(Body::rigid(Shape::Box { half }, 1.0, DVec3::ZERO, DT));
    let b = pw.add(Body::rigid(Shape::Box { half }, 1.0, DVec3::X * 0.2, DT));
    let contacts = pair_contacts(&pw, a, b, 0.03);
    assert!(contacts.len() >= 4, "box face patch keeps its corners");
    let err = hinge_axis(&contacts, DVec3::X * 0.1, 4.0).expect_err("must refuse square patch");
    assert!(err.contains("area"), "unexpected error: {err}");
}
