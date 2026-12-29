//! What is taken up from the bench goes clear of what stands on it (ADR-0156), through the whole
//! client and server.

use super::*;
use creeer_building::bench::{HOOK_HEIGHT, HOOK_WIDTH, TOP_WIDTH};

impl Player {
    /// The blank at `at`, turned `turn`, where it is over, in or under the strip: how high points of
    /// both its broad sides are over the strip's top (m).
    fn about_the_strip(&self, at: DVec3, turn: DQuat) -> impl Iterator<Item = f64> {
        let half = 0.5 * creeer_server::play::one_board::BLANK;
        let edge = -0.5 * TOP_WIDTH;
        let part = |i: i32, of: i32| f64::from(i) / f64::from(of) * 2.0 - 1.0;
        (0..2 * 33 * 33)
            .map(move |k| DVec3::new(part(k % 33, 32), part(k / 1089, 1), part(k / 33 % 33, 32)))
            .map(move |own| self.lies_at(at + turn * (half * own)))
            .filter(move |p| (edge..edge + HOOK_WIDTH).contains(&p.z) && p.x.abs() < 0.2)
            .map(|p| p.y - TOP - HOOK_HEIGHT)
    }
}

/// Taken from the bench to the body the blank goes over the strip along the bench's edge and not
/// into it, turning only as it is high enough to. (Turned by 60 degrees on its way at 12 cm, its
/// corner struck the strip at up to 3.7 m/s with half of what breaks it, and at times all,
/// ADR-0156.)
#[test]
fn the_blank_is_taken_up_over_the_strip() {
    let mut p = Player::joined();
    p.looks(BLANK, 0.8);
    let id = p.pieces()[0].0;
    let flat = p.view.session.connection.poses()[&id].orientation;
    p.view.grab_or_drop(&p.camera(BLANK));
    p.view.holding.release_placing();
    let mut lowest = f64::MAX;
    for _ in 0..200 {
        p.looks(BLANK, 0.01);
        let pose = p.view.session.connection.poses()[&id];
        lowest = p
            .about_the_strip(pose.position, pose.orientation)
            .fold(lowest, f64::min);
    }
    println!("over the strip by {:.1} cm at least", 100.0 * lowest);
    assert!(lowest < 1.0 && lowest > 0.005, "{lowest} m over it");
    // However it lies about the strip, raised by what it is told it has to be, it is clear of it.
    let c = &p.view.session.connection;
    let sides = c.resting_sides();
    let mut raised = 0;
    for k in 0..480 {
        let turn = DQuat::from_axis_angle(p.site.east, 0.13 * f64::from(k % 12)) * flat;
        let at = p.at([
            0.02 * f64::from(k / 12 % 5),
            TOP + 0.012,
            -0.5 + 0.05 * f64::from(k / 60),
        ]);
        let off = at - p.me();
        let higher = c.clears((off, turn), &sides);
        let mut about = p.about_the_strip(at + p.site.up() * higher, turn);
        let within = about.any(|over| (-HOOK_HEIGHT..0.0).contains(&over));
        assert!(
            higher >= 0.249 || !within,
            "{k}: in the strip, {higher} m higher"
        );
        raised += usize::from(higher > 0.0 && higher < 0.249);
    }
    assert!(raised > 100, "{raised} of them over it");
}
