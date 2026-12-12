//! A player strikes what they reach with the tool in hand (G1.4e): the blow falls when the
//! swing's own raise and downswing are done, an impulse as the collision of the tool's and the
//! body's effective masses says, one swing a cycle, and a blow that lands on nothing a miss.

use super::strikes::Blow;
use super::tests::world;
use super::*;
use creeer_net::message::Target;
use creeer_sim::strike;

/// A world with ada standing (a second steered) holding the axe, a crate on the ground beside
/// her, her avatar and the crate.
fn axe_and_crate() -> (ServerWorld, EntityId, EntityId) {
    let mut w = world();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, centre);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let ground = w.ground_under(centre + east * 1.3);
    w.apply(&Command::Crate(ground + up * 0.55), None).unwrap();
    let id = *w.ids().last().unwrap();
    w.apply(&Command::HandTool { tool: 2 }, Some(ada)).unwrap();
    wait(&mut w, ada, 60);
    (w, ada, id)
}

fn wait(w: &mut ServerWorld, ada: EntityId, n: u64) {
    for _ in 0..n {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
}

/// The top of the crate's face towards her, as it is now.
fn on_crate(w: &ServerWorld, ada: EntityId, id: EntityId) -> Target {
    let s = &w.world.bodies[w.index(id).unwrap()].structure;
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, centre);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    Target {
        body: Some(id),
        at: s.position[0] + up * 0.5,
        seen,
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn ticks(seconds: f64) -> u64 {
    (seconds / DT).round() as u64
}

/// The swing of the axe in ada's hands (W3-4: a spawned item, swung by the same
/// law from its pieces as a made axe is).
fn axe_swing(w: &ServerWorld, ada: EntityId) -> strike::Swing {
    let held = w
        .carried(ada)
        .and_then(|c| w.items.bodies.get(&c))
        .and_then(creeer_sim::items::Item::swinging)
        .expect("the axe in hand");
    strike::swing_of(held.mass, held.gyration, held.carry, held.strike)
}

/// Ticks until the axe in hand's blow falls: its swing's raise + downswing.
fn blow_ticks(w: &ServerWorld, ada: EntityId) -> u64 {
    ticks(axe_swing(w, ada).to_blow())
}

#[test]
fn an_axe_blow_falls_when_its_raise_and_downswing_are_done_and_moves_the_crate_as_a_collision_does()
{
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
    assert_eq!(w.take_swings_started(), vec![(ada, w.tick)]);
    // Nothing until the blow: the axe's own to_blow ticks (its raise + downswing), not a
    // fixed second.
    let due = blow_ticks(&w, ada);
    assert!(
        due < ticks(strike::CYCLE) / 2,
        "the axe blows well inside a second: {due}"
    );
    wait(&mut w, ada, due - 1);
    assert!(w.take_blows().is_empty());
    let i = w.index(id).unwrap();
    let before = w.world.bodies[i].structure.velocity[0];
    wait(&mut w, ada, 1);
    let blows: Vec<Blow> = w.take_blows();
    assert_eq!(blows.len(), 1, "one blow");
    let blow = &blows[0];
    assert_eq!(
        (blow.by, blow.on, blow.member.is_none()),
        (ada, Some(id), true)
    );
    // The impulse: the axe (17 m/s, 1.45 kg at its edge) on the 200 kg crate.
    let swing = axe_swing(&w, ada);
    let way = blow.impulse.normalize();
    let crate_mass = w.world.effective_mass(i, 0, blow.at, way);
    let restitution = w.world.bodies[i].restitution;
    let want = strike::impulse(swing.speed, swing.mass, crate_mass, restitution);
    assert!((blow.impulse.length() - want).abs() < 1e-9);
    // Down on its top: the head's way is downward there.
    let up = blow.at.normalize();
    assert!(way.dot(up) < -0.5, "the blow's way {way}");
    // Its momentum changed by the impulse (the blow falls after the step).
    let after = w.world.bodies[i].structure.velocity[0];
    let change = (after - before) * 200.0;
    assert!(
        (change - blow.impulse).length() < 1e-6 * want,
        "{change} against {}",
        blow.impulse
    );
    println!(
        "axe on a crate: {:.1} N·s, {:.0} J",
        blow.impulse.length(),
        blow.energy
    );
}

#[test]
fn one_swing_a_cycle_and_only_with_a_tool_in_hand_standing() {
    let (mut w, ada, id) = axe_and_crate();
    let target = |w: &ServerWorld| on_crate(w, ada, id);
    w.apply(
        &Command::Strike {
            target: target(&w),
            started: now(&w),
        },
        Some(ada),
    )
    .unwrap();
    wait(&mut w, ada, 10);
    let why = w
        .apply(
            &Command::Strike {
                target: target(&w),
                started: now(&w),
            },
            Some(ada),
        )
        .unwrap_err();
    assert!(why.contains("still swinging"), "{why}");
    wait(&mut w, ada, ticks(strike::CYCLE));
    w.apply(
        &Command::Strike {
            target: target(&w),
            started: now(&w),
        },
        Some(ada),
    )
    .unwrap();
    // Empty-handed: none.
    wait(&mut w, ada, ticks(strike::CYCLE));
    w.apply(&Command::Drop, Some(ada)).unwrap();
    let why = w
        .apply(
            &Command::Strike {
                target: target(&w),
                started: now(&w),
            },
            Some(ada),
        )
        .unwrap_err();
    assert!(why.contains("nothing in hand"), "{why}");
    // Not a player's.
    assert!(
        w.apply(
            &Command::Strike {
                target: target(&w),
                started: now(&w)
            },
            None
        )
        .is_err()
    );
}

#[test]
fn a_blow_on_the_ground_keeps_its_energy_for_digging() {
    let (mut w, ada, _) = axe_and_crate();
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, centre);
    let (_, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = w.ground_under(centre + north * 1.5);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    let target = Target {
        body: None,
        at,
        seen,
    };
    w.apply(
        &Command::Strike {
            target,
            started: now(&w),
        },
        Some(ada),
    )
    .unwrap();
    let due = blow_ticks(&w, ada);
    wait(&mut w, ada, due);
    let blows = w.take_blows();
    assert_eq!(blows.len(), 1);
    assert_eq!((blows[0].on, blows[0].impulse), (None, DVec3::ZERO));
    let energy = axe_swing(&w, ada).energy;
    assert!((blows[0].energy - energy).abs() < 1e-9 && energy > 200.0);
}

#[test]
fn a_crate_gone_out_of_reach_before_the_blow_is_missed_and_told() {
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
    // Carried off 5 m along the ground while the axe is raised.
    let i = w.index(id).unwrap();
    let up = w.world.bodies[i].structure.position[0].normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = w.world.bodies[i].structure.position[0] + east * 5.0;
    w.world.bodies[i].structure.position[0] = w.ground_under(at) + up * 0.55;
    let due = blow_ticks(&w, ada);
    wait(&mut w, ada, due);
    assert!(w.take_blows().is_empty(), "nothing landed");
    // The miss is not silent: it is recorded where the swing fell, at the crate as it moved.
    let misses = w.take_misses();
    assert_eq!(misses.len(), 1, "one miss told");
    assert_eq!(misses[0].by, ada);
    assert!(
        (misses[0].at - target.at).length() > 4.0,
        "swung at the crate where it had gone: {:?} against {:?}",
        misses[0].at,
        target.at
    );
}

/// The world's tick now, as a strike gives it.
#[allow(clippy::cast_precision_loss)]
fn now(w: &ServerWorld) -> f64 {
    w.tick as f64
}

#[test]
fn a_swing_begins_at_the_players_own_tick_but_never_before_now() {
    let (mut w, ada, id) = axe_and_crate();
    // Begun three ticks ahead (her inputs waiting here): its blow falls three ticks later.
    let target = on_crate(&w, ada, id);
    let ahead = Command::Strike {
        target,
        started: now(&w) + 3.0,
    };
    w.apply(&ahead, Some(ada)).unwrap();
    assert_eq!(w.take_swings_started(), vec![(ada, w.tick + 3)]);
    let due = blow_ticks(&w, ada);
    wait(&mut w, ada, due + 2);
    assert!(w.take_blows().is_empty());
    wait(&mut w, ada, 1);
    assert_eq!(w.take_blows().len(), 1);
    // Claimed in the past (to skip the raise): begun now. Far ahead: the buffer's most.
    wait(&mut w, ada, ticks(strike::CYCLE));
    let target = on_crate(&w, ada, id);
    let past = Command::Strike {
        target,
        started: now(&w) - 50.0,
    };
    w.apply(&past, Some(ada)).unwrap();
    assert_eq!(w.take_swings_started(), vec![(ada, w.tick)]);
    wait(&mut w, ada, ticks(strike::CYCLE));
    let target = on_crate(&w, ada, id);
    let far = Command::Strike {
        target,
        started: now(&w) + 500.0,
    };
    w.apply(&far, Some(ada)).unwrap();
    let most = u64::try_from(creeer_net::predict::MOST_BUFFER).unwrap();
    assert_eq!(w.take_swings_started(), vec![(ada, w.tick + most)]);
}

/// No server note totals work as a percentage or weighs an outcome in exact numbers
/// (LAWS 8, ADR-0053's server list): the "% through" strings are gone from the work
/// sources themselves (grep), and notching a standing tree tells its striker no
/// percentage and no grams — the notch deepening is the feedback.
#[test]
fn no_note_totals_work_or_weighs_an_outcome() {
    for src in [
        include_str!("contact_work.rs"),
        include_str!("felling.rs"),
        include_str!("unbuilding.rs"),
    ] {
        assert!(
            !src.contains("% through"),
            "a % through note remains:\n{src:.200}"
        );
        assert!(!src.contains("g strip"), "a weighed strip remains");
    }
    let mut w = world();
    let ada = w.avatar_of("ada");
    w.apply(&Command::HandTool { tool: 2 }, Some(ada)).unwrap();
    let (t, tree) = super::trees_tests::a_tree(&w);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
    super::trees_tests::stand(&mut w, ada, &t, east, tree.radius(0.7) + 0.6);
    let mut notes = Vec::new();
    for _ in 0..3 {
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
        let cycle = ticks(strike::CYCLE);
        wait(&mut w, ada, cycle);
        notes.extend(w.take_notes().into_iter().map(|(_, n)| n));
    }
    assert!(w.trees.cuts.contains_key(&t.id), "the blows bit: {notes:?}");
    for note in &notes {
        assert!(!note.contains("% through"), "noted a percentage: {note}");
        assert!(!note.contains("g strip"), "weighed an outcome: {note}");
    }
    println!("notch notes: {notes:?}");
}

#[path = "strike_followup_tests.rs"]
mod followups;
