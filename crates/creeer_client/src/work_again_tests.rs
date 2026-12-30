//! A saw set down anew (ADR-0159), with a player's own commands: beside an old cut, and after a piece
//! has come off.

use super::hand_tests::{FRAME, clamped};
use super::*;
use creeer_math::glam::DVec2;
use creeer_sim::solid::bar::Seen;

/// Where the saw's teeth are (the world).
fn on(p: &Player) -> DVec3 {
    p.view.work.at.as_ref().expect("at work").lie.on
}

/// The same, off the bench's middle.
fn teeth(p: &Player) -> DVec3 {
    p.lies_at(p.view.work.at.as_ref().expect("at work").lie.on)
}

/// The hand brings the teeth `to` there (along the bench, and up), if nothing stops it: how far off
/// they come to be (m).
fn brings(p: &mut Player, to: DVec2) -> f64 {
    let mut off = DVec2::ZERO;
    for _ in 0..150 {
        let at = teeth(p);
        off = to - DVec2::new(at.x, at.y);
        if off.length() < 2e-4 {
            break;
        }
        // (0.22 mm a count; as the mouse has it: right, and down; they stand on the north side.)
        let by = off.clamp_length_max(6e-3) / 0.22e-3 * 0.5;
        let right = p.view.work.at.as_ref().expect("at work").right();
        let by = DVec2::new(by.x * right.dot(p.site.east).signum(), -by.y);
        p.view.work.mouse((by.x, by.y), &p.view.session.connection);
        p.looks(FACE, FRAME);
    }
    off.length()
}

/// How deep the air is in all wood from `from` on `down`, seen along the saw (m).
fn air(p: &Player, at: DVec3, down: DVec3) -> f64 {
    let c = &p.view.session.connection;
    let wood: Vec<_> = (p.pieces().iter())
        .map(|(id, _)| {
            let (pose, up) = (c.poses()[id], p.site.up());
            let own = pose.orientation.inverse();
            let seen = Seen {
                from: own * (at - pose.position),
                along: own * p.site.north,
                x: own * p.site.east,
                y: own * up,
                ends: (-0.005, 0.005),
            };
            c.solids[id].profile(&seen, 0.4)
        })
        .collect();
    let way = DVec2::new(down.dot(p.site.east), down.dot(p.site.up()));
    let deep = (0..2000).map(|k| 1e-4 * f64::from(k));
    let mut met = deep.skip_while(|d| !wood.iter().any(|w| w.has(way * *d)));
    met.next().unwrap_or(0.2)
}

/// "sometimes the saw does not cut where the blade visually is … when i wanted to saw in a similar
/// position where i had before" (the user, 2026-12-30): the old cut went on, up to 3 mm beside the blade.
fn beside(aside: f64, lean: f64) {
    let (mut p, _) = clamped(SAW, [-0.6, 0.0, -0.62]);
    assert!(p.view.begin_work(&p.camera(FACE)));
    p.looks(FACE, 1.5);
    p.saws(8);
    let (floor, up, cut) = (teeth(&p), p.site.up(), on(&p));
    let high = floor.y + 0.08;
    brings(&mut p, DVec2::new(floor.x + aside.signum() * 0.02, high));
    let over = cut + up * 0.08;
    let was = air(&p, over, -up);
    p.view.work.wheel(lean);
    p.looks(FACE, 0.4);
    let off = brings(&mut p, DVec2::new(floor.x + aside, high));
    assert!(off < 1e-3, "{off} m beside where it is to cut");
    let (own, by) = (on(&p), p.view.work.at.as_ref().expect("at work").lie.into);
    let before = air(&p, own, by);
    p.saws(8);
    let (now, mine) = (air(&p, over, -up), air(&p, own, by));
    assert!(now - was < 5e-4, "the old cut is {} m deeper", now - was);
    assert!(
        mine - before > 0.02,
        "its own is {} m deep only",
        mine - before
    );
}

#[test]
fn a_saw_set_down_beside_its_old_cut_cuts_where_it_is() {
    beside(0.0028, 0.0);
}

#[test]
fn a_saw_set_down_beside_its_old_cut_and_leant_cuts_where_it_is() {
    beside(-0.0027, 9.0);
}

/// The hand brings the saw a centimetre over the wood, so far along the bench from where they look.
fn over(p: &mut Player, aside: f64) -> f64 {
    let x = FACE[0] + aside;
    let at = teeth(p);
    let up = brings(p, DVec2::new(at.x, 1.16));
    brings(p, DVec2::new(x, 1.16));
    let high = 1.16 - air(p, on(p), -p.site.up()) + 0.01;
    up.max(brings(p, DVec2::new(x, high)))
}

/// "not really possible to continue sawing after a piece was cut off" (the user, 2026-12-30): two cuts
/// meet, the wedge between them settles on the blade. The saw goes on in that cut, comes up out of it
/// past the wedge, and cuts elsewhere at once.
fn goes_on(deep: f64, left: f64, right: f64) {
    let (mut p, _) = clamped(SAW, [-0.6, 0.0, -0.62]);
    assert!(p.view.begin_work(&p.camera(FACE)));
    p.looks(FACE, 1.2);
    let mut leant = 0.0;
    for (side, lean) in [(-1.0, left), (1.0, right)] {
        let (sin, cos) = det::sin_cos(f64::to_radians(lean));
        let aside = side * deep * sin / cos;
        over(&mut p, aside);
        p.view.work.wheel(side * lean - leant);
        leant = side * lean;
        p.looks(FACE, 0.8);
        over(&mut p, aside);
        for _ in 0..12 {
            p.saws(4);
            let through = side < 0.0 && teeth(&p).y < 1.115 - deep;
            if through || p.pieces().len() > 1 {
                break;
            }
        }
    }
    assert_eq!(p.pieces().len(), 2, "no wedge came off");
    let sawn = |p: &mut Player, strokes: usize| {
        let before = p.pieces()[0].1;
        p.saws(strokes);
        (before - p.pieces()[0].1) * 1e3
    };
    let on = sawn(&mut p, 8);
    assert!(on > 0.5, "{on} g in eight strokes on in the same cut");
    let at = teeth(&p);
    let up = brings(&mut p, DVec2::new(at.x, 1.16));
    assert!(up < 1e-3, "held {up} m below the hand");
    for to in [0.07, -0.05] {
        let off = over(&mut p, to);
        assert!(off < 1e-3, "{off} m beside where it is to cut");
        let there = sawn(&mut p, 5);
        assert!(there > 0.3, "{there} g in five strokes elsewhere");
    }
}

#[test]
fn a_saw_goes_on_after_an_even_wedge_has_come_off() {
    goes_on(0.04, 25.0, 25.0);
}

#[test]
fn a_saw_goes_on_after_a_slanted_wedge_has_come_off() {
    goes_on(0.05, 20.0, 5.0);
}

#[test]
fn a_saw_goes_on_after_a_wide_wedge_has_come_off() {
    goes_on(0.03, 45.0, 40.0);
}
