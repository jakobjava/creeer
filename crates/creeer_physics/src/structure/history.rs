//! What a step changes in a body of one node (a rigid body), to put it back: its motion
//! and its solver's history. A copy of a few numbers, where a clone of the whole body
//! allocated dozens of vectors (redoing a step with substeps, `world/mod.rs`). And the
//! history rebuilt for a new time step.

use super::{ImplicitSolver, Structure};
use creeer_math::glam::{DQuat, DVec3};

/// Where a structure's nodes were before a step in substeps, and how fast: their velocities, turning
/// ones, positions and orientations ([`ImplicitSolver::end_substeps`]).
pub(crate) struct Before(Vec<(DVec3, DVec3, DVec3, DQuat)>);

impl Before {
    /// Those of `s` now.
    pub fn of(s: &Structure) -> Self {
        let motion = (
            &s.velocity,
            &s.angular_velocity,
            &s.position,
            &s.orientation,
        );
        Self::from(motion)
    }

    fn from((v, w, x, q): (&Vec<DVec3>, &Vec<DVec3>, &Vec<DVec3>, &Vec<DQuat>)) -> Self {
        let places = x.iter().zip(q);
        let all = v.iter().zip(w).zip(places);
        Self(all.map(|((v, w), (x, q))| (*v, *w, *x, *q)).collect())
    }
}

/// `a` no greater than what `dt` ago tells: it changed the velocity from `then` to `now`, and it took
/// the way `went`. (By the velocities alone a struck joint, 122 rad/s in the instant of the blow and
/// still a moment later, had braked evenly and turned by a radian; it had turned by a tenth of a
/// milliradian. What lay on it was torn along, ADR-0152.)
fn as_it_went(a: DVec3, (then, now): (DVec3, DVec3), went: DVec3, dt: f64) -> DVec3 {
    let least = ((now - then).length() / dt).min((now * dt - went).length() * 2.0 / (dt * dt));
    a.clamp_length_max(least)
}

impl ImplicitSolver {
    /// Changes the time step to `dt` (split into the solver's substeps) and re-linearises.
    /// The history is rebuilt for the new step from the current velocities and the last
    /// accelerations (x₋ = x − h·v + h²/2·a), so BDF2 continues a decelerating motion
    /// instead of restarting it as uniform (which would make or lose energy).
    pub fn set_time_step(&mut self, structure: &Structure, dt: f64) {
        let h = dt / f64::from(self.substeps);
        #[allow(clippy::float_cmp)] // the very same step: nothing to do
        if h == self.h {
            return;
        }
        // (What the last step did, as below. After an impact the history says "at rest" and
        // the accelerations are of all forces but the contacts': a bench's joint pressed by
        // a holdfast seemed to fly off at 4,760 m/s².)
        let (v, w) = (&self.previous_v, &self.previous_w);
        let then = Before::from((v, w, &self.previous_x, &self.previous_q));
        self.rebuild(structure, h, self.h, &then);
    }

    /// Goes back from substeps to the whole step `dt` they made up, over which the nodes'
    /// velocities changed from `then` (and turning ones). The last substep's acceleration
    /// is carried on only as far as it lasted: no further than the velocities' true change
    /// over the step. A light joint quivering in a crash (17,700 m/s² for an instant) was
    /// said to have come 2.5 m in the last step, and its bench was given 10 MJ (ADR-0131).
    pub(crate) fn end_substeps(&mut self, s: &Structure, dt: f64, then: &Before) {
        let h = dt / f64::from(self.substeps);
        #[allow(clippy::float_cmp)] // one substep: its history is the step's own
        if h == self.h {
            return;
        }
        self.rebuild(s, h, h, then);
    }

    /// The history of a motion for steps of `h`, with the last accelerations as far as the
    /// velocities have changed since `then`, `dt` ago, and as the way since then allows.
    fn rebuild(&mut self, s: &Structure, h: f64, dt: f64, then: &Before) {
        self.h = h;
        self.work.beta = self.beta();
        self.refactor_later(s);
        for i in 0..s.node_count() {
            let (mut a, mut alpha) = (self.acceleration[i], self.angular_acceleration[i]);
            // (A member split in the substeps has a node more: its acceleration as it is.)
            if let Some(&(v, w, x, q)) = then.0.get(i) {
                let turned = crate::so3::log(s.orientation[i] * q.conjugate());
                a = as_it_went(a, (v, s.velocity[i]), s.position[i] - x, dt);
                alpha = as_it_went(alpha, (w, s.angular_velocity[i]), turned, dt);
            }
            self.previous_x[i] = s.position[i] - s.velocity[i] * h + a * (0.5 * h * h);
            self.previous_v[i] = s.velocity[i] - a * h;
            let back = -s.angular_velocity[i] * h + alpha * (0.5 * h * h);
            self.previous_q[i] = crate::so3::exp(back) * s.orientation[i];
            self.previous_w[i] = s.angular_velocity[i] - alpha * h;
        }
    }
}

/// The state of a one-node body at the start of a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeState {
    position: DVec3,
    orientation: DQuat,
    velocity: DVec3,
    angular_velocity: DVec3,
    previous: (DVec3, DVec3, DQuat, DVec3),
    acceleration: (DVec3, DVec3),
    loads: [DVec3; 4],
    /// Where the energy guard saw the last step end (`step.rs`'s snapshot), if it did: the
    /// guard holds the contacts found at a step's start to what the last step left in them
    /// only where the bodies are where it ended. Not put back, a step redone in substeps (a
    /// box turning fast, `world/turn.rs`) saw its body elsewhere than the redone attempt's end
    /// and held its contacts to nothing: the energy they were found with became motion. A
    /// pole's contacts found holding 2.5 GJ, against the 81 kJ the last step left in them,
    /// threw it at 1,254 m/s (G2.9, ADR-0005).
    end: Option<(DVec3, DQuat)>,
}

impl NodeState {
    /// The state of node 0 of `s` and its solver, if the structure is a single node.
    pub fn of(s: &Structure, solver: &ImplicitSolver) -> Option<Self> {
        let end = &solver.snapshot;
        (s.node_count() == 1 && s.element_count() == 0).then(|| Self {
            position: s.position[0],
            orientation: s.orientation[0],
            velocity: s.velocity[0],
            angular_velocity: s.angular_velocity[0],
            previous: (
                solver.previous_x[0],
                solver.previous_v[0],
                solver.previous_q[0],
                solver.previous_w[0],
            ),
            acceleration: (solver.acceleration[0], solver.angular_acceleration[0]),
            loads: [
                solver.previous_load[0],
                solver.previous_torque[0],
                solver.given[0][0],
                solver.given[1][0],
            ],
            end: (end.end_x.first().copied()).zip(end.end_q.first().copied()),
        })
    }

    /// The node's orientation.
    pub fn orientation(&self) -> DQuat {
        self.orientation
    }

    /// Puts the state back.
    pub fn restore(&self, s: &mut Structure, solver: &mut ImplicitSolver) {
        s.position[0] = self.position;
        s.orientation[0] = self.orientation;
        s.velocity[0] = self.velocity;
        s.angular_velocity[0] = self.angular_velocity;
        (
            solver.previous_x[0],
            solver.previous_v[0],
            solver.previous_q[0],
            solver.previous_w[0],
        ) = self.previous;
        (solver.acceleration[0], solver.angular_acceleration[0]) = self.acceleration;
        [
            solver.previous_load[0],
            solver.previous_torque[0],
            solver.given[0][0],
            solver.given[1][0],
        ] = self.loads;
        let end = &mut solver.snapshot;
        end.end_x.clear();
        end.end_q.clear();
        if let Some((x, q)) = self.end {
            end.end_x.push(x);
            end.end_q.push(q);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structure::section::{STEEL_S235, Section};
    use crate::structure::shapes::cantilever;
    use crate::structure::{Scheme, statics};

    const DT: f64 = 1.0 / 60.0;

    /// A bar's end at rest under a push that a contact carries (which its accelerations leave out)
    /// is at rest in shorter steps too: its history has it where it is.
    #[test]
    fn a_pressed_joint_at_rest_did_not_come_flying() {
        let mut s = cantilever(1.0, 4, Section::round_tube(0.05, 0.003), STEEL_S235);
        s.load[4] = DVec3::NEG_Y * 500.0;
        statics::nonlinear(&mut s, 50);
        s.load[4] = DVec3::ZERO;
        let mut solver = ImplicitSolver::new(&s, Scheme::Bdf2, DT, 1);
        solver.reset_history(&s);
        assert!(solver.acceleration[4].length() > 100.0, "its spring pushes");
        solver.set_time_step(&s, DT / 2.0);
        assert!((solver.previous_x[4] - s.position[4]).length() < 1e-12);
        assert!(solver.previous_v[4].length() < 1e-12);
    }

    /// The matrix left for later is the one made at once, bit for bit, wherever the bar has gone
    /// meanwhile, and making it leaves the bar where it is.
    #[test]
    fn a_matrix_made_later_is_the_same() {
        let mut s = cantilever(1.0, 4, Section::round_tube(0.05, 0.003), STEEL_S235);
        s.position[3] += DVec3::Y * 0.01;
        let mut later = ImplicitSolver::new(&s, Scheme::Bdf2, DT, 1);
        later.set_time_step(&s, DT / 2.0);
        let mut at_once = later.clone();
        at_once.refactor_due(&mut s);
        s.position[4] += DVec3::Y * 0.02;
        s.orientation[2] = DQuat::from_xyzw(0.6, 0.0, 0.0, 0.8);
        let there = (s.position.clone(), s.orientation.clone());
        later.refactor_due(&mut s);
        assert_eq!((s.position.clone(), s.orientation.clone()), there);
        for solver in [&mut later, &mut at_once] {
            solver.update_turns(&s);
            solver.solve_units([4, 9].into_iter());
        }
        assert_eq!(
            later.response(&[2, 4, 9], 4),
            at_once.response(&[2, 4, 9], 4)
        );
        assert_eq!(later.factor_position, at_once.factor_position);
    }

    /// Back in whole steps, a joint that quivered in the last substep has moved no further than it
    /// did; one that braked throughout brakes on.
    #[test]
    fn an_instants_acceleration_is_not_a_whole_steps() {
        let s = cantilever(1.0, 4, Section::round_tube(0.05, 0.003), STEEL_S235);
        let then = Before::of(&s);
        let mut solver = ImplicitSolver::new(&s, Scheme::Bdf2, DT, 1);
        solver.set_time_step(&s, DT / 2.0);
        solver.acceleration[4] = DVec3::Y * 17_700.0;
        solver.end_substeps(&s, DT, &then);
        assert!((solver.previous_x[4] - s.position[4]).length() < 1e-12);

        let mut braked = s.clone();
        braked.velocity[4] = DVec3::NEG_Y * 0.5;
        braked.position[4] += DVec3::NEG_Y * (0.25 * DT);
        solver.set_time_step(&braked, DT / 2.0);
        solver.acceleration[4] = DVec3::NEG_Y * (0.5 / DT);
        solver.end_substeps(&braked, DT, &then);
        assert!(solver.previous_v[4].length() < 1e-12, "at rest a step ago");
    }

    /// A joint struck and stopped again within a step was, a step ago, where it was: it did not
    /// brake evenly from the blow's speed.
    #[test]
    fn a_struck_joint_that_stopped_at_once_went_nowhere() {
        let mut s = cantilever(1.0, 4, Section::round_tube(0.05, 0.003), STEEL_S235);
        let mut solver = ImplicitSolver::new(&s, Scheme::Bdf2, DT, 1);
        s.angular_velocity[4] = DVec3::Y * 122.0;
        s.velocity[4] = DVec3::Y * 3.0;
        let then = Before::of(&s);
        solver.set_time_step(&s, DT / 2.0);
        (s.angular_velocity[4], s.velocity[4]) = (DVec3::ZERO, DVec3::ZERO);
        (solver.angular_acceleration[4], solver.acceleration[4]) =
            (DVec3::NEG_Y * 1e5, DVec3::NEG_Y * 1e5);
        solver.end_substeps(&s, DT, &then);
        assert!((solver.previous_x[4] - s.position[4]).length() < 1e-12);
        assert!(solver.previous_q[4].angle_between(s.orientation[4]) < 1e-7);
        assert!(solver.previous_w[4].length() < 1e-9 && solver.previous_v[4].length() < 1e-9);
    }
}
