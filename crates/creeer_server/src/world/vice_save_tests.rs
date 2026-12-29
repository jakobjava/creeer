//! What a vice holds survives saving and loading (ADR-0149 addendum): the vice is in the save
//! with its bench, its mouth, its measures, its parts, how far open it is, how far it is wound
//! to what it holds, and what it holds and how; after loading it still grips what it held at the
//! same place, a cut goes on in it, it comes out by the ordinary commands and the vice opens,
//! and put back it is gripped again.

use super::*;
use crate::play::one_board::{BLANK, BoardSite, VICE_AT, blank_world};
use crate::play::scenes::terrain;
use crate::world::bench_cost_tests::{timed, within_budget};
use crate::world::trees_tests::{put, wait};
use creeer_building::bench::TOP_HEIGHT;
use creeer_math::det;
use creeer_math::glam::DMat3;
use creeer_net::message::{Stroke, Target};

/// The blank stood in the open vice, its middle `up` over the bench's top, a little askew.
fn stood(up: f64) -> (ServerWorld, BoardSite) {
    let (mut w, site) = blank_world(terrain());
    let cog = &site.cog;
    let at = cog.at(VICE_AT + 0.02, TOP_HEIGHT + up, -0.28 - 0.025);
    let turn = DQuat::from_mat3(&DMat3::from_cols(cog.east, -cog.north, cog.up()));
    let askew = DQuat::from_axis_angle(cog.up(), 0.1);
    w.stand_at(site.board, Frame64::new(at, (askew * turn).normalize()));
    w.vice_takes(site.board);
    (w, site)
}

/// The blank sawn into once, Ada before it with the saw in hand.
fn sawyer() -> (ServerWorld, BoardSite, EntityId) {
    let (mut w, site) = stood(0.0);
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(site.cog.at(VICE_AT, 0.0, -0.85));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 30);
    let i = w.index(site.tools[0]).expect("the saw");
    let on = w.world.bodies[i].structure.position[0];
    w.take_hold(ada, (i, 0), on).expect("takes the saw");
    wait(&mut w, ada, 60);
    (w, site, ada)
}

fn saws(
    (w, site, ada): &mut (ServerWorld, BoardSite, EntityId),
    (x, leant): (f64, f64),
    ticks: u32,
) -> Result<(), String> {
    let (s, c) = det::sin_cos(leant);
    let cog = site.cog.clone();
    let mut said = Ok(());
    for _ in 0..ticks {
        #[allow(clippy::cast_precision_loss)]
        let seen = w.tick as f64;
        let told = w.stroke(
            *ada,
            &Stroke {
                target: Target {
                    body: Some(site.board),
                    at: cog.at(
                        VICE_AT + x,
                        TOP_HEIGHT + 0.5 * BLANK.x,
                        -0.28 - 0.5 * BLANK.y,
                    ),
                    seen,
                },
                into: cog.east * s - cog.up() * c,
                along: cog.north,
                travel: 0.015,
                swept: DVec3::ZERO,
                narrow: false,
            },
        );
        wait(w, *ada, 1);
        if told.is_err() {
            said = told;
            break;
        }
    }
    said
}

/// Ada before the bench with the saw in hand (a world just loaded has no hands yet).
fn armed(w: &mut ServerWorld, site: &BoardSite) -> EntityId {
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(site.cog.at(VICE_AT, 0.0, -0.85));
    put(w, ada, feet);
    wait(w, ada, 30);
    let i = w.index(site.tools[0]).expect("the saw");
    let on = w.world.bodies[i].structure.position[0];
    w.take_hold(ada, (i, 0), on).expect("takes the saw");
    wait(w, ada, 60);
    ada
}

/// The blank in the vice, sawn once, is saved and loaded: the vice still holds it at the same
/// place within 0.01 mm, and a saw cut goes on in it.
#[test]
fn a_blank_sawn_once_survives_save_and_load_and_cut_goes_on() {
    let mut all = sawyer();
    saws(&mut all, (0.0, 0.0), 60).expect("cuts");
    let cuts = all.0.take_cut_notes().len();
    assert!(cuts > 0, "{cuts} cuts");
    let (w, site, _) = &all;
    let before = w.pose_of(site.board).expect("there");
    let bytes = w.to_save().to_bytes();
    let loaded = ServerWorld::from_save(
        w.data.clone(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("the save reads"),
        terrain(),
    );
    assert!(loaded.in_vice(site.board), "the vice still holds it");
    let after = loaded.pose_of(site.board).expect("there");
    let off = (after.position - before.position).length();
    assert!(off < 1e-5, "it stands {off} m off");
    let mut all = (loaded, site.clone(), EntityId(u32::MAX));
    let ada = armed(&mut all.0, &all.1);
    all.2 = ada;
    wait(&mut all.0, ada, 60);
    let after = all.0.pose_of(site.board).expect("there");
    let off = (after.position - before.position).length();
    assert!(off < 1e-4, "it moved {off} m");
    assert!(all.0.in_vice(site.board));
    let more = all.0.take_cut_notes().len();
    saws(&mut all, (0.0, 0.0), 60).expect("cuts on");
    assert!(all.0.take_cut_notes().len() > more, "no cut went on");
    assert!(all.0.in_vice(site.board));
}

/// After loading, what the vice held comes out by the ordinary commands and the vice opens;
/// put back between the jaws it is gripped again.
#[test]
fn after_load_it_comes_out_by_the_hands_and_goes_back_gripped() {
    let (mut w0, site0) = stood(0.0);
    for _ in 0..90 {
        w0.step();
    }
    let bytes = w0.to_save().to_bytes();
    let loaded = ServerWorld::from_save(
        w0.data.clone(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("the save reads"),
        terrain(),
    );
    let site = site0.clone();
    let mut w = loaded;
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(site.cog.at(VICE_AT, 0.0, -0.85));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 30);
    assert!(w.in_vice(site.board));
    let i = w.index(site.board).expect("there");
    let at = w.world.bodies[i].structure.position[0];
    w.take_hold(ada, (i, 0), at).expect("takes it out");
    assert!(!w.in_vice(site.board), "still in the vice");
    for _ in 0..600 {
        wait(&mut w, ada, 1);
        if (w.vices[0].open - w.vices[0].measures.opens).abs() < 1e-9 {
            break;
        }
    }
    assert!(
        (w.vices[0].open - w.vices[0].measures.opens).abs() < 1e-9,
        "the vice did not open"
    );
    assert!(!w.in_vice(site.board));
    // Put back between the jaws: gripped again, the jaw wound to it.
    let cog = site.cog.clone();
    let up = cog.up();
    let at = cog.at(VICE_AT + 0.02, TOP_HEIGHT, -0.28 - 0.025);
    let turn = DQuat::from_mat3(&DMat3::from_cols(cog.east, -cog.north, up));
    let askew = DQuat::from_axis_angle(up, 0.1);
    w.stand_at(site.board, Frame64::new(at, (askew * turn).normalize()));
    w.vice_takes(site.board);
    assert!(w.in_vice(site.board), "not gripped again");
    for _ in 0..120 {
        wait(&mut w, ada, 1);
    }
    assert!(w.in_vice(site.board));
    assert_eq!(w.vices[0].holds.len(), 1);
}

/// Sawing in the vice after a load stays light on the tick, as before.
#[test]
fn tick_budget_sawing_after_load() {
    let all = sawyer();
    let bytes = all.0.to_save().to_bytes();
    let loaded = ServerWorld::from_save(
        all.0.data.clone(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("the save reads"),
        terrain(),
    );
    let site = all.1.clone();
    let mut loaded = loaded;
    let ada = armed(&mut loaded, &site);
    let mut all = (loaded, site, ada);
    let mut ticks = Vec::new();
    for _ in 0..360 {
        saws(&mut all, (0.0, 0.0), 1).expect("cuts");
        let (w, _, a) = &mut all;
        timed(w, *a, &mut ticks);
    }
    within_budget("sawing in the vice after a load", ticks);
}

/// A vice whose bench broke is handled on load: it is gone with its bench and what it held is
/// free, as a tick without the bench leaves it.
#[test]
fn a_vice_whose_bench_broke_is_handled_on_load() {
    let (mut w0, site0) = stood(0.0);
    for _ in 0..90 {
        w0.step();
    }
    let mut save = w0.to_save();
    assert_eq!(save.vices.len(), 1);
    save.vices[0].host.0 = 999_999;
    let loaded = ServerWorld::from_save(
        w0.data.clone(),
        creeer_sim::save::Save::from_bytes(&save.to_bytes()).expect("the save reads"),
        terrain(),
    );
    assert!(loaded.vices.is_empty(), "the broken vice stayed");
    assert!(!loaded.in_vice(site0.board), "what it held is still held");
    let i = loaded.index(site0.board);
    assert!(i.is_none_or(|i| !loaded.world.bodies[i].structure.held_fast(0)));
}

/// A client that joins after loading is told the jaws as before.
#[test]
fn a_client_joining_after_load_is_told_the_jaws_as_before() {
    let (mut w0, site0) = stood(0.0);
    for _ in 0..90 {
        w0.step();
    }
    let jaw = site0.vice.expect("a vice");
    let before = w0.item_look(jaw).expect("the jaw").jaws;
    let bytes = w0.to_save().to_bytes();
    let loaded = ServerWorld::from_save(
        w0.data.clone(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("the save reads"),
        terrain(),
    );
    let after = loaded.item_look(jaw).expect("the jaw").jaws;
    assert_eq!(before, after, "the jaws told differ");
}
