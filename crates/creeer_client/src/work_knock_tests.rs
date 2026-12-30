//! What two saw cuts that cross leave standing at a gap's bottom, broken off with the saw still in
//! its cut (ADR-0154): through the whole client and server, with a player's own doings only.

use super::*;

impl Player {
    /// The blank clamped and the saw laid to it.
    fn at_the_vice() -> Self {
        let mut p = Self::joined();
        p.takes(BLANK);
        p.goes = Some(BEFORE_IT);
        p.looks(BLANK, 1.8);
        p.view.grab_or_drop(&p.camera(JAW));
        p.looks(JAW, 1.8);
        p.view.holding.turns_round(1.0);
        p.looks(JAW, 1.2);
        p.view.holding.release_placing();
        p.looks(JAW, 2.0);
        p.goes = Some([-0.6, 0.0, -0.62]);
        p.looks(SAW, 1.5);
        p.takes(SAW);
        assert!(p.view.has_blade(), "the saw is not in hand");
        p.goes = Some(BEFORE_IT);
        p.looks(FACE, 1.6);
        assert!(p.view.begin_work(&p.camera(FACE)));
        p.looks(FACE, 2.0);
        p
    }

    /// The mouse moved by so much in all, in so many frames.
    fn moves(&mut self, (x, y): (f64, f64), frames: u32) {
        let by = (x / f64::from(frames), y / f64::from(frames));
        for _ in 0..frames {
            self.view.work.mouse(by, &self.view.session.connection);
            self.looks(FACE, 0.01);
        }
    }

    /// Where the blade's teeth are along the vice.
    fn teeth(&self) -> f64 {
        let at = self.view.work.at.as_ref().expect("at work");
        self.lies_at(at.lie.on).x
    }

    /// Out of its cut, and moved until it is seen to be at `x` along the vice.
    fn goes_beside(&mut self, x: f64) {
        for _ in 0..60 {
            let off = x - self.teeth();
            if off.abs() < 2e-4 {
                break;
            }
            let held = self.view.work.at.as_ref().is_some_and(|a| a.kerf.holds);
            // (Their right is the other way along it. A cut lets go of it at a good pull only.)
            let by = if held { 120.0 } else { off * -1500.0 };
            self.moves((by, 0.0), 8);
            self.looks(FACE, if held { 0.5 } else { 0.2 });
        }
        let off = x - self.teeth();
        assert!(off.abs() < 5e-4, "{off} m beside it");
    }

    /// How deep the teeth are under the blank's top beside the cut.
    fn deep(&self) -> f64 {
        let at = self.view.work.at.as_ref().expect("at work");
        let (up, c) = (self.site.up(), &self.view.session.connection);
        let pose = c.poses()[&at.lie.body];
        let own = |v: DVec3| pose.orientation.inverse() * v;
        let from = at.lie.on + self.site.east * 2.5e-3 + up * 0.3 - pose.position;
        let hit = c.solids[&at.lie.body].raycast(own(from), own(-up), 0.6);
        let top = pose.position + pose.orientation * hit.expect("the blank").point;
        (top - at.lie.on).dot(up)
    }

    fn heaviest(&self) -> f64 {
        1e3 * self.pieces()[0].1
    }
}

/// Two cuts side by side leave a thin fin. Pushed at it aside, the saw in its cut breaks it off at
/// its root; pushed the other way first, at the whole of the blank and the button held all along, it
/// breaks nothing. (Swung from the one wall to the other within a frame it was held for pushed at
/// the first still, and the fin stood; seen in a film, 2026-12-28.)
#[test]
fn what_stands_between_two_cuts_is_broken_off_with_the_saw() {
    let mut p = Player::at_the_vice();
    let (mut cuts, mut deep) = (Vec::new(), Vec::new());
    for aside in [0.0, 5e-3] {
        if let Some(first) = cuts.first() {
            p.goes_beside(first - aside);
        }
        p.saws(12);
        let x = p.teeth();
        println!("a cut at {x:.4}, {:.4} deep", p.deep());
        cuts.push(x);
        deep.push(p.deep());
    }
    let whole = p.heaviest();
    let mut went = Vec::new();
    p.view.work.knock(true);
    for x in [1.0, -1.0] {
        let before = p.heaviest();
        // (Up to it: where it will break is shown, and it stands there still.)
        p.moves((if x > 0.0 { 12.0 } else { -220.0 }, 0.0), 1);
        p.looks(FACE, 0.1);
        let mut lines = creeer_render::DebugLines::default();
        let c = &p.view.session.connection;
        p.view.work.draw_crack(&mut lines, c);
        assert_eq!(
            lines.is_empty(),
            x > 0.0,
            "a crack where none comes, or none"
        );
        p.moves((x * 300.0, 0.0), 50);
        p.looks(FACE, 0.5);
        went.push(before - p.heaviest());
        let at = p.view.work.at.as_ref().expect("at work");
        println!(
            "{x}: {:.2} g, at {:.4}",
            went[went.len() - 1],
            p.lies_at(at.lie.on)
        );
    }
    p.view.work.knock(false);
    println!("of {whole:.1} g; {:.4?}", p.pieces());
    assert!(went[0].abs() < 0.05, "{went:?} g went");
    // (3 mm by 22 mm by as deep as the cuts, of spruce.)
    let fin = 1e3 * 0.0034 * 0.022 * deep[0] * 450.0;
    assert!(
        went[1] > 0.5 * fin && went[1] < 1.4 * fin,
        "{went:?} of {fin} g"
    );
}
