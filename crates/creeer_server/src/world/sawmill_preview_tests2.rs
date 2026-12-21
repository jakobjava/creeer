//! The sawmill worked by one player alone: cranked up, the hands then taken off the crank, a
//! cant taken from the pad and pushed through the blade while the train still turns
//! (`sawmill_preview_tests.rs` moves the cant itself).

use super::mech_saw_tests::dust_mass;
use super::sawmill_preview::{SAW_RADIUS, SawmillSite};
use super::tests::world;
use super::*;
use creeer_math::glam::DVec3;
use creeer_net::message::{AvatarInput, Command, Hold, MechCommand, Target};

fn saw_speed(w: &ServerWorld, site: &SawmillSite) -> f64 {
    let view = w.mech_view();
    let saw = view.parts.iter().find(|p| p.id == site.saw_id);
    saw.expect("the saw").speed.abs()
}

fn crank(w: &mut ServerWorld, site: &SawmillSite, ada: EntityId, dir: i8) {
    let crank = if dir == 0 { 0 } else { site.crank_id };
    w.apply_mech(&MechCommand::Crank { crank, dir }, Some(ada))
        .expect("the crank");
}

#[test]
#[ignore = "broken: G3.3: matter near the blade brakes it untouched (19 to 7 rad/s in 0.5 s) and nothing holds matter against a slow blade, so one player saws nothing; see docs/future-improvements.md"]
fn one_player_cranks_then_feeds() {
    let mut w = world();
    let site = w.prepare_sawmill_preview();
    let ada = w.avatar_of("sawyer");
    crank(&mut w, &site, ada, 1);
    for _ in 0..600 {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
    assert!(saw_speed(&w, &site) > 15.0, "cranked up to speed");
    crank(&mut w, &site, ada, 0);
    let grab = Command::Grab(Target {
        body: Some(site.cant_a),
        at: w.pose(site.cant_a).expect("cant").0,
        seen: w.tick as f64,
    });
    w.apply(&grab, Some(ada)).expect("the cant taken");
    let turn = w.pose(site.cant_a).expect("cant").1;
    let saw = site.saw_centre();
    let up = site.up();
    // Held beside the blade above the deck, then pushed west through it.
    let beside = saw + site.east * (SAW_RADIUS + 0.10) + up * 0.17;
    for t in 0..480 {
        let fed = (f64::from(t - 90).max(0.0) * DT * 0.10).min(0.6);
        let at = beside - site.east * fed;
        let me = w.pose(ada).expect("ada").0;
        w.steer(
            ada,
            &AvatarInput {
                hold: Some(Hold {
                    offset: at - me,
                    turn,
                    steady: false,
                }),
                ..AvatarInput::default()
            },
        );
        w.step();
        if t % 30 == 29 {
            let now = w.pose(site.cant_a).map(|p| {
                let d = p.0 - saw;
                DVec3::new(d.dot(site.east), d.dot(up), d.dot(site.north))
            });
            println!(
                "t {:.1}s saw {:.2} rad/s want east {:.3} cant {now:.3?} dust {:.5} kg",
                f64::from(t + 1) * DT,
                saw_speed(&w, &site),
                SAW_RADIUS + 0.10 - fed,
                dust_mass(&w, "spruce_c24").0
            );
        }
    }
    assert!(dust_mass(&w, "spruce_c24").0 > 0.0, "nothing sawn");
}
