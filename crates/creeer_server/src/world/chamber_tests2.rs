//! Chamber tests, part 2 (split for the 400-line limit): the resting
//! (ungripped) chamber must never wake or load its board.

use super::chamber_tests::rig;
use super::*;
use creeer_math::glam::DVec3;
use std::f64::consts::PI;

#[test]
fn an_ungripped_resting_chamber_never_wakes_its_board() {
    let nozzle = PI * 0.01 * 0.01;
    let (mut w, rig) = rig(nozzle);
    let iu = w.index(rig.upper).unwrap();
    let was_asleep = w.world.bodies[iu].sleep.asleep;
    let input = AvatarInput::default();
    for _ in 0..120 {
        w.steer(rig.ada, &input);
        w.step();
    }
    let body = &w.world.bodies[iu];
    assert_eq!(
        body.structure.load[0],
        DVec3::ZERO,
        "resting chamber left a load on its board"
    );
    assert_eq!(
        body.structure.torque[0],
        DVec3::ZERO,
        "resting chamber left a torque on its board"
    );
    if was_asleep {
        assert!(
            body.sleep.asleep,
            "chambers_before woke a resting ungripped board"
        );
    }
}
