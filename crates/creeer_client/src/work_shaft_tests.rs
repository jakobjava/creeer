//! A cog put on the shaft beside the bench, turned by its crank and taken off again, with a player's
//! own doings only (ADR-0166).

use super::*;
use crate::board_site::Lies;
use creeer_net::message::{MechPartView, MechSpec};
use creeer_server::play::shaft_stand;
use creeer_sim::mech_world::Hole;

/// Where the cog lies, where the shaft is aimed at (m north), and where they stand to it.
const COG: [f64; 3] = [0.33, 0.93, -0.08];
const EAST: f64 = 1.35;
const BEFORE_SHAFT: [f64; 3] = [EAST - 0.1, 0.0, -0.95];
/// No hand brings it faster than this (m/s).
const PACE: f64 = 3.0;

fn shaft(north: f64) -> [f64; 3] {
    [EAST, shaft_stand::HIGH, north]
}

impl Player {
    fn holds(&self) -> Option<EntityId> {
        self.view.session.connection.own_load()
    }

    /// The cog on the shaft, as told.
    fn on_shaft(&self) -> Option<(EntityId, u16)> {
        let parts = &self.view.session.connection.mech.parts;
        parts.iter().find_map(|p| match p.spec {
            MechSpec::Gear { teeth, .. } => Some((p.measured_solid?, teeth)),
            _ => None,
        })
    }

    /// How far the middle of its hole is off the shaft (m).
    fn beside(&self, cog: EntityId) -> f64 {
        let c = &self.view.session.connection;
        let hole = Hole::of(&c.solids[&cog]).expect("a hole");
        let pose = c.poses()[&cog];
        let at = pose.position + pose.orientation * hole.middle;
        let axle = |p: &&MechPartView| matches!(p.spec, MechSpec::Axle { .. });
        let shaft = c.mech.parts.iter().find(axle).expect("the shaft");
        (at - shaft.pos).reject_from(shaft.axis).length()
    }

    /// Looks at `at` for `secs`; the fastest `id` goes meanwhile (m/s).
    fn sees(&mut self, at: [f64; 3], secs: f64, id: EntityId) -> f64 {
        let (began, mut was) = (Instant::now(), (self.lies(id), Instant::now()));
        let mut fastest = 0.0_f64;
        while began.elapsed().as_secs_f64() < secs {
            self.looks(at, 0.1);
            let now = (self.lies(id), Instant::now());
            let took = (now.1 - was.1).as_secs_f64();
            fastest = fastest.max((now.0 - was.0).length() / took);
            was = now;
        }
        fastest
    }
}

/// Picked up off the bench, carried to the shaft, G held and let go: it is on it, there where the
/// crosshair was, true to it. Farther on with the crosshair it goes as far as the post. The crank
/// turns it; taken hold of it comes off by the free end, never through the shaft; put on again
/// with a tap of G and turned over with R.
#[test]
fn a_cog_goes_on_the_shaft_and_comes_off_it_by_hand() {
    let mut p = Player::at_bench(Lies::Cog);
    p.takes(COG);
    let cog = p.holds().expect("the cog");
    p.goes = Some(BEFORE_SHAFT);
    p.looks(shaft(-0.2), 2.5);
    p.view.grab_or_drop(&p.camera(shaft(-0.15)));
    let mut fastest = p.sees(shaft(-0.15), 2.5, cog);
    let near = p.lies(cog);
    println!("aimed on it at {near:.4}, {fastest:.2} m/s");
    assert!((near.z + 0.15).abs() < 0.02, "not where they aim: {near}");
    fastest = fastest.max(p.sees(shaft(0.06), 1.2, cog));
    let c = &p.view.session.connection;
    let (eye, sides) = (p.camera(shaft(0.06)), c.resting_sides());
    let (aim, turn) = ((eye.position, eye.forward()), c.poses()[&cog].orientation);
    let asked = Instant::now();
    for _ in 0..20 {
        assert!(std::hint::black_box(c.on_shaft(aim, turn, &sides)).is_some());
    }
    let ms = asked.elapsed().as_secs_f64() * 50.0;
    println!("{ms:.3} ms to find how far it goes");
    assert!(ms < 0.5 || cfg!(debug_assertions), "{ms} ms a look");
    let on = p.lies(cog);
    println!("pushed on to {on:.4}, {fastest:.2} m/s");
    assert!(on.z > 0.02 && on.z < 0.045, "not up to the post: {on}");
    p.view.holding.release_placing();
    p.looks(shaft(0.0), 1.5);
    assert_eq!(p.holds(), None, "still in hand");
    assert_eq!(p.on_shaft(), Some((cog, 12)), "not on the shaft");
    let beside = p.beside(cog);
    assert!(beside < 1e-3, "off the shaft by {beside} m");

    // The crank turns it.
    let was = p.view.session.connection.poses()[&cog].orientation;
    let crank = [EAST, shaft_stand::HIGH, 0.60];
    p.goes = Some([EAST + 0.5, 0.0, 0.9]);
    p.looks(crank, 2.5);
    p.view.mech.left_held = true;
    for _ in 0..40 {
        p.looks(crank, 0.05);
        let camera = p.camera(crank);
        p.view
            .mech
            .update_crank(&camera, &p.view.session.connection, false);
        for c in std::mem::take(&mut p.view.mech.queue) {
            p.view.session.connection.command(c);
        }
    }
    p.view.mech.stop_crank();
    for c in std::mem::take(&mut p.view.mech.queue) {
        p.view.session.connection.command(c);
    }
    let round = p.view.session.connection.poses()[&cog]
        .orientation
        .angle_between(was);
    println!("turned by {round:.2} rad");
    assert!(round > 0.2, "the crank does not turn it");

    // Off again, along the shaft.
    p.goes = Some(BEFORE_SHAFT);
    p.looks(shaft(0.0), 2.5);
    let rim = [EAST - 0.07, shaft_stand::HIGH + 0.05, p.lies(cog).z - 0.011];
    p.looks(rim, 0.5);
    p.view.grab_or_drop(&p.camera(rim));
    p.view.holding.release_placing();
    let (began, end) = (Instant::now(), shaft_stand::FROM);
    while began.elapsed().as_secs_f64() < 2.5 {
        fastest = fastest.max(p.sees(rim, 0.05, cog));
        let (at, beside) = (p.lies(cog), p.beside(cog));
        assert!(
            at.z < end || beside < 0.008,
            "through the shaft at {at:.4}: {beside} m"
        );
    }
    assert_eq!(p.holds(), Some(cog), "not in hand");
    assert_eq!(p.on_shaft(), None);
    let off = p.lies(cog);
    println!("off it at {off:.3}, {fastest:.2} m/s at most");
    assert!(off.z < end, "on the shaft yet: {off}");

    // On again with a tap, and once with its other side.
    p.view.grab_or_drop(&p.camera(shaft(-0.1)));
    p.view.holding.release_placing();
    fastest = fastest.max(p.sees(shaft(-0.1), 3.5, cog));
    assert_eq!(p.on_shaft(), Some((cog, 12)), "not on again");
    assert!(fastest < PACE, "it flies at {fastest} m/s");
}

/// Who stands with the shaft's end at their belly steps back for the cog to go on, and up to it no
/// nearer than leaves it room; R turns it over before the shaft, and it goes on that way round.
#[test]
fn they_make_room_for_it_and_it_goes_on_the_other_way_round() {
    let mut p = Player::at_bench(Lies::Cog);
    p.takes(COG);
    let cog = p.holds().expect("the cog");
    p.goes = Some(BEFORE_SHAFT);
    p.looks(shaft(-0.2), 2.5);
    p.goes = Some([EAST, 0.0, -0.45]);
    p.looks(shaft(-0.2), 1.5);
    p.goes = None;
    let near = p.lies_at(p.me());
    p.view.grab_or_drop(&p.camera(shaft(-0.15)));
    let mut fastest = p.sees(shaft(-0.15), 3.0, cog);
    let (stands, at) = (p.lies_at(p.me()), p.lies(cog));
    println!("from {near:.3} to {stands:.3}, the cog at {at:.3}, {fastest:.2} m/s");
    assert!(near.z > -0.6, "not near: {near}");
    assert!(stands.z < shaft_stand::FROM - 0.35, "in its way: {stands}");
    assert!((at.z + 0.15).abs() < 0.02, "not on: {at}");
    let faces = |p: &Player| p.view.session.connection.poses()[&cog].orientation * DVec3::Z;
    let was = faces(&p);
    assert!(p.view.holding.turns_over());
    fastest = fastest.max(p.sees(shaft(-0.15), 4.0, cog));
    let at = p.lies(cog);
    println!("turned over it is at {at:.3}, {fastest:.2} m/s");
    assert!(faces(&p).dot(was) < -0.9, "not turned over");
    assert!((at.z + 0.15).abs() < 0.02, "not on: {at}");
    p.view.holding.release_placing();
    p.looks(shaft(-0.15), 1.5);
    assert_eq!(p.on_shaft(), Some((cog, 12)), "not on the shaft");
    assert!(p.beside(cog) < 1e-3);
    assert!(fastest < PACE, "it flies at {fastest} m/s");
}
