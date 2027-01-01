//! People drawn with what they hold in one hand, where their swing has it (`animate/wield.rs`):
//! a stone struck with goes with the hand, as a made tool does.

use crate::animate::feet::Ground;
use crate::animate::hands::Hold;
use crate::demo::DemoMeshes;
use crate::part_view::{Form, Made, Thing};
use crate::people::{DrawnPerson, People};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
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

/// The cosine off the way the trunk faces that a head turns to (70 degrees).
const NECK_GOES: f64 = 0.34;

impl People {
    /// The way person `key`'s trunk faces as last drawn (what they carry goes with it).
    pub fn trunk(&self, key: u32) -> Option<DVec3> {
        self.animator.trunk(key)
    }

    /// Whether person `key` looks further round than a neck goes, the trunk still on its way: seen
    /// from within they would look down on their own hood (turning back at once with a stone picked
    /// up; 2027-01-01).
    pub(super) fn looks_round(&self, key: u32) -> bool {
        (self.looking.zip(self.trunk(key)).zip(self.eye())).is_some_and(|((way, trunk), eye)| {
            let level = way.reject_from(eye.normalize()).normalize_or_zero();
            level.dot(trunk) < NECK_GOES
        })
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
        let drawn = self.draw(people, dt, ground, scene);
        let forms = people
            .iter()
            .filter_map(|p| p.made.as_ref())
            .flat_map(forms);
        for ((c, q, half, colour), form) in drawn.into_iter().zip(forms) {
            if let Some(form) = form {
                let thing = Thing {
                    centre: c,
                    turn: q,
                    form,
                    made: Made::Colour(colour),
                    key: 0,
                    age: (0.0, 0.0),
                    mass: 0.0,
                };
                crate::physics_view::draw_things(scene, meshes, DVec3::ZERO, &[thing]);
                continue;
            }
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

/// A made tool's grip handle radius (m): the thinnest half extent of the part whose
/// oriented bounding box is closest to `grip` (clamped to what a hand closes on,
/// 10–30 mm), 16 mm if it has no parts.
pub(crate) fn haft(parts: &[creeer_net::message::Part], grip: DVec3) -> f64 {
    let dist_to = |p: &creeer_net::message::Part| {
        let local = p.turn.conjugate() * (grip - p.at);
        (local - local.clamp(-p.half, p.half)).length()
    };
    (parts.iter())
        .min_by(|a, b| dist_to(a).total_cmp(&dist_to(b)))
        .map_or(0.016, |p| p.half.min_element().clamp(0.010, 0.030))
}

/// How a made tool is held as it is carried: slantwise if all of it lies in line with its handle,
/// as a knife's blade does, else square across the fist.
pub(crate) fn carried(parts: &[creeer_net::message::Part], grip: DVec3) -> Hold {
    let radius = haft(parts, grip);
    let in_line =
        |p: &creeer_net::message::Part| (p.at - grip).reject_from(DVec3::X).length() < 1e-3;
    if parts.len() > 1 && parts.iter().all(in_line) {
        Hold::Slant(radius)
    } else {
        Hold::Grip(radius)
    }
}

/// For each piece of a made tool in hand what it is drawn as if that is no box: a round bar, as it is
/// lying (a knife's handle was a square block, its corners out between the fingers), a twisted one.
fn forms(
    (parts, _): &(Vec<creeer_net::message::Part>, DVec3),
) -> impl Iterator<Item = Option<Form>> {
    (parts.iter()).map(|p| {
        let round = (p.half.y - p.half.z).abs() < 1e-3 * p.half.x;
        (round || p.twist > 0.0).then(|| crate::part_view::made_form(p))
    })
}

/// How far beyond `grip` the handle there goes, toward the tool's working end (its x; m).
pub(crate) fn front(parts: &[creeer_net::message::Part], grip: DVec3) -> f64 {
    (parts.iter())
        .find(|p| {
            let local = p.turn.conjugate() * (grip - p.at);
            (local.abs() - p.half).max_element() < 1e-3
        })
        .map_or(0.0, |p| {
            let long = creeer_math::glam::DMat3::from_quat(p.turn).row(0).abs();
            p.at.x + long.dot(p.half) - grip.x
        })
}

/// A made tool's pieces (about its centre, `grip` where the hand holds it) placed in a hand's
/// grip `frame` (`Hands::grip`: +y along the handle, +z towards the working end): its haft (its
/// x) along the handle, its head (its +y) the working end.
pub(crate) fn in_hand(
    parts: &[creeer_net::message::Part],
    grip: DVec3,
    frame: Frame64,
) -> Vec<(DVec3, DQuat, DVec3, [u8; 3])> {
    let r = DQuat::from_mat3(&creeer_math::glam::DMat3::from_cols(
        DVec3::Y,
        DVec3::Z,
        DVec3::X,
    ));
    (parts.iter())
        .map(|p| {
            let at = frame.transform_point(r * (p.at - grip));
            (at, frame.rotation * r * p.turn, p.half, p.colour)
        })
        .collect()
}
