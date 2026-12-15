//! Regression tests for confirmed physics-core bug-hunt findings (docs/audits/bug-hunt/physics-core.md).

use super::shape::{Shape, StaticShape};
use super::*;
use creeer_math::glam::DVec3;

const DT: f64 = 1.0 / 60.0;

fn ground() -> StaticShape {
    StaticShape::Plane {
        normal: DVec3::Y,
        offset: 0.0,
    }
}

/// A crate asleep on a body that is taken out of the world (a fallen person's segment when
/// she rises) must fall, not float where the support was: removal wakes what it held up.
#[test]
fn a_crate_on_a_removed_body_falls_when_its_support_gives_way() {
    let mut world = World::new(DT);
    world.statics.push(ground());
    // Body 0: the support (1 m at y=0.5); body 1: the crate asleep on it (centre y=1.5).
    world.add(Body::rigid(
        Shape::Box {
            half: DVec3::splat(0.5),
        },
        100.0,
        DVec3::Y * 0.5,
        DT,
    ));
    world.add(Body::rigid(
        Shape::Box {
            half: DVec3::splat(0.5),
        },
        10.0,
        DVec3::Y * 1.5,
        DT,
    ));
    for _ in 0..240 {
        world.step();
    }
    assert_eq!(world.sleeping(), 2, "both settled asleep");
    world.retain_bodies(|i, _| i != 0);
    for _ in 0..180 {
        world.step();
    }
    let y = world.bodies[0].structure.position[0].y;
    assert!(
        (y - 0.5).abs() < 0.02,
        "the crate floats at y={y} where its support was, not at its rest height 0.5"
    );
}

/// Submerged bodies keep the water they must move with in a collision: two 2 kg balls
/// touching, one at 2 m/s, carrying added masses of 6 and 2 kg of still water, come to
/// the shared speed (2·2)/(2+6+2+2) = 1/3 m/s, not the dry-mass 1 m/s.
#[test]
fn added_mass_moves_with_a_rigid_body_in_a_collision() {
    use crate::structure::AddedMass;
    let mut world = World::new(DT);
    for (x, v, added) in [(-0.3, 2.0, 6.0), (0.3, 0.0, 2.0)] {
        let mut ball = Body::rigid(
            Shape::Sphere { radius: 0.3 },
            2.0,
            DVec3::new(x, 5.0, 0.0),
            DT,
        );
        ball.restitution = 0.0;
        ball.structure.velocity[0] = DVec3::new(v, 0.0, 0.0);
        ball.structure.added_mass = vec![AddedMass {
            node: 0,
            matrix: creeer_math::glam::DMat3::IDENTITY * added,
            momentum: DVec3::ZERO,
        }];
        world.add(ball);
    }
    world.step();
    for (k, body) in world.bodies.iter().enumerate() {
        let vx = body.structure.velocity[0].x;
        assert!(
            (vx - 1.0 / 3.0).abs() < 0.05,
            "body {k} at {vx} m/s, not the shared 1/3 (dry mass alone gives 1)"
        );
    }
}

/// A hinged bob swinging through its ground contact ends the step with its joint
/// point-velocity held: the last contact pass and the pose integration must not
/// leave the pivot point moving on its side.
#[test]
fn joint_velocity_holds_after_a_step_in_contact() {
    use crate::world::joint::{Joint, Kind};
    let mut world = World::new(DT);
    world.statics.push(ground());
    // Bob (r=0.25) hanging on a 0.75 m arm from a world pivot 1 m up, touching the
    // ground at the bottom of its swing, moving sideways at 2 m/s.
    let mut bob = Body::rigid(
        Shape::Sphere { radius: 0.25 },
        2.0,
        DVec3::new(0.0, 0.25, 0.0),
        DT,
    );
    bob.structure.velocity[0] = DVec3::new(2.0, 0.0, 0.0);
    bob.structure.angular_velocity[0] = DVec3::new(0.0, 0.0, -2.0 / 0.75);
    world.add(bob);
    let joint = Joint::new(
        &world,
        ((0, 0), None),
        (DVec3::new(0.0, 1.0, 0.0), DVec3::Z, DVec3::X),
        Kind::Hinge { range: None },
    );
    world.join(joint);
    world.step();
    let s = &world.bodies[0].structure;
    let arm = s.orientation[0] * world.joints()[0].at_a;
    let point_vel = s.velocity[0] + s.angular_velocity[0].cross(arm);
    assert!(
        point_vel.length() < 2e-3,
        "pivot point moving at {} m/s after the step",
        point_vel.length()
    );
}
