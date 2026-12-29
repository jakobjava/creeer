//! Before what one goes at (ADR-0145): a person who runs at a table, a wall or a tree slows down
//! on the legs in time to come to it gently, leans on it with a person's push, and where the
//! legs have no time for it (jumped at, slid at) catches the body on the arms.
//!
//! Without it the body, one rigid box, gave up its whole speed in one step: at a run of 4 m/s
//! 38 kN went through one joint of a bench, which fell apart, and the runner was knocked down.
//! With the arms alone, 1.5 kN over 0.55 m, a bench of 49 kg was shoved a metre and tipped over.
//!
//! The arms are a strut (`world/strut.rs`) from the body to what is before it, a damper alone,
//! solved in the step with both. It takes what stops the body on the way left.

use super::{MOST_SPEED, TORSO};
use creeer_math::glam::DVec3;
use creeer_physics::world::shape::{Pose, Shape};
use creeer_physics::world::strut::Strut;
use creeer_physics::world::{Touch, World};

/// How far before the body the hands meet what it goes at (m): an arm's reach from the
/// shoulder, 0.7 m or so, less the elbows' bend.
const ARMS: f64 = 0.55;
/// The most they and the back take (N): less than one wrist is struck with in a fall forward on
/// the hands (2.6 kN; Chiu & Robinovitch 1998).
const ARMS_MOST: f64 = 2000.0;
/// And the least they are put out for (N): what the legs do not stop in time.
const ARMS_LEAST: f64 = 1200.0;
/// How fast one comes to a thing without bracing (m/s): slower than that it is walked up to,
/// leaned on or pushed along; and how near it is touched (m).
const GENTLY: f64 = 0.3;
const LEFT: f64 = 0.04;
/// How hard the legs slow down before a thing (m/s²): from a run of 4 m/s it takes 2 m. And the
/// most they brake with (N), 6 m/s², as footballers do at their hardest (Harper et al. 2022): the
/// body follows the shrinking gap a little late.
const SLOWS: f64 = 4.0;
pub(super) const BRAKES: f64 = 630.0;
/// How far short of it they mean to be slow (m): with what the body follows late, it is at it.
const SHORT: f64 = 0.08;
/// How hard one pushes on with the body against what stands in the way (N): a hip against a
/// table, which gives a light thing a shove and leaves furniture standing (a bench of 49 kg,
/// 0.5 m deep, pressed at its top tips from about 110 N on: at 120 N and at 250 N it did, held
/// for a second), and not the 1.3 kN the legs climb with. What is to be moved is taken in hand.
const LEANS: f64 = 60.0;
/// How far apart the places on the way are looked at (m).
const LOOKS: f64 = 0.4;
/// Before it: the cosine between the way there and the way it goes, at least.
const BEFORE: f64 = 0.5;
/// How much of what is given up towards it is given up along it too (cloth on wood): met within
/// 31° of squarely, one stops.
const RUBS: f64 = 0.6;
/// What one does not slow down for (kg): it goes along. (Not what stands fast, however light: a
/// vice's screw, 0.9 kg, stopped who walked into it at 1.5 m/s with 5 kN, ADR-0156.)
const LIGHT: f64 = 10.0;

/// What is met on the way `way` from `x` (upright along `up`) within `margin`: the way out of it,
/// and where. Not what it goes past, nor what lies under or over it, nor what is in its hands.
fn met(
    world: &World,
    index: usize,
    (x, way, up): (DVec3, DVec3, DVec3),
    margin: f64,
) -> impl Iterator<Item = (DVec3, Touch)> {
    let pose = Pose {
        position: x,
        rotation: world.bodies[index].structure.orientation[0],
    };
    let aside = up.cross(way);
    // (As wide as it is there: turned to the way it goes, or sideways.)
    let wide = (pose.rotation * DVec3::X).dot(aside).abs() * TORSO.x
        + (pose.rotation * DVec3::Z).dot(aside).abs() * TORSO.z;
    let body = Shape::Box { half: TORSO };
    (world
        .things_near(pose, &body, margin, Some(index))
        .into_iter())
    .filter(|t| {
        t.other.is_none_or(|(b, n)| {
            let b = &world.bodies[b];
            let heavy = || b.structure.masses().iter().sum::<f64>() > LIGHT;
            !b.held && (b.structure.held_fast(n) || heavy())
        })
    })
    .filter_map(move |t| {
        // (By the way out along the ground: a table's edge that is tipping is met slantwise.)
        let out = (t.normal - up * t.normal.dot(up)).try_normalize()?;
        let before = -out.dot(way) >= BEFORE;
        let under = (t.point - x).dot(up).abs() > TORSO.y - LEFT;
        let past = (t.point - x).dot(aside).abs() > wide + LEFT;
        (before && !under && !past).then_some((out, t))
    })
}

/// How fast what is touched goes there.
fn goes(world: &World, t: &Touch) -> DVec3 {
    t.other.map_or(DVec3::ZERO, |(b, n)| {
        let s = &world.bodies[b].structure;
        s.velocity[n] + s.angular_velocity[n].cross(t.point - s.position[n])
    })
}

/// The walk (m/s) character `index` at `x`, going `v`, goes on with for the `walk` asked of it:
/// towards what is before it only as fast as the legs still stop from, and along it as asked.
/// Whether the legs brake for it, and the way out of what it leans on, if it is there.
///
/// It looks where it means to go and where it is going: gliding on slantwise, or to a stop, it
/// comes to things that are not on the way asked for.
pub(super) fn before(
    world: &World,
    index: usize,
    (x, v, up): (DVec3, DVec3, DVec3),
    walk: DVec3,
) -> (DVec3, bool, Option<DVec3>) {
    // (No more than legs run at: what was asked above it became speed along the thing.)
    let level = |u: DVec3| (u - up * u.dot(up)).clamp_length_max(MOST_SPEED);
    let (asked, going) = (level(walk), level(v));
    let (mut walk, mut slows, mut leans) = (walk, false, None);
    if asked.length() > GENTLY {
        walk = asked;
        for (out, gap, most) in ahead(world, index, (x, asked, up)) {
            let over = -walk.dot(out) - most;
            if over > 0.0 {
                // Along it with what is left, as rubbing past it: straight at a round trunk, a
                // little off its middle, they stop and are not led round it.
                walk += out * over;
                let along = walk - out * walk.dot(out);
                walk -= along.clamp_length_max(RUBS * over);
                slows = true;
            }
            if gap < LEFT {
                leans = leans.or(Some(out));
            }
        }
    }
    if going.length() > GENTLY {
        for (out, _, most) in ahead(world, index, (x, going, up)) {
            slows |= -going.dot(out) > most;
            // What is asked for does not take it there any faster either.
            walk += out * (-walk.dot(out) - most).max(0.0);
        }
    }
    (walk, slows, leans)
}

/// What stands before character `index` at `x` as far as it takes to stop from `going` (level):
/// the way out of each, how far off it is, and how fast one may still go at it (m/s), the most
/// squarely met first: the corners beside, met slantwise, would turn one aside.
fn ahead(
    world: &World,
    index: usize,
    (x, going, up): (DVec3, DVec3, DVec3),
) -> Vec<(DVec3, f64, f64)> {
    let speed = going.length();
    let way = going / speed;
    let far = 0.5 * speed * speed / SLOWS;
    let mut gone = 0.0;
    while gone < far {
        let mut all: Vec<_> = met(world, index, (x + way * gone, way, up), LOOKS)
            .map(|(out, t)| {
                let gap = t.gap.max(0.0) - gone * way.dot(out);
                let most = (GENTLY * GENTLY + 2.0 * SLOWS * (gap - SHORT).max(0.0)).sqrt()
                    - goes(world, &t).dot(out);
                (out, gap, most.max(0.0))
            })
            .collect();
        if !all.is_empty() {
            all.sort_by(|a, b| a.0.dot(way).total_cmp(&b.0.dot(way)));
            return all;
        }
        gone += LOOKS;
    }
    Vec::new()
}

/// The legs' force along the ground, `stride`, on what stands in the way, `out` the way out of it.
pub(super) fn pushing(stride: DVec3, out: DVec3) -> DVec3 {
    stride + out * (-stride.dot(out) - LEANS).max(0.0)
}

/// Character `index`, its centre at `x` going `v`, upright along `up`, braces against what it
/// comes to too fast: its arms put into the step. Whether it does.
pub(super) fn against(world: &mut World, index: usize, (x, v, up): (DVec3, DVec3, DVec3)) -> bool {
    let level = v - up * v.dot(up);
    let speed = level.length();
    if speed <= GENTLY {
        return false;
    }
    let way = level / speed;
    let (turn, mass) = {
        let s = &world.bodies[index].structure;
        (s.orientation[0], s.masses()[0])
    };
    let near: Vec<_> = met(world, index, (x, way, up), ARMS)
        .map(|(out, t)| ((goes(world, &t) - v).dot(out), out, t))
        .collect();
    let push = near
        .iter()
        .filter(|(closing, _, _)| *closing > GENTLY)
        .map(|(c, _, t)| 0.5 * mass * (c * c - GENTLY * GENTLY) / t.gap.max(LEFT))
        .fold(0.0, f64::max);
    if push <= ARMS_LEAST {
        return false;
    }
    // The hands go to the sturdiest of what is there, the nearest of those: to a table's top and
    // not to the strip nailed along its edge, which a person's weight breaks off.
    let bears = |t: &Touch| {
        let fast = |(b, n): &(usize, _)| world.bodies[*b].structure.held_fast(*n);
        (t.other.filter(|on| !fast(on))).map_or(f64::INFINITY, |(b, n)| {
            world.bodies[b].structure.masses()[n]
        })
    };
    let held = near
        .into_iter()
        .filter(|(closing, _, _)| *closing > GENTLY)
        .max_by(|a, b| {
            (bears(&a.2).total_cmp(&bears(&b.2))).then_with(|| b.2.gap.total_cmp(&a.2.gap))
        });
    let Some((closing, out, t)) = held else {
        return false;
    };
    let at_b = t.other.map_or(t.point, |(b, n)| {
        let s = &world.bodies[b].structure;
        s.orientation[n].conjugate() * (t.point - s.position[n])
    });
    if let Some((b, _)) = t.other {
        world.bodies[b].wake();
    }
    // (In one line with where it pushes: what it gives the one of turning it takes the other.)
    let to = t.point - x;
    world.add_strut(Strut {
        a: (index, 0),
        at_a: turn.conjugate() * (to - out * to.dot(out)),
        b: t.other,
        at_b,
        direction: out,
        rest: 0.0,
        stiffness: 0.0,
        damping: push / closing,
        most: ARMS_MOST,
        fastest: f64::INFINITY,
        walk: None,
    });
    true
}

#[cfg(test)]
#[path = "brace_tests.rs"]
mod tests;
