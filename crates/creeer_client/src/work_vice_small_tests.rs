//! A piece sawn off, clamped again and again (ADR-0149). "Sometimes it just works but sometimes it
//! refuses to take it or the piece starts to rotate weirdly" (the user, 2026-12-29).

use super::*;

/// Aims and turns of a player's: where in the jaws (m), how far from the vice they stand (m), notches.
const TRIES: [([f64; 2], f64, f64); 4] = [
    ([-0.06, -0.40], -1.10, 0.0),
    ([0.22, -0.28], -0.97, 5.0),
    ([0.08, -0.33], -1.18, -4.0),
    ([-0.10, -0.29], -1.05, 2.0),
];

impl Player {
    /// Taken out of the vice by what of it is seen.
    fn takes_out(&mut self, load: EntityId) {
        let at = self.lies(load);
        let spots = [0.0, -0.03, 0.03, -0.06, 0.06, -0.09, 0.09]
            .into_iter()
            .flat_map(|aside| [0.0, 0.03, 0.06, 0.09, 0.12].map(|up| (aside, up)));
        for (aside, up) in spots {
            let face = [at.x + aside, (at.y + up).max(0.92), at.z];
            self.looks(face, if aside == 0.0 { 0.5 } else { 0.2 });
            let seen = self.view.aimed_now(&self.camera(face));
            if seen.and_then(|t| t.aimed.body) == Some(load) {
                self.view.grab_or_drop(&self.camera(face));
                self.view.holding.release_placing();
                break;
            }
        }
        self.looks([at.x, 1.2, -0.7], 1.6);
        let has = self.view.session.connection.own_load();
        assert_eq!(has, Some(load), "taken from {at:.3}");
    }

    /// Put down on the bench at `on`.
    fn puts(&mut self, on: [f64; 3]) {
        self.looks([on[0], 1.2, on[2] - 0.4], 0.6);
        self.view.grab_or_drop(&self.camera(on));
        self.view.holding.release_placing();
        self.looks(on, 2.0);
        assert_eq!(self.view.session.connection.own_load(), None, "at {on:?}");
    }

    /// The corner sawn off lies on the jaws: held there, the rest stands over it and they are told;
    /// it is taken away, as anyone would.
    fn clears_the_jaws(&mut self, load: EntityId, corner: EntityId) {
        self.takes_out(load);
        let aim = [0.0, TOP, -0.31];
        self.goes = Some([0.12, 0.0, -1.1]);
        self.looks([0.0, 1.2, -0.6], 0.6);
        self.view.grab_or_drop(&self.camera(aim));
        self.looks(aim, 1.5);
        if self.view.holding.finds_vice_taken() {
            let at = self.lies(load);
            println!("over the corner at {at:.3}");
            assert!(at.y > TOP && (at.z + 0.295).abs() < 0.05, "{at:.3}");
        }
        self.view.holding.release_placing();
        self.looks(aim, 2.5);
        if self.view.session.connection.own_load() == Some(load) {
            self.puts([-0.25, 0.93, 0.05]);
            self.takes_out(corner);
            self.puts([0.45, 0.93, 0.05]);
        }
    }
}

/// A corner sawn off the blank aslant, what is left goes into the vice wherever in it one aims, lies
/// flat between its jaws, and stays.
#[test]
fn a_piece_sawn_aslant_is_clamped_wherever_one_aims() {
    let (mut p, _) = hand_tests::clamped(SAW, [-0.6, 0.0, -0.62]);
    assert!(p.view.begin_work(&p.camera(FACE)));
    p.looks(FACE, 1.5);
    p.view.work.mouse((-200.0, 0.0), &p.view.session.connection);
    p.looks(FACE, 0.5);
    p.view.work.wheel(57.0);
    p.looks(FACE, 1.0);
    p.saws(45);
    assert!(p.pieces().len() > 1, "sawn off");
    p.view.work.leave();
    let aside = [-0.5, 0.93, 0.0];
    p.looks(aside, 1.0);
    p.view.grab_or_drop(&p.camera(aside));
    p.view.holding.release_placing();
    p.looks(aside, 2.5);
    let (load, corner) = (p.pieces()[0].0, p.pieces()[1].0);
    p.clears_the_jaws(load, corner);
    for (n, (aim, stood, notches)) in TRIES.into_iter().enumerate() {
        p.takes_out(load);
        let aim = [aim[0], TOP, aim[1]];
        p.goes = Some([0.12, 0.0, stood]);
        p.looks([aim[0], 1.2, -0.6], 0.6);
        p.view.grab_or_drop(&p.camera(aim));
        p.looks(aim, 0.6);
        p.view.holding.turns_round(notches);
        p.looks(aim, 0.9);
        p.view.holding.release_placing();
        p.looks(aim, 1.0);
        let is = p.lies(load);
        // (Looked away and waited: it stays.)
        p.looks([0.5, 1.0, 0.1], 1.5);
        let (now, pose) = (
            p.lies(load),
            p.view.session.connection.poses()[&load].orientation,
        );
        let across = (pose * DVec3::Y).dot(p.site.north).abs();
        println!("{n}: at {now:.3}, across {across:.4}");
        assert_ne!(p.view.session.connection.own_load(), Some(load), "{n}: put");
        assert!((now.z + 0.295).abs() < 0.02, "{n}: in the jaws, {now:.3}");
        assert!(across > 0.99, "{n}: flat between them, {across:.3}");
        assert!((now - is).length() < 0.005, "{n}: went {:.3}", now - is);
    }
}
