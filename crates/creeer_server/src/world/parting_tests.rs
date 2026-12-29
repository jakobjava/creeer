//! What passes what, about a body and what it has in hand.

use super::*;
use crate::play::one_board::blank_world;
use crate::play::scenes::terrain;
use crate::world::trees_tests::put;
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat};
use creeer_net::message::AvatarInput;

/// Led round a bench at somebody's side a saw goes by it: it neither shoves the bench nor is left
/// behind; and the two touch again as soon as they are apart. (As it went in the game: taken up at
/// the bench's end, its frame about that, and stepping round to the vice they dragged the bench
/// 71 cm along; 2026-12-26.)
#[test]
fn a_tool_at_the_side_goes_by_what_one_walks_round() {
    let (mut w, site) = blank_world(terrain());
    let cog = &site.cog;
    let (east, north) = (cog.east, cog.north);
    let turns = DMat3::from_cols(east, cog.up(), north);
    let turn = DQuat::from_mat3(&turns) * DQuat::from_xyzw(-0.0346, 0.2168, -0.0497, -0.9742);
    let saw = site.tools[0];
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(cog.at(-0.7761, 0.0, -0.4659));
    put(&mut w, ada, feet);
    let at = cog.at(-0.7897, 0.9562, -0.1478);
    w.stand_at(saw, Frame64::new(at, turn.normalize()));
    let i = w.index(saw).expect("the saw");
    w.take_hold(ada, (i, 0), at).expect("takes the saw");
    let bench = w.index(cog.bench).expect("the bench");
    let stands = |w: &ServerWorld| w.world.bodies[bench].structure.position[0];
    let was = stands(&w);
    let mut passed = false;
    // Along the bench; then to where one saws at its vice, turning to it; and well away from it.
    let to = |walk: (f64, f64), facing: (f64, f64)| {
        let level = |v: (f64, f64)| east * v.0 + north * v.1;
        (level(walk), level(facing))
    };
    for (ticks, (walk, facing)) in [
        (52, to((0.0, 0.0), (0.98, 0.18))),
        (12, to((0.88, -0.66), (0.98, 0.20))),
        (30, to((1.03, -0.38), (0.95, 0.33))),
        (30, to((1.05, -0.34), (0.62, 0.78))),
        (12, to((0.88, -0.24), (0.02, 1.0))),
        (30, to((0.27, -0.06), (-0.49, 0.87))),
        (60, to((0.0, -1.2), (-0.49, 0.87))),
    ] {
        for _ in 0..ticks {
            let input = AvatarInput {
                walk,
                facing,
                ..AvatarInput::default()
            };
            w.steer(ada, &input);
            w.step();
            let i = w.index(saw).expect("the saw");
            passed |= w.world.passes(i, bench);
        }
    }
    let moved = (stands(&w) - was).length();
    assert!(moved < 5e-3, "the bench went {moved:.3} m along");
    assert_eq!(w.carried(ada), Some(saw), "still in hand");
    assert!(passed, "it came by the bench");
    let i = w.index(saw).expect("the saw");
    assert!(!w.world.passes(i, bench), "well away it passes it still");
}
