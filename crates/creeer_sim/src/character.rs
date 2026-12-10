//! A player's character (G1.2, ADR-0023): a person in a work suit, as a physics body like
//! any other. It replaces F5's test ball (now the save tests' `test_avatar.rs`).
//!
//! - **The body** is one rigid body: torso and head as a box from the knees up, with the mass and inertia of a person in a suit.
//! - **The legs** are a spring and damper from the hip to the ground found below it (a ray),
//!   with a person's leg stiffness and a strength limit: they hold the body up, absorb a
//!   landing, step it up a kerb, and push whatever they stand on back. They are a strut
//!   (`world::strut`), solved in the step with what they stand on: a light body under a boot
//!   is pressed into the ground, not thrown. Compressed beyond their
//!   reach, the body itself meets the ground: a real impact, its deceleration the contacts'.
//! - **Walking** is a force at the feet, within the friction between boot and ground (μ times
//!   the legs' force: a slope beyond the friction angle cannot be climbed, ice is slippery),
//!   and within the legs' strength. Its reaction pushes the ground's body.
//! - **Balance** is a torque towards upright, within the body's strength: a hard enough
//!   shove topples it. In the air there is neither (no air control: the jetpack's thrusters
//!   are the way to steer there, G1.2).
//!
//! The server steers every character, and a client its own predicted one, with the same code
//! from the same inputs (ADR-0008). A step's other reactions on other bodies (the walk's, the
//! balance's) are loads for that step alone: [`release`] takes them off after it, with the struts.

use creeer_math::glam::{DQuat, DVec3};
use creeer_physics::world::ray::Hit;
use creeer_physics::world::shape::Shape;
use creeer_physics::world::strut::Strut;
use creeer_physics::world::{Body, World};

/// A person (80 kg) in a work suit with its backpack (22 kg), without the jetpack's gas.
pub const DRY: f64 = 102.0;
/// The jetpack's nitrogen, full (kg): two 6 l bottles at 300 bar.
pub const TANK: f64 = 3.0;
/// The whole, the tank full.
pub const MASS: f64 = DRY + TANK;
/// Cold nitrogen's specific impulse (s): NASA's MMU and SAFER packs, about 70.
pub const ISP: f64 = 70.0;
/// The jetpack's most thrust (N): a little over its wearer's weight, for a second or two.
pub const THRUST_MOST: f64 = 1500.0;
/// Its attitude jets: their damping of spin (N·m·s/rad), most torque (N·m), and lever (m).
const ATTITUDE: (f64, f64, f64) = (60.0, 30.0, 0.3);
/// Standard gravity (m/s²), of the specific impulse.
const G0: f64 = 9.806_65;
/// From the feet to the top of the helmet, standing (m).
pub const HEIGHT: f64 = 1.85;
/// The hip's height above the feet, standing (m).
const HIP: f64 = 0.92;
/// The leg spring's length unloaded (m): standing it is pressed by the body's weight, 3.4 cm.
const LEG_LENGTH: f64 = HIP + MASS * 9.806_65 / LEG_STIFFNESS;
/// How far below the hip the legs reach for the ground (m): a step down they take.
const LEG_REACH: f64 = 1.1;
/// Leg stiffness (N/m): a person's in hopping and running, about 20 kN/m for 70 kg (Farley
/// & Morgenroth 1999), with this mass.
pub const LEG_STIFFNESS: f64 = 30_000.0;
/// Its damping, 0.6 of critical (a landing settles in a bounce or so).
const LEG_DAMPING: f64 = 1.2 * 1774.8;
/// The most the legs push (N): about 3.5 times the body's weight.
pub const LEG_MOST: f64 = 3600.0;
/// The speed the legs extend at (m/s) at which they push no more: their push falls linearly
/// with it from [`LEG_MOST`], as jumpers' do (Samozino et al. 2008; Jiménez-Reyes et al. 2017
/// measured 2.2–4.3 m/s, about 3.0 on average; G2.10, ADR-0023). (Without it, legs that found
/// a crate's top just under the hip pushed their whole 3,600 N as they straightened, and a
/// person tipping over it rose 1.1 m at 3.9 m/s.)
pub const LEG_FASTEST: f64 = 3.5;
/// The most the legs push sideways for walking (N): about 4 m/s² of this mass.
const STRIDE_MOST: f64 = 420.0;
/// The time a walk closes the gap to the velocity asked for (s); stopping, at the legs' most.
const RESPONSE: (f64, f64) = (0.25, 0.05);
/// The fastest it may be asked to move (m/s: a run in a suit).
pub const MOST_SPEED: f64 = 4.0;
/// Boot soles' friction (rubber on rock, dry).
const BOOTS: f64 = 0.9;
/// Balance: the torque upright's stiffness, damping and most (N·m/rad, N·m·s/rad, N·m): ankles, hips.
const BALANCE: (f64, f64, f64) = (5000.0, 640.0, 600.0);
/// Damping of spin about the vertical (N·m·s/rad): the feet hold it.
const YAW_DAMPING: f64 = 200.0;
/// How fast it leaves the ground in a jump (m/s: 0.4 m high).
pub const JUMP_SPEED: f64 = 2.8;
/// Landed, it may jump again: its legs bearing this (N: half its weight), falling under this (m/s).
const LANDED: (f64, f64) = (0.5 * MASS * 9.806_65, 0.3);
/// A swimmer's thrust at most (N): a person's, about 60–100 N sprinting.
const SWIM_MOST: f64 = 80.0;
/// The torque a swimmer keeps upright with at most (N·m).
const SWIM_BALANCE: f64 = 100.0;
/// How far above the surface its centre may be and it still swim (m): its body in the water.
const SWIMS_ABOVE: f64 = 0.4;

/// The body's box: from its knees (0.5 m above the feet) to the top of its helmet, as wide
/// and deep as a person in a suit (half extents, m). A box, not a rounded hull: two
/// 40-cornered hulls cost SAT 6,400 edge pairs, and a crowd of eight among crates took
/// 1.9 ms a tick to find its contacts; a body that does not turn about the vertical loses
/// little by being boxy.
const TORSO: DVec3 = DVec3::new(0.24, 0.5 * (HEIGHT - KNEES), 0.16);
/// Its bottom's height above the feet, standing (m).
const KNEES: f64 = 0.5;

/// Where the body's centre lies above the feet, standing (m).
const CENTRE: f64 = 0.5 * (HEIGHT + KNEES);

/// The hip's offset from the body's centre, in its frame (m, along its up).
fn hip() -> f64 {
    HIP - CENTRE
}

/// Where the body's centre lies above its feet, standing, and its hip (m): for drawing it.
pub fn heights() -> (f64, f64) {
    (CENTRE, HIP)
}

/// The body's half extents (m): for drawing it.
pub fn torso() -> DVec3 {
    TORSO
}

/// The character's body standing with its feet at `feet`, upright along `up`, at rest.
pub fn body(feet: DVec3, up: DVec3, dt: f64) -> Body {
    let at = feet + up.normalize() * CENTRE;
    let mut body = Body::rigid(Shape::Box { half: TORSO }, MASS, at, dt);
    let turn = DQuat::from_rotation_arc(DVec3::Y, up.normalize());
    body.structure.orientation[0] = turn;
    body.friction = BOOTS;
    body.restitution = 0.0;
    body.solver.reset_history(&body.structure);
    body
}

/// What a player asks of their character for one step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Intent {
    /// Where to walk (m/s along the ground; or swim).
    pub walk: DVec3,
    /// Jump if standing (swim up, in water).
    pub jump: bool,
    /// The jetpack's push, as a fraction of its most (world frame; length at most 1).
    pub thrust: DVec3,
    /// What it carries beyond its dry mass besides the jets' gas (kg: its pockets, G1.6a).
    pub load: f64,
    /// Stopping its walk (G1.10, `AvatarInput::stopping`): its legs brake at their most.
    pub stopping: bool,
    /// The hands' pull expected this step (N, world frame: what the grip pulled the load
    /// with last step). The legs brace against its reaction before it comes, as a person
    /// pushing braces for the pushback — without it the walk damper creeps backwards
    /// under a sustained push and whatever is held stops short of where it is aimed.
    pub brace: DVec3,
}

impl Intent {
    /// Walking (or jumping), no thrust.
    pub fn walk(walk: DVec3, jump: bool) -> Self {
        Self {
            walk,
            jump,
            ..Self::default()
        }
    }
}

/// Up at `at` as a plumb line hangs: against gravity with the planet's centrifugal pull (the
/// world's frame turns with it), not along the radius. Level ground is level by this up (the
/// terrain's datum is the same field's equipotential); by the radius, a person standing at
/// latitude 42° was pushed 0.021 m/s² sideways and crept 5 mm/s (G1.3i). Without a planet,
/// the radius.
pub fn plumb(world: &World, at: DVec3) -> DVec3 {
    world.planet.as_ref().map_or_else(
        || at.normalize(),
        |g| {
            (-g.acceleration(at))
                .try_normalize()
                .unwrap_or(at.normalize())
        },
    )
}

/// How a character stands after [`steer`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Footing {
    /// The legs' force on the body (N, world; zero in the air).
    pub legs: DVec3,
    /// The ground under the feet (its normal), if the legs reach it.
    pub ground: Option<DVec3>,
}

/// Steers character `index` for the next step: towards `walk` (m/s along the ground; `up`
/// the local vertical), jumping if asked and standing (swimming up, in water). `water` is
/// how deep its centre is under the sea's surface (m; none: no sea). Its reactions on the
/// bodies it stands on go into `reactions` (take them off after the step: [`release`]).
pub fn steer(
    world: &mut World,
    index: usize,
    intent: Intent,
    (up, water): (DVec3, Option<f64>),
    reactions: &mut Vec<Reaction>,
) -> Footing {
    let (walk, jump) = (intent.walk, intent.jump);
    let (x, q, v, w) = {
        let s = &world.bodies[index].structure;
        (
            s.position[0],
            s.orientation[0],
            s.velocity[0],
            s.angular_velocity[0],
        )
    };
    let hip = x + up * hip();
    // The ground where the feet are (`footprint.rs`): along the way walked, else as it faces.
    let way = (walk - up * walk.dot(up)).try_normalize();
    let facing = way.unwrap_or_else(|| {
        let z = q * DVec3::Z;
        (z - up * z.dot(up))
            .try_normalize()
            .unwrap_or_else(|| up.any_orthonormal_vector())
    });
    let hit = footprint::ground(world, index, (hip, up), facing);
    let standing = hit.filter(|h| h.normal.dot(up) > 0.0);
    // The ground's motion at the foot (a raft, a crate, a lift), the body's rise over it, and
    // how far the legs press what they step onto (`legs.rs`).
    let ground_v = |hit: &Hit| {
        hit.body.map_or(DVec3::ZERO, |(b, n)| {
            let s = &world.bodies[b].structure;
            s.velocity[n] + s.angular_velocity[n].cross(hit.point - s.position[n])
        })
    };
    let mass = world.bodies[index].structure.masses()[0];
    let rising = standing.map(|hit| {
        let rise = (v - ground_v(&hit)).dot(up);
        let onto = legs::stepped_onto(world, &hit);
        (ground_v(&hit), legs::rest(hit.distance, rise, (onto, mass)))
    });
    // The legs' spring and damper: a strut from the body's centre to the foot on what the
    // ray found, solved in the step with it (`world/strut.rs`; a load from it on a light body
    // threw it). Set even asleep: a support that wakes wakes the character.
    let leg = standing.zip(rising).map(|(hit, (_, (rest, _, most)))| {
        let b = hit.body;
        let at_b = b.map_or(hit.point, |(b, n)| {
            let s = &world.bodies[b].structure;
            s.orientation[n].conjugate() * (hit.point - s.position[n])
        });
        world.add_strut(Strut {
            a: (index, 0),
            at_a: DVec3::ZERO,
            b,
            at_b,
            direction: up,
            rest: rest + CENTRE - HIP,
            stiffness: LEG_STIFFNESS,
            damping: LEG_DAMPING,
            most,
            fastest: LEG_FASTEST,
            walk: None,
        })
    });
    // Asleep and asked for nothing: it stands as it fell asleep. (Its walk's force taken
    // again from where it rests differs from the force it fell asleep under in its last
    // bits, and a changed load wakes a body: it never slept, and was never parked.)
    if world.bodies[index].sleep.asleep && intent == Intent::default() {
        let legs = standing.map_or(0.0, |h| {
            (LEG_STIFFNESS * (LEG_LENGTH - h.distance)).clamp(0.0, LEG_MOST)
        });
        return Footing {
            legs: up * legs,
            ground: hit.map(|h| h.normal),
        };
    }
    let mut footing = Footing::default();
    let mut mine = None;
    let (mut force, mut torque) = (DVec3::ZERO, DVec3::ZERO);
    if let Some((hit, (ground_v, (_, push, _)))) = standing.zip(rising) {
        let legs = push.clamp(0.0, LEG_MOST);
        // Walking: towards the velocity asked for, along the ground, relative to it.
        let n = hit.normal;
        let along = |u: DVec3| u - up * u.dot(up);
        let (wanted, going) = (legs::most(along(walk), MOST_SPEED), along(v - ground_v));
        let stop = usize::from(intent.stopping && wanted == DVec3::ZERO);
        // Standing still (nothing asked, not stopping, not jumping, and settled upright on
        // its legs: rising slowly over the ground, travelling slowly across it, legs bearing
        // about the body's weight, body upright): the soles grip statically —
        // [`feet::walks`] at one step's damping (mass/dt, the deadbeat of a velocity constraint:
        // Box2D/MuJoCo stick friction zeroes the slip speed within the cone `feet::walks`
        // caps it by), solved in the step on fixed ground as on a body. A gait damper towards
        // zero velocity instead creeps under any steady push (an 18 N wind at 4 cm/s against
        // the 0.25 s response; ADR-0042 measured a stiff in-step damper and rejected it for
        // the gates it moved — this is that damper only in a settled stance, at the cone's
        // full μN, never the 100 N it was capped by there). Still arriving on its legs (a
        // fall's touchdown or recovery crosses those bounds) keeps the gait response, as do
        // walking and stopping exactly as before.
        let settled = (v - ground_v).dot(up).abs() < 0.3
            && going.length() < 0.1
            && (legs / (mass * 9.806_65) - 1.0).abs() < 0.15
            && (q * DVec3::Y).dot(up) > 0.99;
        // And only under a steady push already on the body this step (the air's and sea's load
        // `surroundings.push` put on it before it is steered: a wind's ~18 N here, against
        // <0.01 N of still-air drag at a settled sway's speeds): static friction is what
        // answers an applied force, and with nothing pressing the gait response stands bit
        // for bit as it always did. Prediction pushes its surroundings first too (below).
        let pressed = along(world.bodies[index].structure.load[0]).length() > 0.1;
        let stance = wanted == DVec3::ZERO && !intent.stopping && !jump && settled && pressed;
        let c = if stance {
            mass / world.dt()
        } else {
            MASS / [RESPONSE.0, RESPONSE.1][stop]
        };
        let stride = legs::most((wanted - going) * c, STRIDE_MOST);
        // The foot's force within the friction cone of the ground under it.
        let mu = BOOTS.min(
            hit.body
                .map_or(world.static_friction, |(b, _)| world.bodies[b].friction),
        );
        let foot = up * legs + stride;
        let pressing = foot.dot(n).max(0.0);
        let mut sliding = foot - n * foot.dot(n);
        let slides = sliding.length() > mu * pressing;
        if slides {
            sliding = sliding.normalize_or_zero() * mu * pressing;
        }
        // The foot's force in all; the strut gives its legs' part (as it is when the step ends,
        // the legs here as the step begins: on level ground the rest is the walk alone).
        footing = Footing {
            legs: n * pressing + sliding,
            ground: Some(n),
        };
        force = footing.legs - up * legs;
        // A stance is carried by the legs' strut's walk (above), on fixed ground as on a body:
        // no load is left for the step. Else on a body the strut carries the foot's force
        // (`feet.rs`): sliding, along its friction cone's edge; else the walk too, as a damper
        // along the ground. On fixed ground walking/stopping, the walk is the load above.
        let leg = (leg.expect("standing"), &hit);
        force = if stance {
            feet::walks(world, leg, (up, DVec3::ZERO), (c, legs, mu))
        } else if slides {
            feet::slides(world, leg, (x, v), footing.legs)
        } else if hit.body.is_some() {
            feet::walks(world, leg, (up, going + stride / c), (c, legs, mu))
        } else {
            None
        }
        .unwrap_or(force);
        // Upright, within the body's strength; and the feet hold its spin about the vertical.
        let tilt = (q * DVec3::Y).cross(up);
        let (k, c, most) = BALANCE;
        let spin_up = up * w.dot(up);
        torque = tilt * k - (w - spin_up) * c - spin_up * YAW_DAMPING;
        if torque.length() > most {
            torque = torque.normalize() * most;
        }
        // On a body, what the feet can carry to it through the face under them (`feet.rs`).
        torque = feet::carried(world, &hit, (pressing, mu), torque);
        if let Some((b, node)) = hit.body {
            let s = &world.bodies[b].structure;
            mine = Some(Reaction {
                body: b,
                node,
                force: -force,
                torque: -torque - (hit.point - s.position[node]).cross(force),
                held: world.bodies[b].held,
                mass: None,
            });
        }
        if jump && legs > 0.0 {
            legs::jump(world, (index, &hit), (x, v, ground_v, up));
        }
    } else if water.is_some_and(|depth| depth > -SWIMS_ABOVE) {
        (force, torque) = swim::stroke((walk, jump), (up, q, v, w));
    }
    if let Some((push, hold, mass)) = jetpack(world, index, intent.thrust, w, intent.load) {
        force += push;
        torque += hold;
        reactions.push(Reaction {
            body: index,
            node: 0,
            force: DVec3::ZERO,
            torque: DVec3::ZERO,
            held: true,
            mass: Some(mass),
        });
    }
    // Bracing against the hands' expected pull: the legs supply it through the ground
    // (the walk strut's friction cone still caps what they transmit), so a sustained
    // push does not creep the character backwards off its aim.
    force += intent.brace;
    let s = &mut world.bodies[index].structure;
    s.load[0] = force;
    s.torque[0] = torque;
    // Standing, it is stepped as held (BDF2), and so is another body its legs push: equal and
    // opposite loads keep momentum only under one scheme, and a client's prediction, set back to
    // the server's state, cannot know Newmark's carried acceleration (8 % of its corrections
    // were over a centimetre stepped free on the ground). In the air it steps free (Newmark),
    // whose impulses are exact: BDF2 takes part of a force switched on with it (a full tank
    // burnt held fell 0.6 % short of Tsiolkovsky's Δv; free, it is exact to six digits).
    world.bodies[index].held = footing.ground.is_some();
    if let Some(r) = mine.filter(|r: &Reaction| r.body != index) {
        // Stepped as the character is: equal and opposite loads keep momentum only so.
        world.bodies[r.body].held = true;
        let s = &mut world.bodies[r.body].structure;
        s.load[r.node] += r.force;
        s.torque[r.node] += r.torque;
        reactions.push(r);
    }
    footing
}

#[cfg(test)]
mod tests;

/// The ragdoll's bones as a table for the art scripts.
pub mod bones;
#[cfg(test)]
mod drawn_tests;
#[cfg(test)]
mod fall_tests;
mod feet;
#[cfg(test)]
mod feet_tests;
mod footprint;
#[cfg(test)]
mod footprint_tests;
pub use feet::{Reaction, release};
/// Injury from impacts.
pub mod injury;
mod jetpack;
mod legs;
mod mass;
mod swim;
use jetpack::jetpack;
pub use mass::{gas, refill, set_load};
#[cfg(test)]
mod jet_tests;
/// A character fallen: its ragdoll.
pub mod ragdoll;
#[cfg(test)]
mod ragdoll_bench;
#[cfg(test)]
mod swim_tests;
