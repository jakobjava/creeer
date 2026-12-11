//! Strike-timing follow-ups (review of ADR-0054): a tree blow told with its wood, a miss
//! where the swing fell, a heavy swing past the cycle.

use super::*;
use crate::world::tests::world;
use creeer_net::message::Target;
use creeer_sim::strike;

/// A blow on a standing tree is told with the member it struck — its wood, the stem about
/// the blow and its radius — so clients sound it on wood, not on the ground (no entity
/// stands for a standing tree).
#[test]
fn a_blow_on_a_standing_tree_is_told_with_its_wood() {
    let mut w = world();
    let ada = w.avatar_of("ada");
    w.apply(&Command::HandTool { tool: 2 }, Some(ada))
        .unwrap();
    let (t, tree) = super::trees_tests::a_tree(&w);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
    super::trees_tests::stand(&mut w, ada, &t, east, tree.radius(0.7) + 0.6);
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::StrikeTree {
            tree: t.id,
            height: 0.7,
            started: now,
        },
        Some(ada),
    )
    .unwrap();
    wait(&mut w, ada, ticks(strike::CYCLE));
    let reports = w.take_reports();
    let report = reports.iter().find(|r| r.by == ada).expect("her blow told");
    assert!(!report.missed && report.on.is_none(), "{report:?}");
    let member = report.member.as_ref().expect("the struck member told");
    let wood = &w.forest().unwrap().species[usize::from(t.species)].wood;
    assert_eq!(&member.material, wood, "struck its own wood");
    assert!(
        (member.radius - tree.radius(0.7)).abs() < 0.02,
        "its radius {} against {}",
        member.radius,
        tree.radius(0.7)
    );
    assert!(
        member.a.distance(report.at) < 1.0 && member.b.distance(report.at) < 1.0,
        "the stem about the blow: {member:?} at {:?}",
        report.at
    );
}

/// A swing whose body is gone before its blow falls misses where it fell — at the aim
/// locked when it began — never at the world's origin.
#[test]
fn a_miss_sounds_at_its_locked_aim_when_its_body_is_gone() {
    let (mut w, ada, id) = axe_and_crate();
    let target = on_crate(&w, ada, id);
    w.apply(
        &Command::Strike {
            target,
            started: now(&w),
        },
        Some(ada),
    )
    .unwrap();
    w.remove_entity(id).expect("the crate gone");
    let due = blow_ticks(&w, ada);
    wait(&mut w, ada, due);
    assert!(w.take_blows().is_empty(), "nothing landed");
    let misses = w.take_misses();
    assert_eq!(misses.len(), 1, "one miss told");
    assert!(
        (misses[0].at - target.at).length() < 0.05,
        "missed where it fell: {:?} against {:?}",
        misses[0].at,
        target.at
    );
    assert!(misses[0].at.length() > 1.0, "not the origin");
}

/// A swing at a lying thing taken during the raise misses where the thing lay, not at
/// the striker.
#[test]
fn a_miss_at_a_lying_thing_taken_during_the_raise_falls_where_it_laid() {
    let mut w = world();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, centre);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let stone = creeer_sim::items::Item::Piece(
        creeer_sim::items::Piece::solid(
            "basalt",
            2900.0,
            creeer_sim::items::Form::Lump {
                size: DVec3::new(0.12, 0.09, 0.07),
            },
        ),
        Vec::new(),
    );
    let id = w.lay(
        stone,
        centre + east * 1.0,
        creeer_math::glam::DQuat::IDENTITY,
    );
    let laid_at = w.items.laid[&id].1;
    let hammer = creeer_sim::items::Item::Piece(
        creeer_sim::items::Piece::solid(
            "basalt",
            2900.0,
            creeer_sim::items::Form::Lump {
                size: DVec3::new(0.10, 0.08, 0.06),
            },
        ),
        Vec::new(),
    );
    let hs = hammer.swinging().unwrap();
    let due = ticks(strike::swing_of(hs.mass, hs.gyration, hs.carry, hs.strike).to_blow());
    w.put_in_hands(ada, hammer).unwrap();
    w.apply(
        &Command::StrikeLoose {
            loose: id,
            started: now(&w),
        },
        Some(ada),
    )
    .unwrap();
    // Taken by another hand while the hammer is raised.
    w.take_lying(id);
    wait(&mut w, ada, due);
    assert!(w.take_blows().is_empty(), "nothing landed");
    let misses = w.take_misses();
    assert_eq!(misses.len(), 1, "one miss told: {misses:?}");
    assert!(
        (misses[0].at - laid_at).length() < 0.2,
        "missed where it lay: {:?} against {laid_at:?}",
        misses[0].at
    );
    assert!(
        (misses[0].at - centre).length() > 0.7,
        "not at the striker: {:?}",
        misses[0].at
    );
}

/// A very heavy held thing (its blow past the 2 s cycle) falls at its own blow time —
/// not clamped inside the cycle — and gates the next swing until its span is through.
#[test]
fn a_very_heavy_held_thing_blows_at_its_own_time_past_the_cycle() {
    let mut w = world();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let rod = creeer_sim::items::Item::Piece(
        creeer_sim::items::Piece::solid(
            "granite",
            2700.0,
            creeer_sim::items::Form::Rod {
                radius: 0.07,
                length: 1.4,
            },
        ),
        Vec::new(),
    );
    w.put_in_hands(ada, rod).unwrap();
    let held = w.carried(ada).expect("in her hands");
    let hs = w.items.bodies[&held].swinging().unwrap();
    let swing = strike::swing_of(hs.mass, hs.gyration, hs.carry, hs.strike);
    assert!(
        swing.to_blow() > strike::CYCLE,
        "a {} kg rod blows at {} s",
        hs.mass,
        swing.to_blow()
    );
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, centre);
    let (_, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = w.ground_under(centre + north * 1.5);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    let ground = Target {
        body: None,
        at,
        seen,
    };
    let strike_it = |w: &mut ServerWorld| {
        #[allow(clippy::cast_precision_loss)]
        let started = w.tick as f64;
        w.apply(
            &Command::Strike {
                target: Target { seen, ..ground },
                started,
            },
            Some(ada),
        )
    };
    strike_it(&mut w).unwrap();
    // Past the cycle: still raising, nothing fallen, and the next swing refused.
    wait(&mut w, ada, ticks(strike::CYCLE) + 10);
    assert!(w.take_blows().is_empty(), "no blow inside the cycle");
    assert!(w.take_misses().is_empty(), "no miss inside the cycle");
    let why = strike_it(&mut w).unwrap_err();
    assert!(why.contains("still swinging"), "{why}");
    // At its own blow time the blow falls (on the ground, dropped or not).
    let mut landed = false;
    for _ in 0..ticks(swing.to_blow()) {
        wait(&mut w, ada, 1);
        landed |= !w.take_blows().is_empty();
        if landed {
            break;
        }
    }
    assert!(landed, "the heavy blow landed at its own time");
}
