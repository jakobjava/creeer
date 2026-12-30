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

/// Looks at `at` till they are where they go, however busy the machine. (Not there yet, they stood on
/// the bench's other side with the knife, or away from it.)
fn arrives(p: &mut Player, at: [f64; 3]) {
    for _ in 0..40 {
        p.looks(at, 0.4);
        let me = p.view.session.connection.avatar().expect("avatar").position;
        let to = p.goes.expect("a place");
        let off = p.site.at(to[0], to[1], to[2]) - me;
        if off.reject_from(p.site.up()).length() < 0.06 {
            return p.looks(at, 0.6);
        }
    }
    panic!("never got there");
}

/// In a corner it may lie, but not fast: pushed the right one of eight ways it comes out. (The edge got
/// into the piece sawn out of the gap, and no push moved it from there.)
fn comes_away(p: &mut Player) {
    let on = |p: &Player| p.view.work.at.as_ref().expect("at work").lie.on;
    let lay = on(p);
    p.view.work.press(false, &p.view.session.connection);
    for k in 0..8 {
        let (y, x) = creeer_math::det::sin_cos(std::f64::consts::FRAC_PI_4 * f64::from(k));
        for _ in 0..8 {
            (p.view.work).mouse((14.0 * x, 14.0 * y), &p.view.session.connection);
            p.looks(FACE, FRAME);
        }
        if (on(p) - lay).length() > 2e-3 {
            println!("(away by way {k})");
            return;
        }
    }
    panic!("the edge stays at {lay} however it is pushed");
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

/// Unchanged for so many frames, a stroke has come to all it does.
const STILL: u32 = 60;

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
    // (Till the saw is out of the hand: asked too soon, that was put down again for the knife.)
    for _ in 0..40 {
        p.looks([-0.6, 0.0, -0.4], 0.4);
        if !p.view.carrying() {
            break;
        }
    }
    assert!(!p.view.carrying(), "the saw is in the hand still");
    p.goes = Some([-0.05, 0.0, -0.85]);
    arrives(&mut p, KNIFE);
    p.takes(KNIFE);
    p.goes = Some(BEFORE_IT);
    arrives(&mut p, FACE);
    assert!(p.view.begin_work(&p.camera(FACE)), "no knife at it");
    p.looks(FACE, 1.0);
    p.view.work.wheel(9.0);
    let mut dice = Dice(5);
    let (mut worst, mut cuts, mut was) = (0.0_f64, 0, seen(&p, blank));
    let (mut lay, mut stays) = (DVec3::ZERO, 0);
    for k in 0..110 {
        // (To some place in the wood about the gap; as the mouse has it: right, and down.)
        let at = p.view.work.at.as_ref().expect("at work");
        let (on, held) = (at.lie.on, at.file.as_ref().expect("a knife"));
        stays = if (on - lay).length() < 2e-4 {
            stays + 1
        } else {
            0
        };
        lay = on;
        if stays == 3 {
            comes_away(&mut p);
            continue;
        }
        let to = [0.05 * dice.throw(), 0.02 + 0.06 * dice.throw()];
        let to = p.site.at(FACE[0] + to[0], FACE[1] + to[1], FACE[2]) - on;
        let by = DVec2::new(to.dot(held.right), -to.dot(held.up)).normalize_or(DVec2::X);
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
        // (Till the world has told what came of it, however busy the machine: else that counts as
        // the next stroke's.)
        let turned = |p: &Player| p.view.session.connection.solids[&blank].revision;
        let mut still = (0, turned(&p));
        while shavings > 0 && still.0 < STILL {
            p.looks(FACE, FRAME);
            let now = turned(&p);
            still = if now == still.1 {
                (still.0 + 1, now)
            } else {
                (0, now)
            };
        }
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
