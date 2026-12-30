//! Sloppy strokes of a knife in and about a gap sawn by hand (ADR-0160), with a player's own commands.

use super::hand_tests::{Dice, FRAME, KNIFE, clamped};
use super::*;
use creeer_math::glam::DVec2;
use creeer_sim::solid::bar::Seen;
use creeer_sim::solid::bar::glide::profile::Profile;

/// The thickest shaving a knife is held for (m), and how far it was seen to have gone deeper.
const THICKEST: f64 = 2.0e-3;
const MORE: f64 = 0.4e-3;

/// The piece as its near face shows it.
fn seen(p: &Player, blank: EntityId) -> Profile {
    let c = &p.view.session.connection;
    let pose = c.poses()[&blank];
    let own = pose.orientation.inverse();
    let seen = Seen {
        from: own * (p.site.at(FACE[0], FACE[1], FACE[2]) - pose.position),
        along: own * p.site.north,
        x: own * p.site.east,
        y: own * p.site.up(),
        ends: (-0.1, 0.1),
    };
    c.solids[&blank].profile(&seen, 0.2)
}

/// How far from the surface there was the deepest wood is that is gone (m), and where.
fn deepest(was: &Profile, is: &Profile) -> (f64, DVec2) {
    let mut worst = (0.0, DVec2::ZERO);
    for (x, y) in (-240..240).flat_map(|x| (-240..240).map(move |y| (x, y))) {
        let p = DVec2::new(5e-4 * f64::from(x), 5e-4 * f64::from(y));
        let still = [-5e-5, 0.0, 5e-5].map(|v| is.has(p + DVec2::splat(v)));
        if was.has(p) && !still.contains(&true) {
            let off = was.nearest(p, 0.02).map_or(0.02, |s| (s.at - p).length());
            worst = if off > worst.0 { (off, p) } else { worst };
        }
    }
    worst
}

/// "The knife kinda slipped and made a big big cut" (the user, 2026-12-30): beside a gap, a thin slit
/// into the solid wood. Pushed any way and fast, in and about a gap sawn by hand and held as thick as it
/// goes, it takes no more than a shaving.
#[test]
fn a_knife_that_slips_at_a_gap_takes_no_more_than_a_shaving() {
    let (mut p, _) = clamped(SAW, [-0.6, 0.0, -0.62]);
    assert!(p.view.begin_work(&p.camera(FACE)));
    p.looks(FACE, 1.5);
    for (aside, lean, strokes) in [(130.0, -15.0, 32), (-330.0, 57.0, 44)] {
        (p.view.work).mouse((aside, 0.0), &p.view.session.connection);
        p.looks(FACE, 0.5);
        p.view.work.wheel(lean);
        p.looks(FACE, 0.8);
        p.saws(strokes);
    }
    // (Sawn apart, it is another's name.)
    let blank = p.pieces()[0].0;
    p.view.work.leave();
    p.goes = Some([-0.6, 0.0, -0.62]);
    p.looks([-0.6, 0.0, -0.4], 1.5);
    p.view.grab_or_drop(&p.camera([-0.6, 0.0, -0.4]));
    p.view.holding.release_placing();
    p.looks([-0.6, 0.0, -0.4], 1.5);
    p.goes = Some([-0.05, 0.0, -0.85]);
    p.looks(KNIFE, 1.5);
    p.takes(KNIFE);
    p.goes = Some(BEFORE_IT);
    p.looks(FACE, 1.6);
    assert!(p.view.begin_work(&p.camera(FACE)), "no knife at it");
    p.looks(FACE, 1.0);
    p.view.work.wheel(9.0);
    let mut dice = Dice(5);
    let (mut worst, mut cuts, mut was) = (0.0_f64, 0, seen(&p, blank));
    for k in 0..110 {
        // (To some place in the wood about the gap; as the mouse has it: right, and down.)
        let lie = p.view.work.at.as_ref().expect("at work").lie;
        let to = [0.05 * dice.throw(), 0.02 + 0.06 * dice.throw()];
        let to = p.site.at(FACE[0] + to[0], FACE[1] + to[1], FACE[2]) - lie.on;
        let by = DVec2::new(to.dot(p.site.east), -to.dot(p.site.up())).normalize_or(DVec2::X);
        let fast = 14.0 + 12.0 * dice.throw();
        p.view.work.press(k % 3 != 0, &p.view.session.connection);
        let taking = |p: &Player| {
            p.view
                .work
                .at
                .as_ref()
                .is_some_and(|at| at.taking.is_some())
        };
        let (mut shavings, mut had) = (0, false);
        for _ in 0..14 {
            let by = by * fast;
            (p.view.work).mouse((by.x, by.y), &p.view.session.connection);
            p.looks(FACE, FRAME);
            let has = taking(&p);
            shavings += i32::from(has && !had);
            had = has;
        }
        p.view.work.press(false, &p.view.session.connection);
        p.looks(FACE, 0.2);
        let is = seen(&p, blank);
        let (deep, at) = deepest(&was, &is);
        cuts += usize::from(deep > 0.0);
        // (Pushed on after one it takes the next, over the same place too.)
        let each = deep / f64::from(shavings.max(1));
        if each > worst {
            println!(
                "stroke {k}: {:.2} mm deep by {shavings} at {:.1} mm",
                deep * 1e3,
                at * 1e3
            );
        }
        worst = worst.max(each);
        was = is;
    }
    println!("{cuts} cuts, {:.2} mm deep at most", worst * 1e3);
    assert!(cuts > 15, "{cuts} cuts only");
    assert!(worst < THICKEST + MORE, "a cut {worst} m deep");
}
