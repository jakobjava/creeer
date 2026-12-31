//! The forge scene's bellows by hand (`forge_play_tests.rs`), as far as a player gets: its two
//! planks lashed into a leaf at the mouth, and the clay pipe laid from them to the coals.
//! The hide between them is where it stops (`docs/future-improvements.md`): it is a stiff slab
//! that nothing fastens, and pushed in under the leaf it breaks the lashing or the plank.

use super::Smith;
use super::*;
use creeer_math::det;
use creeer_net::message::Command;

/// Where the lower board's mouth end lies on the pad (east, north).
const MOUTH: (f64, f64) = (-0.50, 0.135);

impl Smith {
    /// The upper board's centre and turn before it is lashed: its lower mouth edge on the lower
    /// board, its far end raised by `tilt` (rad).
    fn upper(&self, tilt: f64) -> (DVec3, DQuat) {
        let (sin, cos) = (det::sin(tilt), det::cos(tilt));
        let along = DVec3::new(cos, -sin, 0.0);
        let across = DVec3::new(sin, cos, 0.0);
        let edge = DVec3::new(MOUTH.0 - 0.002, 0.025, MOUTH.1);
        let turn = DQuat::from_axis_angle(self.site.north, -tilt)
            * self.square(std::f64::consts::FRAC_PI_2);
        (edge - along * 0.24 + across * 0.0125, turn.normalize())
    }

    /// How high the highest point of a body's frame stands over the pad (m).
    pub(super) fn top(&self, id: EntityId) -> f64 {
        let s = &self.w.world.bodies[self.w.index(id).expect("there")].structure;
        (s.position.iter())
            .map(|p| (*p - self.site.ground).dot(self.site.up()))
            .fold(f64::MIN, f64::max)
    }

    fn carry_to(&mut self, id: EntityId, to: DVec3, turn: DQuat) {
        self.take(id);
        self.steer(&[DVec3::new(to.x, 0.35, to.z), to], turn, 1.2);
        self.put_down();
    }

    /// Asks to lash the upper board to the lower at the mouth; what is told of it by the end.
    fn lash(&mut self, upper: EntityId, held: Option<(DVec3, DQuat)>) -> Vec<String> {
        let at = self.site.at(MOUTH.0, 0.025, MOUTH.1);
        let target = Target {
            at,
            ..self.aim(upper)
        };
        let fastener = "bast_hinge".into();
        self.ask(&Command::Fasten { target, fastener })
            .expect("the lashing begins");
        match held {
            Some((at, turn)) => self.steer(&[at], turn, 22.0),
            None => self.wait(22.0),
        }
        let told = self.w.take_notes();
        told.into_iter().map(|(_, note)| note).collect()
    }
}

#[test]
fn the_player_lashes_the_bellows_boards_and_lays_the_pipe_to_the_coals() {
    let mut s = Smith::arrive();
    let (lower, upper, pipe) = (s.site.plank_a, s.site.plank_b, s.site.nozzle);
    let quarter = s.square(std::f64::consts::FRAC_PI_2);
    s.carry_to(upper, DVec3::new(-0.2, 0.02, -0.62), quarter);
    s.carry_to(lower, DVec3::new(MOUTH.0 - 0.24, 0.016, MOUTH.1), quarter);

    // Held open like a book, edge on board, they hinge there: at the mouth, not at the middle of
    // the boards, where a hinge once was made and propped the leaf open (ADR-0169).
    s.take(upper);
    let (at, turn) = s.upper(0.35);
    s.steer(&[at + DVec3::Y * 0.2, at], turn, 1.5);
    let told = s.lash(upper, Some((at, turn)));
    assert!(
        told.iter().any(|n| n == "fastened with bast_hinge"),
        "{told:?}"
    );
    s.put_down();
    let hinge = s.w.world.joints().iter().map(|j| {
        let a = &s.w.world.bodies[j.a.0].structure;
        let at = a.position[j.a.1] + a.orientation[j.a.1] * j.at_a - s.site.ground;
        (at.dot(s.site.east) - MOUTH.0).abs()
    });
    let off = hinge.fold(f64::MAX, f64::min);
    assert!(off < 0.05, "hinged {off} m from the mouth");
    // Let go, its weight (3 N·m about the mouth) shuts it against the lashing's 2 N·m.
    s.wait(1.5);
    let shut = s.top(upper);
    assert!((0.03..0.07).contains(&shut), "shut: {shut} m");

    // The pipe: one end by the boards' mouth, the other in the coals.
    s.take(pipe);
    let slope = DQuat::from_axis_angle(s.site.north, 0.16) * s.square(0.0);
    // Beside the lower board (half widths 0.11 and 0.0225 m), then pressed against it.
    let beside = s.local(lower).z - 0.11 - 0.0225;
    let way = [
        DVec3::new(-0.3, 0.35, -0.2),
        DVec3::new(-0.335, 0.3, beside - 0.003),
        DVec3::new(-0.335, 0.075, beside - 0.003),
        DVec3::new(-0.346, 0.056, beside - 0.003),
        DVec3::new(-0.346, 0.054, beside + 0.004),
    ];
    s.steer(&way, slope, 1.2);
    s.put_down();
    let (p, l) = (s.local(pipe), s.local(lower));
    assert!(s.w.bodies_contact(pipe, lower), "at the board: {p} by {l}");
    assert!(
        s.w.bodies_contact(pipe, s.site.charcoal_bed),
        "and in the coals"
    );
}

/// Flat on each other the boards are not lashed, and the player is told what is wrong.
#[test]
fn boards_flat_on_each_other_are_refused_with_the_reason() {
    let mut s = Smith::arrive();
    let (lower, upper) = (s.site.plank_a, s.site.plank_b);
    let quarter = s.square(std::f64::consts::FRAC_PI_2);
    s.carry_to(upper, DVec3::new(-0.2, 0.02, -0.62), quarter);
    s.carry_to(lower, DVec3::new(MOUTH.0 - 0.24, 0.016, MOUTH.1), quarter);
    s.carry_to(upper, DVec3::new(MOUTH.0 - 0.24, 0.041, MOUTH.1), quarter);
    let told = s.lash(upper, None);
    assert!(
        told.iter().any(|n| n.contains("no line to hinge about")),
        "{told:?}"
    );
}
