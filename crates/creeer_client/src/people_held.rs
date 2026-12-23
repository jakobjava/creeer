//! People drawn with what they hold in one hand, where their swing has it (`animate/wield.rs`):
//! a stone struck with goes with the hand, as a made tool does.

use crate::animate::feet::Ground;
use crate::demo::DemoMeshes;
use crate::part_view::Thing;
use crate::people::{DrawnPerson, People};
use creeer_math::Frame64;
use creeer_math::glam::DVec3;
use creeer_render::{Material, Scene};

/// Takes what each of `people` holds in one hand out of the `things` lying about, to be drawn
/// with them.
pub fn take(people: &mut [DrawnPerson], things: &mut Vec<Thing>) {
    for p in people {
        let Some(load) = p.holding.as_ref().filter(|l| l.one_hand) else {
            continue;
        };
        let key = u64::from(load.id);
        // (Its own, where it is: a piece of something else can share the number.)
        let near = load.frame.position;
        things.retain(|t| {
            let held = t.key == key && (t.centre - near).length() < load.half.length() + 0.05;
            if held {
                p.in_hand.push(*t);
            }
            !held
        });
    }
}

impl People {
    /// The way person `key`'s trunk faces as last drawn (what they carry goes with it).
    pub fn trunk(&self, key: u32) -> Option<DVec3> {
        self.animator.trunk(key)
    }

    /// Draws `people` as [`People::draw`] does, and what is in their hands: made tools' pieces,
    /// and what they hold in one hand where its swing has it.
    pub fn draw_with(
        &mut self,
        people: &[DrawnPerson],
        dt: f64,
        ground: &dyn Ground,
        scene: &mut Scene,
        meshes: &DemoMeshes,
    ) {
        // The made tools in hands as their pieces, as the world's made things are drawn.
        for (c, q, half, colour) in self.draw(people, dt, ground, scene) {
            let material = Material::dielectric(colour.map(|x| f32::from(x) / 255.0), 0.85);
            crate::physics_view::add_box(scene, meshes, DVec3::ZERO, (c, q, half), material, None);
        }
        for p in people {
            let swung = (p.holding.as_ref().zip(self.wielded(p.key)))
                .filter(|(load, (id, _))| load.id == *id)
                .map(|(load, (_, frame))| (load.frame.inverse(), frame));
            let things: Vec<Thing> = (p.in_hand.iter())
                .map(|t| match swung {
                    Some((from, to)) => {
                        let at = to * from * Frame64::new(t.centre, t.turn);
                        Thing {
                            centre: at.position,
                            turn: at.rotation.normalize(),
                            ..*t
                        }
                    }
                    None => *t,
                })
                .collect();
            crate::physics_view::draw_things(scene, meshes, DVec3::ZERO, &things);
        }
    }
}
