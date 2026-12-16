//! G3.2 step 2: sliding friction heats both solids' surfaces by the work the physics drained,
//! and a resting solid stays at ambient. Beside `friction_heat.rs` (its own file, the 400-line rule).

use crate::world::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::heat_state::AMBIENT_K;
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};

/// A lump of `material` (density `density`), half-extents `half`, in the solid's own frame.
fn lump(half: DVec3, material: &str, density: f64) -> SolidBody {
    SolidBody::from_base(
        SolidBase::Lump {
            half,
            surface: FaceSurface::Natural,
        },
        material,
        density,
        None,
    )
}

/// Adds `solid` with its centre at `at`, its thin axis along `up`, as a body and a solid record.
fn add_solid(w: &mut ServerWorld, solid: SolidBody, at: DVec3, up: DVec3) -> EntityId {
    let turn = DQuat::from_rotation_arc(DVec3::Y, up);
    let body = crate::world::solids::body_for_solid(&solid, at, turn, w.items.densities.as_ref())
        .expect("body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);
    id
}

/// A granite board on the ground, and a chert block resting on it (2 mm above). Returns
/// (board, block, up, east).
fn board_and_block(w: &mut ServerWorld) -> (EntityId, EntityId, DVec3, DVec3) {
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let board = add_solid(
        w,
        lump(DVec3::new(2.0, 0.05, 2.0), "granite", 2700.0),
        feet + up * 0.05,
        up,
    );
    let block = add_solid(
        w,
        lump(DVec3::splat(0.10), "granite", 2700.0),
        feet + up * (0.10 + 0.10 + 0.002),
        up,
    );
    (board, block, up, east)
}

#[test]
fn a_block_sliding_across_a_board_books_all_the_friction_work_into_both_surfaces() {
    let mut w = crate::world::tests::world();
    let (board, block, _up, east) = board_and_block(&mut w);
    // Let the landing settle, then slide the block east.
    for _ in 0..30 {
        w.step();
    }
    let i = w.index(block).expect("the block");
    w.world.bodies[i].structure.velocity[0] = east * 2.0;
    for _ in 0..120 {
        w.step();
    }
    let f = w.heat_live.friction;
    assert!(
        f.drained_j > 0.0,
        "a sliding block must drain friction work"
    );
    // The board also rests on the ground (a non-solid partner), so the ground's share is dropped:
    // the books close as booked + dropped = drained, and the block-board pair is booked.
    assert!(f.booked_j > 0.0, "the block-board contact books heat");
    let rel = ((f.booked_j + f.dropped_j) - f.drained_j).abs() / f.drained_j;
    assert!(
        rel <= 1e-9,
        "booked {} J + dropped {} J vs drained {} J (rel {rel:e})",
        f.booked_j,
        f.dropped_j,
        f.drained_j
    );
    let block_k = w.solids.bodies[&block].heat.surface_k;
    let board_k = w.solids.bodies[&board].heat.surface_k;
    assert!(block_k > AMBIENT_K, "the block warmed: {block_k} K");
    assert!(board_k > AMBIENT_K, "the board warmed: {board_k} K");
}

#[test]
fn a_block_resting_on_a_board_books_no_heat_once_it_has_landed() {
    let mut w = crate::world::tests::world();
    let (board, block, _up, _east) = board_and_block(&mut w);
    // The 2 mm drop onto the board warms both by the landing's slip (a real, small transient;
    // see the report). Once landed, rest books nothing: the temperatures stop moving exactly.
    for _ in 0..300 {
        w.step();
    }
    let landed = (
        w.solids.bodies[&block].heat.surface_k,
        w.solids.bodies[&board].heat.surface_k,
    );
    let drained = w.heat_live.friction.drained_j;
    for _ in 0..300 {
        w.step();
    }
    assert_eq!(w.solids.bodies[&block].heat.surface_k, landed.0);
    assert_eq!(w.solids.bodies[&board].heat.surface_k, landed.1);
    assert_eq!(
        w.heat_live.friction.drained_j, drained,
        "rest drains no friction work"
    );
    assert!(
        landed.0 >= AMBIENT_K,
        "the block never cools below ambient: {}",
        landed.0
    );
}
