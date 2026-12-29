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
                lays: false,
            }),
            facing: DVec3::ZERO,
            ..AvatarInput::default()
        },
    );
    w.step();
    *worst = worst.max(t.elapsed().as_secs_f64() * 1e3);
}

/// Push the held blank along bench-local `dir`, escalating 0 to 50 mm;
/// returns pull held within 2 mm and pull at slip past 2 mm.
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
    // Escalate until the blank slips or the hands sit at cap (minutes of
    // full-strength pulling into a jam prove nothing more).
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

/// East into the jam (round-2 bar, ANSWERS 11:38(a)): the old ≥200 N held
/// within 2 mm encoded the invented 2.1 MPa bearing with jam-before-settle
/// preload; at stated 2.5 MPa settle-first the wedge rotates out past
/// ~2 mm (measured slip 49 N), so the bar is slip force ≥40 N.
#[test]
fn the_blank_is_held_east_and_south_by_hook_and_holdfast() {
    let (mut w, ada, site) = bench_side();
    grab_blank(&mut w, ada, &site);
    let (east_held, slipped_at, east_moved, _) = push(&mut w, ada, &site, DVec3::X);
    assert!(
        slipped_at >= 40.0,
        "east push: slipped past 2 mm at {slipped_at:.0} N (held {east_held:.0} N within 2 mm, moved {east_moved:.3} m)"
    );
}

/// South into the hook (round-2 bar): old ≥150 N encoded the same
/// invented 2.1 MPa bearing with jam-before-settle preload; settle-first
/// at stated 2.5 MPa measures held force 92 N within 2 mm (nails ~1 kN).
#[test]
fn the_blank_is_held_south_by_the_hook_batten() {
    let (mut w, ada, site) = bench_side();
    grab_blank(&mut w, ada, &site);
    let (held, _at, moved, _) = push(&mut w, ada, &site, DVec3::NEG_Z);
    assert!(
        held >= 75.0,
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

/// Pushed evenly, 0.15 mm more a tick, it holds a steady 30 N each way before it has gone 2 mm
/// (measured 37 to 42 up and east, 34 south; a stop that did not press on it: 22 to 33, ADR-0153).
#[test]
fn the_blank_is_held_against_an_even_push() {
    for dir in [DVec3::Y, DVec3::X, DVec3::NEG_Z] {
        let (mut w, ada, site) = bench_side();
        grab_blank(&mut w, ada, &site);
        let s = &w.world.bodies[w.index(site.slab).expect("slab")].structure;
        let (centre, turn, start) = (s.position[0], s.orientation[0], local(&w, &site, site.slab));
        let feet = w.world.bodies[w.index(ada).expect("ada")]
            .structure
            .position[0];
        let way = site.east * dir.x + site.up() * dir.y + site.north * dir.z;
        let (mut held, mut worst) = (0.0f64, 0.0);
        for k in 0..240 {
            let offset = centre - feet + way * (f64::from(k) * 1.5e-4);
            steer_step(&mut w, ada, offset, turn, &mut worst);
            if (local(&w, &site, site.slab) - start).dot(dir) > 0.002 {
                break;
            }
            held = held.max(w.carrying.get(&ada).map_or(0.0, |c| c.pull.dot(way)));
        }
        println!("even push {dir:?}: held {held:.0} N");
        assert!(held >= 30.0, "even push {dir:?}: held {held:.0} N");
    }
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
    let (mut w, ada, mut site) = bench_side();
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
        // A tap that knocks the holdfast out ends the work (it rests on the
        // ground, laid aside as scenery); one laid while it slept through
        // staging is re-jammed, so every listed tap lands on a jam (T05a).
        if w.index(site.holdfast).is_none() {
            site.holdfast = crate::play::cog::jam_holdfast(&mut w, &site);
            wait(&mut w, ada, 30);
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

#[test]
fn a_holdfast_is_forged_from_steel_bars_and_the_blank_is_kit_spruce() {
    let (w, _ada, _site) = bench_side();
    let densities = w.items.densities.as_ref().expect("densities");
    let rho = densities.of("steel_hardened").expect("steel");
    let rod = |r: f64, l: f64| {
        creeer_sim::items::Piece::solid(
            "steel_hardened",
            rho,
            creeer_sim::items::Form::Rod {
                radius: r,
                length: l,
            },
        )
    };
    let shear = densities.strength("steel_hardened").expect("strength") * 0.577;
    let made = creeer_sim::making::hook_bar(
        rod(0.0095, 0.225),
        rod(0.0095, 0.14),
        rod(0.008, 0.035),
        shear,
    )
    .expect("bent bars");
    let expected: f64 = [rod(0.0095, 0.225), rod(0.0095, 0.14), rod(0.008, 0.035)]
        .iter()
        .map(creeer_sim::items::Piece::mass)
        .sum();
    assert!(
        (made.mass() - expected).abs() < 1e-9,
        "forged bars weigh {} kg, their bars {expected}",
        made.mass()
    );
    assert_eq!(made.parts.len(), 3, "shank, jaw and tip");
    assert!(made.hold > 10_000.0, "the bend holds {:.0} N", made.hold);
    // The kit's gear blank and holdfast bars, made as a player is handed them.
    let kit = creeer_sim::items::kit::kit(&w.data).expect("kit");
    let named = |n: &str| {
        densities
            .make(kit.iter().find(|k| k.name == n).expect(n))
            .expect(n)
    };
    let Item::Piece(blank, _) = named("gear blank") else {
        panic!("gear blank is a piece");
    };
    assert_eq!(blank.material, "spruce_c24");
    assert_eq!(
        blank.form,
        creeer_sim::items::Form::Block {
            size: DVec3::new(0.35, 0.04, 0.35)
        }
    );
    let rho_wood = densities.of("spruce_c24").expect("spruce");
    assert!((blank.mass() - 0.35 * 0.35 * 0.04 * rho_wood).abs() < 1e-9);
    // The bars' actual forms, against the spec's sizes (kit.ron), each
    // entry read fresh — never from the entry itself.
    for (name, radius, length) in [
        ("holdfast shank", 0.0095, 0.225),
        ("holdfast jaw", 0.0095, 0.14),
        ("holdfast tip", 0.008, 0.035),
    ] {
        let Item::Piece(p, _) = named(name) else {
            panic!("{name} is a piece");
        };
        assert_eq!(p.material, "steel_hardened", "{name}");
        assert_eq!(
            p.form,
            creeer_sim::items::Form::Rod { radius, length },
            "{name}"
        );
    }
}
