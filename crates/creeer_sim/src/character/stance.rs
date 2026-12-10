//! A settled stance's static grip (`character::steer`, ADR-0023 amended): when the soles
//! grip still rather than walk.

use creeer_math::glam::{DQuat, DVec3};
use creeer_physics::world::World;

/// Whether a settled stance grips statically this step, and at what damping (N·s/m):
/// nothing asked (no walk, not stopping, not jumping), settled upright on its legs
/// (`measures`: rising and travelling over the ground (m/s), legs' push over the body's
/// weight, upright cosine), and pressed by a steady load already on the body this step
/// (the air/sea load put on it before it is steered: a wind's ~18 N against <0.01 N of
/// still-air drag at a settled sway). The damping is mass/dt, the deadbeat of a velocity
/// constraint (Box2D/MuJoCo stick friction zeroes the slip speed within the cone): a gait
/// damper towards zero velocity creeps under any steady push instead (ADR-0023 amended).
pub(super) fn stance_c(
    args: (
        &World,
        usize,
        DVec3,
        bool,
        DVec3,
        DVec3,
        DVec3,
        f64,
        f64,
        DQuat,
    ),
) -> Option<f64> {
    let (world, index, up, nothing_asked, v, ground_v, going, legs, mass, q) = args;
    let measures = [
        (v - ground_v).dot(up).abs(),
        going.length(),
        legs / (mass * 9.806_65),
        (q * DVec3::Y).dot(up),
    ];
    let [rising, travelling, bearing, upright] = measures;
    let load = world.bodies[index].structure.load[0];
    let pressed = (load - up * load.dot(up)).length() > 0.1;
    (nothing_asked
        && rising < 0.3
        && travelling < 0.1
        && (bearing - 1.0).abs() < 0.15
        && upright > 0.99
        && pressed)
        .then(|| mass / world.dt())
}
