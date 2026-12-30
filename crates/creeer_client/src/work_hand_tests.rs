//! Tests of a saw and a knife held in the hand at a piece in the vice (ADR-0159, ADR-0160), with a
//! player's own commands: the wood stops them, and they go as the hand goes.

use super::*;
use creeer_math::glam::DVec2;
use creeer_sim::solid::bar::{Across, Seen};
use creeer_sim::solid::{FaceSurface, PlaneExtent, SolidCut};

/// A frame (s), and how far the mouse moves a tool (m a count).
pub(super) const FRAME: f64 = 0.012;
const COUNT: f64 = 0.22e-3;
pub(super) const KNIFE: [f64; 3] = [-0.02, 0.912, -0.10];

/// Always the same throws, from -1 to 1.
pub(super) struct Dice(pub(super) u64);

impl Dice {
    #[allow(clippy::cast_precision_loss)] // 31 bits
    pub(super) fn throw(&mut self) -> f64 {
        self.0 = (self.0.wrapping_mul(6_364_136_223_846_793_005))
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / f64::from(1_u32 << 30) - 1.0
    }
}

/// The blank clamped, and them before it with the tool that lies at `tool`.
pub(super) fn clamped(tool: [f64; 3], stood: [f64; 3]) -> (Player, EntityId) {
    let mut p = Player::joined();
    p.takes(BLANK);
    let blank = p.view.session.connection.own_load().expect("the blank");
    p.goes = Some(BEFORE_IT);
    p.looks(BLANK, 1.8);
    p.view.grab_or_drop(&p.camera(JAW));
    p.looks(JAW, 1.8);
    p.view.holding.turns_round(1.0);
    p.looks(JAW, 1.2);
    p.view.holding.release_placing();
    p.looks(JAW, 2.0);
    p.goes = Some(stood);
    p.looks(tool, 1.5);
    p.takes(tool);
    p.goes = Some(BEFORE_IT);
    p.looks(FACE, 1.6);
    (p, blank)
}

/// A gap down from the blank's upper edge, only as the player's own game has it.
fn gap(p: &mut Player, blank: EntityId, wide: f64, deep: f64) {
    let (up, east, out) = (p.site.up(), p.site.east, -p.site.north);
    let over = p.site.at(FACE[0], 1.4, FACE[2] + 0.02);
    let c = &mut p.view.session.connection;
    let pose = c.poses()[&blank];
    let own = pose.orientation.inverse();
    let edge = c.aim(over, -up, 1.0).expect("its edge").point;
    let begins = own * (edge - pose.position);
    let whole = c.solids.get_mut(&blank).expect("the blank");
    whole.apply(SolidCut::Kerf {
        point: begins,
        normal: own * east,
        kerf: wide,
        extent: PlaneExtent {
            center: begins,
            along: own * -up,
            half_along: deep,
            across: own * out,
            half_across: 0.06,
        },
        surface: FaceSurface::CutWood,
    });
}

/// How deep a saw's blade, 1.2 mm thick and 19 mm high, is in the wood (m).
fn deep(p: &Player, body: EntityId) -> f64 {
    let at = p.view.work.at.as_ref().expect("at work");
    let c = &p.view.session.connection;
    let (solid, pose) = (&c.solids[&body], c.poses()[&body]);
    let own = pose.orientation.inverse();
    let (into, along) = (at.lie.into, at.lie.along);
    let seen = Seen {
        from: own * (at.touches() - into * 0.010 - pose.position),
        along: own * along,
        x: own * along.cross(into),
        y: own * -into,
        ends: (-0.2, 0.2),
    };
    let of = solid.outlines(&seen, 0.2);
    let bar = Across {
        at: DVec2::ZERO,
        out: DVec2::Y,
        half: DVec2::new(0.0006, 0.0095),
    };
    [DVec2::X, DVec2::NEG_X, DVec2::Y]
        .map(|w| bar.clears(&of, w, 1.0).unwrap_or(1.0))
        .into_iter()
        .fold(1.0, f64::min)
}

/// "Tools like the saw morph trough the piece or … dont seem to understand the piece. then you have to
/// 'reset' by stepping away" (the user, 2026-12-29). Moved about at random over the edge, down the
/// faces and through a gap, leant any way, a saw is never in the wood.
#[test]
fn a_saw_in_the_hand_never_goes_through_the_wood() {
    let (mut p, blank) = clamped(SAW, [-0.6, 0.0, -0.62]);
    gap(&mut p, blank, 0.03, 0.06);
    let camera = p.camera([FACE[0] + 0.05, FACE[1], FACE[2]]);
    assert!(p.view.begin_work(&camera));
    for _ in 0..150 {
        p.view.work_frame(FRAME, &camera);
    }
    let mut dice = Dice(5);
    let (mut worst, mut went) = (0.0_f64, 0.0);
    let on = |p: &Player| p.view.work.at.as_ref().map(|at| at.touches());
    for k in 0..400 {
        if k % 25 == 24 {
            p.view.work.wheel(20.0 * dice.throw());
        }
        let by = (20.0 * dice.throw(), 15.0 * dice.throw() + 0.5);
        for _ in 0..10 {
            let was = on(&p).expect("still at work");
            p.view.work.mouse(by, &p.view.session.connection);
            p.view.work_frame(FRAME, &camera);
            went += (on(&p).expect("still at work") - was).length();
            worst = worst.max(deep(&p, blank));
        }
    }
    println!(
        "{:.2} mm in the wood at most, {went:.1} m gone",
        worst * 1e3
    );
    assert!(went > 3.0, "it went about: {went} m");
    assert!(worst < 5.0e-4, "{worst} m in the wood");
}

/// Leant 57 degrees, as a cog's tooth wants, it saws on and on: it stuck half way through before.
#[test]
fn a_saw_leant_over_cuts_on_to_the_end() {
    let (mut p, _) = clamped(SAW, [-0.6, 0.0, -0.62]);
    assert!(p.view.begin_work(&p.camera(FACE)));
    p.looks(FACE, 2.0);
    p.view.work.mouse((-200.0, 0.0), &p.view.session.connection);
    p.looks(FACE, 0.5);
    p.view.work.wheel(57.0);
    p.looks(FACE, 1.2);
    let lie = p.view.work.at.as_ref().expect("at work").lie;
    p.view.work.press(true, &p.view.session.connection);
    let (mut y, mut deep, mut fewest) = (-11.0, 0.0, f64::MAX);
    for stroke in 0..16 {
        for _ in 0..36 {
            p.view.work.mouse((0.0, y), &p.view.session.connection);
            p.looks(FACE, FRAME);
        }
        y = if y > 0.0 { -28.0 } else { 28.0 };
        let at = p.view.work.at.as_ref().expect("at work");
        let now = (at.lie.on - lie.on).dot(at.lie.into);
        if stroke > 2 {
            fewest = fewest.min(now - deep);
        }
        deep = now;
    }
    println!(
        "{:.1} mm deep, {:.2} mm by the least stroke",
        deep * 1e3,
        fewest * 1e3
    );
    assert!(deep > 0.05, "{deep} m deep");
    assert!(fewest > 5.0e-4, "a stroke took {fewest} m");
}

/// What a knife did as the mouse went smoothly to and fro.
#[derive(Debug, Default)]
struct Went {
    /// How often it started forward faster than the hand, and the farthest so (m).
    jumps: usize,
    farthest: f64,
    /// The share of the hand's way it did not go, and how much it took off (kg).
    lost: f64,
    took: f64,
}

/// Onto the wood, then to and fro along it, pushed against it a little all the time.
fn to_and_fro(p: &mut Player, blank: EntityId, held: bool) -> Went {
    let lie = |p: &Player| p.view.work.at.as_ref().expect("at work").lie;
    let mass = |p: &Player| p.view.session.connection.solids[&blank].mass();
    let (up, l) = (p.site.up(), lie(p));
    // (As the mouse has it: right, and down.)
    let into = DVec2::new(l.into.dot(l.along.cross(up)), -l.into.dot(up)).normalize();
    let to = into * 25.0;
    p.view.work.mouse((to.x, to.y), &p.view.session.connection);
    p.looks(FACE, 0.4);
    let (mut went, was) = (Went::default(), mass(p));
    let (mut meant, mut gone, mut last) = (0.0, 0.0, 0.0);
    p.view.work.press(held, &p.view.session.connection);
    for k in 0..450 {
        let by = into.perp() * (12.0 * det::sin_cos(f64::from(k) * 0.07).0) + into * 0.6;
        let before = lie(p).on;
        p.view.work.mouse((by.x, by.y), &p.view.session.connection);
        p.looks(FACE, FRAME);
        let (want, step) = (by.length() * COUNT, (lie(p).on - before).length());
        (meant, gone) = (meant + want, gone + step);
        if step > 2.0 * f64::max(want, last) + 1e-3 {
            went.jumps += 1;
            went.farthest = went.farthest.max(step);
        }
        last = step;
    }
    p.view.work.press(false, &p.view.session.connection);
    p.looks(FACE, 0.5);
    (went.lost, went.took) = (1.0 - gone / meant, was - mass(p));
    went
}

/// At the end of the blank, to be cut down along.
fn end_of(p: &Player, blank: EntityId) -> [f64; 3] {
    let solid = &p.view.session.connection.solids[&blank];
    let (lo, hi) = solid.bounds().expect("its size");
    [p.lies(blank).x + 0.5 * (hi - lo).x - 0.006, 1.0, FACE[2]]
}

/// "It seems to get stuck all the time (it jumps around with a smooth mouse input)" (the user,
/// 2026-12-29). Down the end of the blank, as down a tooth's side, a knife goes as the hand goes, and
/// what it leaves is one smooth face, not steps.
#[test]
fn a_knife_goes_as_the_hand_goes() {
    let (mut p, blank) = clamped(KNIFE, [-0.05, 0.0, -0.85]);
    let end = end_of(&p, blank);
    let camera = p.camera(end);
    assert!(p.view.begin_work(&camera));
    p.looks(end, 2.0);
    for held in [false, true] {
        let went = to_and_fro(&mut p, blank, held);
        println!("held {held}: {went:?}");
        assert_eq!(went.jumps, 0, "held {held}: {went:?}");
        assert!(went.lost < 0.5, "held {held}: {went:?}");
        assert_eq!(held, went.took > 1.0e-4, "held {held}: {went:?}");
    }
    let solid = &p.view.session.connection.solids[&blank];
    println!("{} cells", solid.cells().len());
    assert!(solid.cells().len() < 40, "{} cells", solid.cells().len());
}

/// The wheel tilts it for a thicker shaving, or a thinner.
#[test]
fn the_wheel_says_how_thick_a_knifes_shaving_is() {
    let (mut p, blank) = clamped(KNIFE, [-0.05, 0.0, -0.85]);
    let end = end_of(&p, blank);
    let mut took = |notches: f64| {
        p.view.work = crate::work_view::WorkView::default();
        assert!(p.view.begin_work(&p.camera(end)));
        p.looks(end, 2.0);
        p.view.work.wheel(notches);
        assert!(
            p.view
                .work
                .at
                .as_ref()
                .is_some_and(super::super::At::carves)
        );
        to_and_fro(&mut p, blank, true).took
    };
    let (thin, thick) = (took(-3.0), took(6.0));
    println!("{:.2} g thin, {:.2} g thick", thin * 1e3, thick * 1e3);
    assert!(thin > 0.0 && thick > 3.0 * thin, "{thin} {thick}");
}
