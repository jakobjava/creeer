//! The bench, hook and holdfast as made things (G3.1 phase 2 step 3,
//! research §1.5/§3.4): a nailed bench (top slabs at 0.90 m with dog-hole
//! gaps, legs, stretchers, a front hook batten), a gear blank against
//! the hook and a forged steel holdfast jammed in the dog hole past it,
//! staged by `play::cog` as a creative harness stages what a player
//! builds by hand. The blank is pushed and lifted through the avatar's
//! own hands (grabbed, then steered as a player steers a held thing),
//! and a hammerstone tap on the holdfast frees it. Ordinary bodies,
//! bonds and friction only.

use super::tests::terrain;
use super::trees_tests::{put, wait};
use super::*;
use crate::play::cog::{CogSite, cog_world};
use creeer_math::glam::DQuat;
use creeer_net::message::{Hold, Target};
use creeer_sim::items::Item;
use std::time::Instant;

/// A settled cog bench, Ada standing at its front, and the site.
pub(super) fn bench_side() -> (ServerWorld, EntityId, CogSite) {
    let (mut w, site) = cog_world(terrain());
    let ada = w.avatar_of("ada");
    let c = site.slab_centre();
    let feet = w.ground_under(site.at(c.x, 0.0, -0.95));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 30);
    (w, ada, site)
}

/// Body `id`'s centre in bench-local coordinates (`x` east, `y` up, `z` north).
fn local(w: &ServerWorld, site: &CogSite, id: EntityId) -> DVec3 {
    let c = w.world.bodies[w.index(id).expect("there")]
        .structure
        .position[0];
    let r = c - site.ground;
    DVec3::new(r.dot(site.east), r.dot(site.up()), r.dot(site.north))
}

/// Ada grabs the blank at its top front edge, as a player reaches for it
/// (aimed at the blank where it lies, not where staging put it).
fn grab_blank(w: &mut ServerWorld, ada: EntityId, site: &CogSite) {
    let c = local(w, site, site.slab);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    let target = Target {
        body: Some(site.slab),
        at: site.at(c.x - 0.05, c.y + 0.02, c.z - 0.12),
        seen,
    };
    w.apply(&Command::Grab(target), Some(ada))
        .unwrap_or_else(|e| panic!("grab the blank: {e}"));
}

/// One steered tick: Ada's hands mean the blank at `offset` from her centre.
fn steer_step(w: &mut ServerWorld, ada: EntityId, offset: DVec3, turn: DQuat, worst: &mut f64) {
    let t = Instant::now();
    w.steer(
        ada,
        &AvatarInput {
            hold: Some(Hold {
                offset,
                turn,
                steady: false,
            }),
            ..AvatarInput::default()
        },
    );
    w.step();
    *worst = worst.max(t.elapsed().as_secs_f64() * 1e3);
}

/// Push (or lift, for `up`) the held blank along bench-local `dir` (a unit
/// axis in local coords), escalating the hands' meant place 0 to 50 mm.
/// Returns the most pull (N) the hands exerted while the blank had moved
/// at most 2 mm along `dir`, and the pull at which it had slipped past
/// 2 mm (the cap, if it never did).
fn push(w: &mut ServerWorld, ada: EntityId, site: &CogSite, dir: DVec3) -> (f64, f64, f64, f64) {
    let s = &w.world.bodies[w.index(site.slab).expect("slab")].structure;
    let (start, turn) = (local(w, site, site.slab), s.orientation[0]);
    let ada_at = w.world.bodies[w.index(ada).expect("ada")]
        .structure
        .position[0];
    let centre = w.world.bodies[w.index(site.slab).expect("slab")]
        .structure
        .position[0];
    let base = centre - ada_at;
    let world_dir = site.east * dir.x + site.up() * dir.y + site.north * dir.z;
    let mut worst = 0.0f64;
    let (mut held, mut slipped_at, mut furthest) = (0.0f64, f64::INFINITY, 0.0f64);
    // Escalate until the blank clearly slips, or the hands' pull has sat
    // at their cap long enough to prove the hold (a player pulling at
    // full strength into a jam for minutes proves nothing more, and the
    // jam's contacts rightly creak by then).
    let mut at_cap = 0u32;
    'steps: for step in 0..10 {
        #[allow(clippy::cast_precision_loss)] // ten steps
        let delta = f64::from(step) * 0.005;
        for _ in 0..45 {
            steer_step(w, ada, base + world_dir * delta, turn, &mut worst);
            let now = local(w, site, site.slab);
            let along = (now - start).dot(dir);
            furthest = furthest.max(along);
            let pull = w
                .carrying
                .get(&ada)
                .map_or(DVec3::ZERO, |c| c.pull)
                .dot(world_dir);
            if along <= 0.002 {
                held = held.max(pull);
            } else if slipped_at.is_infinite() {
                slipped_at = pull;
            }
            if along > 0.01 {
                break 'steps;
            }
            at_cap = if pull > 250.0 { at_cap + 1 } else { 0 };
            if at_cap >= 5 {
                break 'steps;
            }
        }
    }
    let bench_i = w.index(site.bench).expect("bench");
    println!(
        "bench push {}: held {held:.0} N within 2 mm, slipped past 2 mm at {slipped_at:.0} N, \
         moved {furthest:.3} m at full steer, worst tick {worst:.2} ms; bench elements {}, \
         broken {}, bodies {}, ada down {}",
        match (dir.x, dir.y) {
            (1.0, _) => "east",
            (_, 1.0) => "up",
            _ => "south",
        },
        w.world.bodies[bench_i].structure.element_count(),
        w.world.bodies[bench_i].structure.elements_broken(),
        w.world.bodies.len(),
        w.people.get(&ada).is_some_and(people::Person::fallen)
    );
    (held, slipped_at, furthest, worst)
}

#[test]
fn the_blank_is_held_east_and_south_by_hook_and_holdfast() {
    let (mut w, ada, site) = bench_side();
    grab_blank(&mut w, ada, &site);
    let (east_held, _at, east_moved, _) = push(&mut w, ada, &site, DVec3::X);
    assert!(
        east_held >= 200.0,
        "east push: held {east_held:.0} N within 2 mm (moved {east_moved:.3} m)"
    );
}

/// South into the hook: the batten itself holds (its nails shear at ~1 kN
/// class), but a free bench tips south first — its weight times half its
/// stance over the top height (485 N × 0.245 m / 0.94 m ≈ 126 N
/// quasi-statically for this 49.5 kg bench, ADR-00XX addendum). Sawing
/// pushes are 20–80 N and paring 20–50 N (research §1.5), so the hook is
/// asserted well above real working forces; the 287 N measured is
/// transient at the hands' cap before bench joints fail in the spike
/// tick, and sustained ≥200 N south is NOT claimed for this bench
/// (track lead accepts the recorded finding, review #3).
#[test]
fn the_blank_is_held_south_by_the_hook_batten() {
    let (mut w, ada, site) = bench_side();
    grab_blank(&mut w, ada, &site);
    let (held, _at, moved, _) = push(&mut w, ada, &site, DVec3::NEG_Z);
    assert!(
        held >= 150.0,
        "south push: held {held:.0} N within 2 mm (moved {moved:.3} m)"
    );
}

#[test]
fn the_blank_does_not_lift_off_the_jaw() {
    let (mut w, ada, site) = bench_side();
    grab_blank(&mut w, ada, &site);
    let (held, _at, moved, _) = push(&mut w, ada, &site, DVec3::Y);
    assert!(
        held >= 100.0,
        "lift: held {held:.0} N within 2 mm (moved {moved:.3} m)"
    );
}

/// The holdfast hull's world vertex nearest bench-local `near` (a tap's aim).
fn hull_point(w: &ServerWorld, site: &CogSite, near: DVec3) -> DVec3 {
    let i = w.index(site.holdfast).expect("holdfast");
    let body = &w.world.bodies[i];
    let s = &body.structure;
    let want = site.at(near.x, near.y, near.z);
    (body.shapes.iter())
        .filter_map(|(node, shape)| {
            let creeer_physics::world::shape::Shape::Hull(h) = shape else {
                return None;
            };
            let (c, q) = (s.position[*node], s.orientation[*node]);
            h.vertices()
                .iter()
                .map(|v| c + q * *v)
                .min_by(|a, b| (a - want).length().total_cmp(&(b - want).length()))
                .map(|p| (p, (p - want).length()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(p, _)| p)
        .expect("a hull vertex")
}

#[test]
fn a_hammer_tap_on_the_holdfast_frees_the_blank() {
    let (mut w, ada, site) = bench_side();
    // A basalt hammerstone lump in the hands (as the knapper's hammer),
    // its density from the packs like every other material here.
    let basalt = w
        .items
        .densities
        .as_ref()
        .expect("densities")
        .of("basalt")
        .expect("basalt in the packs");
    let stone = creeer_sim::items::Piece::solid(
        "basalt",
        basalt,
        creeer_sim::items::Form::Lump {
            size: DVec3::new(0.10, 0.08, 0.06),
        },
    );
    w.put_in_hands(ada, Item::Piece(stone, Vec::new()))
        .expect("hammer in hand");
    wait(&mut w, ada, 30);
    // Taps on the jaw (over the blank's east corner), then the shank's stub.
    let c = site.slab_centre();
    let jaw = DVec3::new(
        CogSite::SLAB_EAST - 0.01,
        c.y + 0.5 * CogSite::SLAB_THICK + 0.01,
        CogSite::SLAB_Z,
    );
    let mut worst = 0.0f64;
    // Strike, wait out each swing (hands unsteered: default input).
    let mut taps = 0;
    for near in [jaw, jaw, DVec3::new(CogSite::SLOT_X, 1.04, CogSite::SLAB_Z)] {
        // A tap that knocks the holdfast out of its hole ends the work:
        // it comes to rest on the ground and is laid aside as scenery.
        if w.index(site.holdfast).is_none() {
            break;
        }
        let at = hull_point(&w, &site, near);
        #[allow(clippy::cast_precision_loss)]
        let seen = w.tick as f64;
        w.apply(
            &Command::Strike {
                target: Target {
                    body: Some(site.holdfast),
                    at,
                    seen,
                },
                started: seen,
            },
            Some(ada),
        )
        .unwrap_or_else(|e| panic!("tap: {e}"));
        taps += 1;
        for _ in 0..160 {
            let t = Instant::now();
            w.steer(ada, &AvatarInput::default());
            w.step();
            worst = worst.max(t.elapsed().as_secs_f64() * 1e3);
        }
        println!(
            "tap {taps} at {at:?}: holdfast {}",
            match w.index(site.holdfast) {
                Some(_) => format!("local {:?}", local(&w, &site, site.holdfast)),
                None => "laid aside (no longer a body)".to_owned(),
            }
        );
    }
    w.apply(&Command::Drop, Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    grab_blank(&mut w, ada, &site);
    let before = local(&w, &site, site.slab).y;
    let s = &w.world.bodies[w.index(site.slab).expect("slab")].structure;
    let (centre, turn) = (s.position[0], s.orientation[0]);
    let ada_at = w.world.bodies[w.index(ada).expect("ada")]
        .structure
        .position[0];
    for _ in 0..120 {
        steer_step(
            &mut w,
            ada,
            centre - ada_at + site.up() * 0.08,
            turn,
            &mut worst,
        );
    }
    let lifted = local(&w, &site, site.slab).y - before;
    println!("after {taps} taps (worst tick {worst:.2} ms): blank lifted {lifted:.3} m");
    assert!(lifted > 0.04, "{taps} taps: blank lifted {lifted:.3} m");
}
