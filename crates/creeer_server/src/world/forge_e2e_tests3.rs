//! Lighting the hearth as a player does it: the chert laid down once beside the tinder, and
//! only struck from then on (`forge_e2e_tests.rs` holds it in place between the blows).

use super::tests2::{frame_quat, set_pose, settle_player, staged_forge};
use super::*;
use creeer_net::message::{AvatarInput, Command, Target};

/// Strikes the chert laid at pad-local `spot` until the tinder catches: the blows it took, or
/// what each did.
fn blows_to_light(spot: DVec3, nearer: f64) -> Result<usize, String> {
    let (mut w, site, ada) = staged_forge();
    let q = frame_quat(site.east, site.up(), site.north);
    set_pose(
        &mut w,
        site.flint_cobble,
        site.at(spot.x, spot.y, spot.z),
        q,
    );
    // (`nearer` to it than the scene puts her.)
    let at = w.pose(ada).expect("ada").0;
    let way = (site.at(spot.x, spot.y, spot.z) - at).reject_from(site.up());
    let turn = w.pose(ada).expect("ada").1;
    set_pose(&mut w, ada, at + way.normalize() * nearer, turn);
    settle_player(&mut w, ada, 60);
    let aim = |w: &ServerWorld, id: EntityId| {
        w.pose(id).map(|(at, _)| Target {
            body: Some(id),
            at,
            seen: w.tick as f64,
        })
    };
    let grab = Command::Grab(aim(&w, site.striker).expect("a striker"));
    w.apply(&grab, Some(ada)).expect("the striker taken");
    let laid = w.pose(site.flint_cobble).expect("chert").0;
    let mut told = Vec::new();
    for blow in 1..=6 {
        let mut refused = String::new();
        for _ in 0..180 {
            let Some(target) = aim(&w, site.flint_cobble) else {
                told.push("the chert is laid as scenery".to_owned());
                return Err(told.join("\n"));
            };
            let started = w.tick as f64;
            match w.apply(&Command::Strike { target, started }, Some(ada)) {
                Ok(()) => {
                    refused.clear();
                    break;
                }
                Err(e) => refused = e,
            }
            w.steer(ada, &AvatarInput::default());
            w.step();
        }
        for _ in 0..90 {
            w.steer(ada, &AvatarInput::default());
            w.step();
        }
        let ember = w.embers.get(&site.tinder).copied();
        let moved = w.pose(site.flint_cobble).map(|(at, _)| {
            let d = at - laid;
            DVec3::new(d.dot(site.east), d.dot(site.up()), d.dot(site.north))
        });
        told.push(format!(
            "blow {blow}: refused {refused:?}, moved {moved:.3?}, sparks {}, ember {:?}",
            w.take_sparks().len(),
            ember.map(|e| (e.spot_j, e.caught))
        ));
        if ember.is_some_and(|e| e.caught) {
            println!("{}", told.join("\n"));
            return Ok(blow);
        }
    }
    Err(told.join("\n"))
}

#[test]
fn chert_braced_against_the_back_wall_lights_the_tinder() {
    // On the tinder's far edge, the hearth's back wall behind it. (Before the free hand held it
    // down, ADR-0128, the first blow knocked it 0.4 m away in the open.)
    let blows = blows_to_light(DVec3::new(0.2, 0.07, 0.262), 0.0);
    assert!(blows.is_ok(), "never caught:\n{}", blows.unwrap_err());
}

#[test]
fn chert_held_beside_the_tinder_lights_it() {
    // In the open, nothing behind it, struck from near enough to lay a hand on it: the free hand
    // holds it there (ADR-0128, decision 7).
    let blows = blows_to_light(DVec3::new(0.2, 0.07, 0.10), 0.3);
    println!("open: {blows:?}");
    assert!(blows.is_ok(), "never caught:\n{}", blows.unwrap_err());
}
