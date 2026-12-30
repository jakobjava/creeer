//! Tests of how gently things are handled (ADR-0161): what the hands take, turn, lay down and clamp is
//! moved as a person moves it. "The players grabbing and handling almost feels violent. it seems to
//! yank things" (the user, 2026-12-29).

use super::*;
use creeer_math::glam::DQuat;

/// Where it was, from the body of who holds it, and how turned, at each time (s).
#[derive(Default)]
struct Went(Vec<(f64, DVec3, DQuat)>);

impl Went {
    /// The one at least `back` seconds before the `k`th, if the frames came quickly enough.
    fn before(&self, k: usize, back: f64) -> Option<usize> {
        let j = (0..k).rev().find(|j| self.0[k].0 - self.0[*j].0 >= back)?;
        (self.0[k].0 - self.0[j].0 < 3.0 * back).then_some(j)
    }

    /// The fastest it went (m/s) and was turned (rad/s), and the hardest it was sped up (m/s²), each
    /// over 40 ms.
    fn most(&self) -> (f64, f64, f64) {
        let (mut fast, mut round, mut hard) = (0.0_f64, 0.0_f64, 0.0_f64);
        for k in 0..self.0.len() {
            let Some(j) = self.before(k, 0.04) else {
                continue;
            };
            let dt = self.0[k].0 - self.0[j].0;
            let is = (self.0[k].1 - self.0[j].1) / dt;
            fast = fast.max(is.length());
            round = round.max(self.0[k].2.angle_between(self.0[j].2) / dt);
            let Some(i) = self.before(j, 0.04) else {
                continue;
            };
            let db = self.0[j].0 - self.0[i].0;
            let was = (self.0[j].1 - self.0[i].1) / db;
            hard = hard.max((is - was).length() / (0.5 * (dt + db)));
        }
        (fast, round, hard)
    }
}

impl Player {
    /// For so long, looking there: how `load` went is no more than `most` (m/s, rad/s, m/s²).
    fn goes_gently(
        &mut self,
        what: &str,
        to: [f64; 3],
        secs: f64,
        load: EntityId,
        most: (f64, f64, f64),
    ) {
        let (began, mut went) = (Instant::now(), Went::default());
        while began.elapsed().as_secs_f64() < secs {
            self.looks(to, 0.008);
            if let Some(f) = self.view.session.connection.poses().get(&load) {
                let from = f.position - self.me();
                went.0
                    .push((began.elapsed().as_secs_f64(), from, f.orientation));
            }
        }
        let is = went.most();
        println!(
            "{what}: {:.2} m/s, {:.1} rad/s, {:.0} m/s²",
            is.0, is.1, is.2
        );
        let gently = is.0 < most.0 && is.1 < most.1 && is.2 < most.2;
        assert!(gently, "{what}: {is:.2?}, no more than {most:?} was meant");
    }

    fn grabs(&mut self, at: [f64; 3]) {
        self.view.grab_or_drop(&self.camera(at));
        self.view.holding.release_placing();
    }
}

/// The blank, 3 kg and 40 cm long, from the bench into the vice and out again. (Before, it was taken
/// at 5 m/s and 89 m/s², nine times its weight.)
#[test]
fn a_heavy_piece_is_handled_gently() {
    let mut p = Player::joined();
    p.goes = Some(BEFORE_IT);
    p.looks(BLANK, 1.5);
    let blank = p.pieces()[0].0;
    let most = (2.8, 7.0, 45.0);
    p.grabs(BLANK);
    p.goes_gently("taken", BLANK, 2.0, blank, most);
    let round = [0.1, 1.5, 0.5];
    p.goes_gently("looked up", round, 1.0, blank, most);
    p.view.grab_or_drop(&p.camera(JAW));
    p.goes_gently("into the vice", JAW, 1.8, blank, most);
    p.view.holding.turns_round(3.0);
    p.goes_gently("turned in it", JAW, 1.0, blank, most);
    p.view.holding.release_placing();
    p.goes_gently("let go of there", JAW, 2.0, blank, most);
    let at = p.lies(blank);
    let face = [at.x, at.y + 0.09, at.z];
    p.looks(face, 0.5);
    p.grabs(face);
    p.goes_gently("out of it", face, 2.0, blank, most);
}

/// Tools are brought to the hand, carried to the work and back at a person's pace.
#[test]
fn a_tool_is_handled_gently() {
    let mut p = Player::joined();
    for (tool, at) in [("saw", SAW), ("knife", [-0.02, 0.912, -0.10])] {
        p.goes = Some([at[0], 0.0, -0.95]);
        p.looks(at, 1.5);
        let aimed = p.view.aimed_now(&p.camera(at));
        let id = aimed.and_then(|t| t.aimed.body).expect("the tool");
        let most = (2.8, 7.0, 60.0);
        p.grabs(at);
        p.goes_gently(&format!("{tool} taken"), at, 2.2, id, most);
        assert_eq!(p.view.session.connection.own_load(), Some(id), "{tool}");
        p.goes_gently(
            &format!("{tool} looked round with"),
            [0.1, 1.4, 0.8],
            0.8,
            id,
            most,
        );
        p.looks(at, 1.0);
        p.grabs(at);
        p.goes_gently(&format!("{tool} put down"), at, 2.5, id, most);
        assert_eq!(p.view.session.connection.own_load(), None, "{tool}");
    }
}
