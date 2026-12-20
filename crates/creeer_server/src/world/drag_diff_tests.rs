//! Differential behaviour of streamed contact through cuts (physics-owner round): partial
//! cuts keep their support, a through-cut severs with mass conserved, resting supports
//! hold still, and the same motion cuts equivalent bodies alike. Outcomes only, through
//! the player's stream (LAWS 12).

use super::drag_tests::{
    hold, recipe_item, slab_world_t, stream_release, stream_tick, top_path, wait,
};
use super::*;
use creeer_math::glam::DVec3;

fn slab_mass(w: &ServerWorld) -> f64 {
    w.solids.bodies.values().map(|s| s.mass()).sum::<f64>()
}

#[test]
fn a_partial_cut_keeps_its_support_and_rests() {
    let (mut w, ada, slab, _e, _up, pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.15, 0.026), 420.0);
    wait(&mut w, ada, 60);
    hold(&mut w, ada, recipe_item("bow_saw"));
    // A short kerf, nowhere near through: two aims at the slab's centre line.
    let path = top_path(pose, 0.026, 0.0, -0.05, 0.05, 0.05);
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    assert!(
        w.solids.bodies.contains_key(&slab),
        "the partial cut severed the slab"
    );
    let before = slab_mass(&w);
    // The support holds: the blank rests where it was, drifting under a millimetre.
    let (pos0, _) = w.piece_world_pose(slab).expect("pose");
    for _ in 0..120 {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
    let (pos1, _) = w.piece_world_pose(slab).expect("pose");
    assert!(
        (pos1 - pos0).length() < 1e-3,
        "a resting partial-cut blank drifted {:.4} m",
        (pos1 - pos0).length()
    );
    assert!(
        (slab_mass(&w) - before).abs() <= 1e-9 * before.max(1.0),
        "mass moved while resting"
    );
}

#[test]
fn a_through_cut_severs_with_mass_conserved() {
    let (mut w, ada, slab, _e, _up, pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.15, 0.026), 420.0);
    wait(&mut w, ada, 60);
    hold(&mut w, ada, recipe_item("bow_saw"));
    let before = slab_mass(&w);
    let path = top_path(pose, 0.026, 0.0, -0.12, 0.12, 0.02);
    let mut severed = false;
    for at in &path {
        if !w.solids.bodies.contains_key(&slab) {
            severed = true;
            break;
        }
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    if !severed {
        // The pass may trench through and sever on release; either way the blank is gone
        // or split, never half-held with a through kerf.
        severed = !w.solids.bodies.contains_key(&slab) || w.solids.bodies.len() > 1;
    }
    assert!(severed, "the through pass did not sever the blank");
    // The cut wood leaves as chips of the same mass (ADR-00XX band for this pass:
    // kerf 2.2 mm over the cut length); the pieces that remain carry the rest.
    let after = slab_mass(&w);
    let removed = before - after;
    assert!(
        removed > 0.0 && removed <= 6.5e-5 * 420.0 * 1.1,
        "severance removed {removed} kg, outside the kerf band"
    );
    assert!(after > 0.0, "severance took the whole blank");
}

#[test]
fn resting_supports_hold_still() {
    let (mut w, ada, slab, _e, up, _pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.15, 0.026), 420.0);
    wait(&mut w, ada, 60);
    // A second slab laid on the first: resting support on support.
    let solid = creeer_sim::solid::SolidBody::from_base(
        creeer_sim::solid::SolidBase::Box {
            half: DVec3::new(0.1, 0.1, 0.02),
            surface: creeer_sim::solid::FaceSurface::CutWood,
        },
        "spruce_c24",
        420.0,
        Some(DVec3::X),
    );
    let (pos, turn) = w.piece_world_pose(slab).expect("pose");
    let atop = pos + up * (0.026 + 0.02 + 1e-3);
    let body = super::solids::body_for_solid(&solid, atop, turn, w.items.densities.as_ref())
        .expect("top slab body");
    let top = w.add_body(body, None);
    w.solids.bodies.insert(top, solid);
    let (t0, _) = w.piece_world_pose(top).expect("pose");
    for _ in 0..180 {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
    let (t1, _) = w.piece_world_pose(top).expect("pose");
    assert!(
        (t1 - t0).length() < 2e-3,
        "a resting support crept {:.4} m",
        (t1 - t0).length()
    );
}

#[test]
fn the_same_motion_cuts_equivalent_spots_alike() {
    let (mut w, ada, slab, _e, up, pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.15, 0.026), 420.0);
    wait(&mut w, ada, 60);
    hold(&mut w, ada, recipe_item("bow_saw"));
    // Spot A near one end, spot B near the other: the same short path, the same blank.
    let path_a = top_path(pose, 0.026, 0.0, -0.10, -0.06, 0.02);
    let path_b = top_path(pose, 0.026, 0.0, 0.06, 0.10, 0.02);
    for at in &path_a {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let mid_a = super::world_at(&w, slab, DVec3::new(-0.08, 0.0, 0.026));
    let depth_a = super::depth_at(&w, slab, mid_a, up);
    for at in &path_b {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let mid_b = super::world_at(&w, slab, DVec3::new(0.08, 0.0, 0.026));
    let depth_b = super::depth_at(&w, slab, mid_b, up);
    assert!(
        depth_a > 1e-4 && depth_b > 1e-4,
        "the spots did not cut: {depth_a} vs {depth_b}"
    );
    assert!(
        (depth_a - depth_b).abs() <= 0.05 * depth_a.max(depth_b) + 1e-4,
        "equivalent spots cut differently: {depth_a} vs {depth_b}"
    );
}

#[test]
fn a_ring_of_cuts_frees_its_centre_as_a_hole() {
    let (mut w, ada, slab, _e, _up, pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.15, 0.026), 420.0);
    wait(&mut w, ada, 60);
    hold(&mut w, ada, recipe_item("bow_saw"));
    let before = slab_mass(&w);
    // A square ring of through cuts around the centre, side 60 mm.
    let ring: Vec<Vec<DVec3>> = vec![
        top_path(pose, 0.026, -0.03, -0.03, 0.03, 0.01),
        top_path(pose, 0.026, 0.03, 0.03, -0.03, -0.01),
        vec![
            DVec3::new(-0.03, -0.03, 0.026),
            DVec3::new(-0.03, 0.03, 0.026),
        ],
        vec![
            DVec3::new(0.03, 0.03, 0.026),
            DVec3::new(0.03, -0.03, 0.026),
        ],
    ];
    let mut freed = false;
    for _round in 0..8 {
        for side in &ring {
            for at in side {
                if !w.solids.bodies.contains_key(&slab) {
                    break;
                }
                stream_tick(&mut w, ada, slab, *at);
            }
            stream_release(&mut w, ada);
        }
        let ids: Vec<EntityId> = w.solids.bodies.keys().copied().collect();
        freed = ids.iter().any(|&id| id != slab);
        if freed || !w.solids.bodies.contains_key(&slab) {
            break;
        }
    }
    // The centre piece came away, or the ring never closed: either way the blank is holed
    // or split, never whole with an unsevered ring.
    assert!(
        freed || !w.solids.bodies.contains_key(&slab),
        "the ring did not free its centre"
    );
    let after = slab_mass(&w);
    assert!(
        (after - before).abs() <= 0.05 * before,
        "the ring moved too much mass: {before} -> {after}"
    );
}
