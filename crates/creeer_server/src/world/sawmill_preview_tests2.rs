//! The sawmill worked by one player alone, by what a player can do only (ADR-0126): a cant is
//! taken from the pad, laid on the bed above the blade and let go, and then the crank is
//! turned with both hands free. Nothing here moves a body or a part itself.

use super::mech_saw_tests::{dust_mass, solids_mass};
use super::sawmill_preview::SawmillSite;
use super::tests::world;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{AvatarInput, Command, Hold, MechCommand, Target};
use std::time::{Duration, Instant};

fn saw_speed(w: &ServerWorld, site: &SawmillSite) -> f64 {
    let view = w.mech_view();
    let saw = view.parts.iter().find(|p| p.id == site.saw_id);
    saw.expect("the saw").speed.abs()
}

fn crank(w: &mut ServerWorld, site: &SawmillSite, ada: EntityId, dir: i8) {
    let crank = if dir == 0 { 0 } else { site.crank_id };
    let command = Command::Mech(MechCommand::Crank { crank, dir });
    w.apply(&command, Some(ada)).expect("the crank");
}

/// One tick, the hands meaning what they hold at `hold` (none: nothing held).
fn tick(w: &mut ServerWorld, ada: EntityId, hold: Option<(DVec3, DQuat)>) -> Duration {
    let me = w.pose(ada).expect("ada").0;
    let hold = hold.map(|(at, turn)| Hold {
        offset: at - me,
        turn,
        steady: false,
        lays: false,
    });
    let input = AvatarInput {
        hold,
        ..AvatarInput::default()
    };
    w.steer(ada, &input);
    let start = Instant::now();
    w.step();
    start.elapsed()
}

/// Takes `cant` from the pad and lets it go `above` the bed (m), turned as `turn` (none: as it
/// lay on the pad).
fn lay_on_bed(w: &mut ServerWorld, site: &SawmillSite, ada: EntityId, cant: EntityId, lie: bool) {
    let (from, flat) = w.pose(cant).expect("cant");
    let grab = Command::Grab(Target {
        body: Some(cant),
        at: from,
        seen: w.tick as f64,
    });
    w.apply(&grab, Some(ada)).expect("the cant taken");
    let (over, square) = site.on_bed(0.30, 0.20, 0.0);
    let (on, _) = site.on_bed(0.30, if lie { 0.045 } else { 0.09 }, 0.0);
    let turn = if lie { square } else { flat };
    let lifted = from + site.up() * 1.3;
    // Up, across to over the bed, and down on it: a second or so each.
    for (a, b, ticks) in [(from, lifted, 90), (lifted, over, 90), (over, on, 60)] {
        for t in 0..ticks {
            let part = f64::from(t + 1) / f64::from(ticks);
            tick(w, ada, Some((a.lerp(b, part), turn)));
        }
    }
    for _ in 0..30 {
        tick(w, ada, Some((on, turn)));
    }
    w.apply(&Command::Drop, Some(ada)).expect("let go");
}

/// Cranks until `cant` is in two: `(seconds, blade speed as it cuts, worst tick)`.
fn saw_through(w: &mut ServerWorld, site: &SawmillSite, ada: EntityId) -> (f64, f64, Duration) {
    let pieces = w.solids.bodies.len();
    crank(w, site, ada, 1);
    let (mut speed, mut worst) = (0.0, Duration::ZERO);
    for t in 1..=9000_u32 {
        worst = worst.max(tick(w, ada, None));
        speed += saw_speed(w, site);
        if w.solids.bodies.len() > pieces {
            crank(w, site, ada, 0);
            return (f64::from(t) * DT, speed / f64::from(t), worst);
        }
    }
    panic!("not sawn through in 150 s");
}

/// The whole of it, one player alone; the worst tick of the sawing.
fn alone_at_the_saw(lie: bool) -> Duration {
    let mut w = world();
    let site = w.prepare_sawmill_preview();
    let ada = w.avatar_of("sawyer");
    let mass = solids_mass(&w);
    for _ in 0..30 {
        tick(&mut w, ada, None);
    }
    lay_on_bed(&mut w, &site, ada, site.cant_a, lie);
    for _ in 0..180 {
        tick(&mut w, ada, None);
    }
    // The still blade holds it: it lies on the bed, whole, and stays there.
    let (at, _) = w.pose(site.cant_a).expect("cant");
    for _ in 0..120 {
        tick(&mut w, ada, None);
    }
    let (still, _) = w.pose(site.cant_a).expect("cant");
    let height = (still - site.ground).dot(site.up());
    assert!(
        (still - at).length() < 2e-3 && height > 0.9,
        "the still blade holds the cant on the bed: {height:.3} m up, moved {:.4} m",
        (still - at).length()
    );
    assert_eq!(dust_mass(&w, "spruce_c24").0, 0.0, "nothing cut yet");
    let (seconds, speed, worst) = saw_through(&mut w, &site, ada);
    let (dust, heaps) = dust_mass(&w, "spruce_c24");
    println!("sawn in {seconds:.1} s at {speed:.1} rad/s, dust {dust:.4} kg, worst {worst:?}");
    // Both halves stay on the bed, by the stops, where the player can take them.
    for _ in 0..180 {
        tick(&mut w, ada, None);
    }
    let mut halves = 0;
    for (&id, s) in &w.solids.bodies {
        let mine = s.material == "spruce_c24" && !site.frame_parts.contains(&id);
        let (at, _) = w.pose(id).expect("a body");
        let from_blade = (at - site.saw_centre()).length();
        if mine && id != site.cant_b && from_blade < 0.5 {
            println!(
                "a half of {:.2} kg, {from_blade:.2} m from the shaft",
                s.mass_properties().0
            );
            halves += 1;
        }
    }
    assert_eq!(halves, 2, "the two halves lie on the bed");
    assert!(speed > 8.0, "the blade kept turning: {speed:.1} rad/s");
    assert_eq!(heaps, 1);
    // Every joule is the hands': 180 W at the very most (`CRANK_PEAK_POWER`), and the kerf
    // takes the law's specific energy for its volume, no less.
    let (rho, law) = {
        let d = w.items.densities.as_ref().expect("packs");
        let of = d.of("spruce_c24").expect("density");
        (of, d.law("spruce_c24").expect("law"))
    };
    let needed = dust / rho * law.u_saw;
    assert!(
        needed < 180.0 * seconds,
        "{needed:.0} J of kerf in {seconds:.1} s of cranking"
    );
    let after = solids_mass(&w) + dust;
    assert!(
        (after - mass).abs() < 2e-3 * mass,
        "mass: {mass:.4} kg, now {after:.4} kg"
    );
    worst
}

/// (Its name has the gate run it alone, as every wall-clock test: `xtask/src/gate.rs`.)
#[test]
fn tick_budget_worst_tick_of_a_cant_sawn_by_one_player() {
    let worst = alone_at_the_saw(true);
    assert!(worst < Duration::from_millis(5), "worst tick {worst:?}");
}

#[test]
fn one_player_lays_a_cant_on_the_bed_and_saws_it_by_the_crank() {
    alone_at_the_saw(true);
}

/// Not so any more, and passing before was luck (2026-12-23): the cant balances on the teeth, its
/// weight above them, and a millimetre off the middle swings it round until it binds.
#[test]
#[ignore = "needs a carriage that holds the timber on both sides of the blade (ADR-0126, Limits)"]
fn a_cant_let_go_level_above_the_bed_is_sawn_too() {
    // Not turned to the slope first: it settles on the bed by itself.
    alone_at_the_saw(false);
}

#[test]
fn matter_beside_the_blade_does_not_slow_it() {
    // The cant held by the player a hand's breadth beside the turning blade: a train left to
    // itself runs down as fast as with nothing there.
    let run = |held: bool| {
        let mut w = world();
        let site = w.prepare_sawmill_preview();
        let ada = w.avatar_of("sawyer");
        crank(&mut w, &site, ada, 1);
        for _ in 0..600 {
            tick(&mut w, ada, None);
        }
        assert!(saw_speed(&w, &site) > 15.0, "cranked up to speed");
        crank(&mut w, &site, ada, 0);
        let mut hold = None;
        if held {
            let (at, turn) = w.pose(site.cant_a).expect("cant");
            let grab = Command::Grab(Target {
                body: Some(site.cant_a),
                at,
                seen: w.tick as f64,
            });
            w.apply(&grab, Some(ada)).expect("the cant taken");
            hold = Some((site.at(0.95, 1.0, 0.08), turn));
        }
        for _ in 0..60 {
            tick(&mut w, ada, hold);
        }
        saw_speed(&w, &site)
    };
    let (with, without) = (run(true), run(false));
    assert!(
        (with - without).abs() < 1e-9,
        "{with} rad/s beside the cant, {without} rad/s alone"
    );
}
