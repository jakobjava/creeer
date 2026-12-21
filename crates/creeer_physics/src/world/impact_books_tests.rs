//! An impact's energy budget over a group already pressed together: what its contacts held
//! before the step is theirs, and may not be taken from the group's motion.

use super::shape::{Shape, StaticShape};
use super::*;
use crate::structure::section::STEEL_S235;
use crate::structure::shapes::{Base, space_frame};
use crate::structure::{Section, Structure};

const DT: f64 = 1.0 / 60.0;
const G: f64 = 9.806_65;

/// A steel frame carrying `tonnes` on its top, standing on smooth ground.
fn loaded_frame(tonnes: f64) -> (World, DVec3) {
    let tube = Section::round_tube(0.2, 0.02);
    let mut frame: Structure = space_frame([1, 1, 1], 2.0, tube, STEEL_S235, Base::Free);
    let radius = tube.extent[0].max(tube.extent[1]);
    frame.translate(DVec3::Y * radius);
    let top: Vec<usize> = (0..frame.node_count())
        .filter(|&i| frame.position[i].y > 1.0)
        .collect();
    #[allow(clippy::cast_precision_loss)] // four
    let share = 1000.0 * tonnes * G / top.len() as f64;
    for &i in &top {
        frame.load[i] = DVec3::NEG_Y * share;
    }
    let corner = frame.position[top[0]] + DVec3::Y * radius;
    let mut world = World::new(DT);
    world.statics.push(StaticShape::Plane {
        normal: DVec3::Y,
        offset: 0.0,
    });
    let mut body = Body::structure(frame, DT);
    // Square pads at its nodes: faces, as planks and feet have.
    for (_, shape) in &mut body.shapes {
        *shape = Shape::Box {
            half: DVec3::splat(radius),
        };
    }
    body.friction = 0.0;
    world.add(body);
    (world, corner)
}

/// A smooth 1 kg block landing on a loaded frame's corner keeps the speed it has along it: the
/// impact is across, and nothing holds it along. However much the frame carries, and
/// whether or not it was asleep. (What the frame's feet held, 0.9 J under 5 t and 32 J under
/// 100 t, was counted after the impact and not before: the budget fell below nought, and the
/// block stopped dead 8 mm above the pad.)
#[test]
fn a_landing_block_keeps_its_speed_along_a_loaded_frame() {
    for (tonnes, settle) in [(0.0, 20), (5.0, 20), (20.0, 20), (100.0, 20), (100.0, 600)] {
        let (mut world, corner) = loaded_frame(tonnes);
        for _ in 0..settle {
            world.step();
        }
        let asleep = world.bodies[0].sleep.asleep;
        let r = 0.1;
        let mut block = Body::rigid(
            Shape::Box {
                half: DVec3::splat(r),
            },
            1.0,
            corner,
            DT,
        );
        // It comes down on the corner a tenth of a second from now, 1 m/s along.
        let (along, down) = (1.0, 0.3);
        let t = 0.1;
        block
            .structure
            .translate(DVec3::new(-along * t, r + down * t + 0.5 * G * t * t, 0.0));
        block.structure.velocity[0] = DVec3::new(along, -down, 0.0);
        block.friction = 0.0;
        let b = world.add(block);
        let mut least = f64::MAX;
        for _ in 0..12 {
            world.step();
            least = least.min(world.bodies[b].structure.velocity[0].x);
        }
        assert!(
            least > 0.99 * along,
            "{tonnes} t (asleep {asleep}): the block slowed to {least} m/s along"
        );
    }
}
