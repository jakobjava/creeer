//! A character on its feet (G1.3g; G1.4a): standing, stepping, in the air or in the water,
//! each made as a pose in the frame of its feet (`pose.rs`), a change smoothed by
//! inertialization. Stopping ends in the step that brings the feet beside each other (people
//! stop within about a step: Ridge et al. 2013); no steps in place after it unless a foot
//! stands well off where it would, or the body has turned across it (`stop.rs`).

use super::feet::{self, Foot, Ground, Through};
use super::pose::free;
use super::pose::{Mode, Pose};
use super::facing;
use super::{State, gait, hips, skeleton, stop, upper};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::{JUMP_SPEED, bones};

/// Below this speed a person stands (m/s).
const STILL: f64 = 0.15;
/// The speed stepping into place goes at (m/s).
const SHUFFLE: f64 = 0.6;
/// How much faster than its gait a stride may hurry.
const HURRY: f64 = 3.0;
/// How far the hips may crouch before the stride hurries (m).
const CROUCH: f64 = 0.12;
/// How fast the motion's estimates follow the body (1/s).
const FOLLOW: f64 = 10.0;
/// Unmoved this long, the body is still (s): nine ticks.
const STALE: f64 = 0.15;
/// The fastest the stopping steps go (m/s): a free walk.
const STOP_PACE: f64 = 1.4;
/// Slowing faster than this, it is braking to a stop, not walking more slowly (m/s²).
const BRAKING: f64 = 0.5;
/// How long the arms take to change carriage walking to running (s): within a step.
const CARRIAGE: f64 = 0.15;
/// Further below the feet than this, the ground is not stood on (m): in the air, or on
/// something unknown as ground (a crate): the feet stand at the body's height.
const REACH: f64 = 0.3;
/// Water this deep at the body's centre and it treads water (m).
const SWIMS: f64 = 0.4;
/// The ankles' height above the soles (m): the model's at rest.
const ANKLE_HEIGHT: f64 = 0.111;
/// Rising faster than this it has jumped (m/s): half a jump's speed.
const TAKE_OFF: f64 = 0.5 * JUMP_SPEED;
/// The feet's level this far above the ground has left it (m).
const LIFT_OFF: f64 = 0.03;
/// Gathering speed downward faster than this, it falls freely (m/s²): half of gravity.
const FREE_FALL: f64 = 0.5 * 9.806_65;
/// The ankles drawn up and forward at the top of a flight (m, in the body's frame).
const TUCK: DVec3 = DVec3::new(0.0, 0.12, 0.08);

impl State {
    /// The bones standing, walking, running, in the air or in the water.
    pub(super) fn stand(
        &mut self,
        centre: DVec3,
        orientation: DQuat,
        dt: f64,
        ground: &dyn Ground,
    ) -> Vec<Frame64> {
        let up = orientation * DVec3::Y;
        let before = self.velocity;
        let moved = centre - self.centre;
        // The body's motion measured over the time since it was last seen to move: drawn faster
        // than the simulation ticks, the same place comes several frames running and then a
        // whole tick's move at once (as frame-to-frame it would look still, then fast). Unmoved
        // for longer than a tick could take, it is still.
        self.unseen += dt;
        let span = if moved != DVec3::ZERO || self.unseen > STALE {
            std::mem::take(&mut self.unseen)
        } else {
            0.0
        };
        if span > 0.0 {
            let seen = moved / span;
            self.velocity += (seen - self.velocity) * (FOLLOW * span).min(1.0);
            let climb = seen.dot(up);
            // A jump: the body rising faster by half a jump's speed at once (the simulation's
            // push is given in a tick; nothing on the ground speeds it up so).
            self.leapt = climb - self.climb > TAKE_OFF;
            let sinking = (self.climb - climb) / span;
            self.sinking += (sinking - self.sinking) * (FOLLOW * span).min(1.0);
            self.climb = climb;
        }
        self.centre = centre;
        let along = self.velocity - up * self.velocity.dot(up);
        let speed = along.length();
        // What takes the attention: where the eyes look (one's own body, first or third
        // person: strafing and backpedalling keep facing the view), else the way travelled,
        // else what is held (past a deadband: within it the arms reach aside). `facing.rs`
        // turns head, trunk and pelvis to it within their twists and rates.
        let seen = self.looking.is_some_and(|w| w.reject_from(up).length_squared() > 1e-12);
        let (want, deadband) = if seen {
            (self.looking, 0.0)
        } else if speed > STILL {
            (Some(along), 0.0)
        } else if let Some(load) = self.held.filter(|_| self.holding) {
            (Some(load.held() - centre), facing::LOAD_DEADBAND)
        } else {
            (None, 0.0)
        };
        self.face(up, want, speed, deadband, dt);
        let forward =
            (self.heading - up * self.heading.dot(up)).normalize_or(orientation * DVec3::Z);
        if span > 0.0 {
            let ahead = (self.velocity - before).dot(forward) / span;
            self.ahead += (ahead - self.ahead) * (FOLLOW * span).min(1.0);
        }
        let turn = DQuat::from_rotation_arc(DVec3::Y, up);
        // About up by the signed angle from the model's forward to the heading (an arc between two
        // opposite directions could turn about any axis).
        let faces = turn * DVec3::Z;
        let angle = creeer_math::det::atan2(faces.cross(forward).dot(up), faces.dot(forward));
        let yaw = DQuat::from_axis_angle(up, angle);
        let rotation = (yaw * turn).normalize();
        let base = Frame64::new(centre - up * creeer_sim::character::heights().0, rotation);
        let (mode, root, turns, ankles) = self.pose(base, up, forward, speed, along, dt, ground);
        let transition = mode != self.mode;
        self.mode = mode;
        let local = Pose::local(&base, root, turns, ankles);
        // Leaving the ground, the feet go with the body the moment it goes (a jump is a push the
        // simulation gives at once).
        let carry = if matches!(mode, Mode::Airborne | Mode::Swimming) {
            moved
        } else {
            DVec3::ZERO
        };
        let drawn = self.smoother.draw(local, transition, dt, carry);
        let bones = drawn.bones(&base, forward, up);
        self.reach_out(bones, (up, forward), dt, ground)
    }

    /// What the body does now, and its pose in the world: the pelvis, the joints' turns and the
    /// ankles with their soles' normals.
    #[allow(clippy::too_many_arguments)]
    fn pose(
        &mut self,
        base: Frame64,
        up: DVec3,
        forward: DVec3,
        speed: f64,
        along: DVec3,
        dt: f64,
        ground: &dyn Ground,
    ) -> (Mode, Frame64, [DQuat; 14], [(DVec3, DVec3, DVec3); 2]) {
        let mut root = base;
        let mut turns = [DQuat::IDENTITY; 14];
        let joints = bones::joints();
        // Where each foot stands still: under its ankle at rest.
        let spots = [7, 13].map(|j| {
            let a = joints[j].2;
            root.transform_point(DVec3::new(a.x, 0.0, a.z))
        });
        // The ground within reach under a point; with nothing to stand on within reach, the feet
        // stand as if on the level at the body's feet.
        let ground_at = |p: DVec3| {
            ground.under(p + up * 0.5, up).filter(|(g, n)| {
                let lift = (*g - p).dot(up);
                lift > -REACH && lift < REACH && n.dot(up) > 0.0
            })
        };
        let level = |p: DVec3| ground_at(p).unwrap_or((p, up));
        if ground.depth(self.centre) > SWIMS {
            self.feet = None;
            upper::treading(&mut turns, self.time);
            { let tw = self.twist; facing::turned(tw, &mut turns); }
            let ankles = free(
                root,
                |side, t| {
                    let s = creeer_math::det::sin(
                        std::f64::consts::TAU * 0.8 * t + std::f64::consts::PI * side,
                    );
                    DVec3::new(0.0, 0.3, 0.15 * s)
                },
                self.time,
                up,
                forward,
            );
            return (Mode::Swimming, root, turns, ankles);
        }
        // How far the feet's level is above the ground under the body.
        let clear = ground
            .under(base.position + up * 0.5, up)
            .filter(|(_, n)| n.dot(up) > 0.0)
            .map_or(f64::INFINITY, |(g, _)| (base.position - g).dot(up));
        let beyond = clear > REACH && spots.iter().all(|&s| ground_at(s).is_none());
        // In the air: moving with nothing within reach underfoot; or pushed off the ground
        // rising as a jump leaves it; and from either, as long as it falls freely below.
        let flying = (beyond && speed > STILL)
            || self.leapt
            || (self.climb > TAKE_OFF && clear > LIFT_OFF)
            || (self.mode == Mode::Airborne && clear > LIFT_OFF && self.sinking > FREE_FALL);
        if flying {
            if self.mode != Mode::Airborne {
                // Leaving the ground it falls freely from then on: the push that sent it up
                // is not a fall slowing (measured, the leap would read so for 0.2 s).
                self.sinking = 2.0 * FREE_FALL;
                self.flight = self.climb;
            }
            self.flight -= 2.0 * FREE_FALL * dt;
            self.feet = None;
            upper::airborne(&mut turns);
            { let tw = self.twist; facing::turned(tw, &mut turns); }
            // Legs drawn up at the top of a flight, down at leaving and meeting again.
            let rise = (self.flight / JUMP_SPEED).clamp(-1.0, 1.0);
            let tuck = (1.0 - rise * rise) * (1.0 - rise * rise);
            let ankles = free(root, |_, _| TUCK * tuck, self.time, up, forward);
            return (Mode::Airborne, root, turns, ankles);
        }
        let rest = spots.map(level);
        let fresh = self.feet.is_none();
        if fresh {
            // Down from the air or water on both feet: a stride begins anew.
            (self.stepping, self.stopping) = (false, false);
        }
        let feet = self
            .feet
            .get_or_insert_with(|| rest.map(|(g, n)| Foot::planted(g, n, forward)));
        let (settled, strayed) = (
            stop::settled(feet, &rest),
            stop::strayed(feet, &rest, speed, forward, up),
        );
        let moving = speed > STILL;
        if moving {
            self.stopping = false;
            // Braking, the stride keeps its time, steps shortened to where the body stops
            // (`travel` below): people stop in a step or so at about their pace (Ridge et al.).
            if self.ahead > -BRAKING || speed > self.pace {
                self.pace = speed;
            }
        } else if self.stepping && !self.stopping {
            // Stopping: the stride goes on, slowing, until the swinging foot lands beside the other.
            self.stopping = true;
            self.stop_up = [false; 2];
        }
        if self.stopping {
            stop::track(&mut self.stop_up, feet);
        }
        let (pace, aim) = if moving {
            (self.pace, along)
        } else if self.stopping {
            // The last steps walked, both feet down between them.
            (self.pace.clamp(SHUFFLE, STOP_PACE), DVec3::ZERO)
        } else if !strayed && (settled || !self.stepping) {
            self.stepping = false;
            (0.0, DVec3::ZERO)
        } else {
            (SHUFFLE, DVec3::ZERO)
        };
        let gait = gait::at(pace.max(SHUFFLE));
        self.carriage += (gait.running - self.carriage) * (dt / CARRIAGE).min(1.0);
        let lean = upper::lean(self.carriage, self.ahead);
        if pace > 0.0 {
            if !self.stepping {
                // Setting off: a foot lifts at once (half a stride on, the other planted), or
                // it stays behind as the body goes on: the right; into place, the furthest off.
                let off = |s: usize| (feet[s].plant - rest[s].0).length();
                let first = if moving {
                    0
                } else {
                    usize::from(off(1) > off(0))
                };
                #[allow(clippy::cast_precision_loss)] // 0 or 1
                let half = 0.5 * first as f64;
                self.phase = (gait.duty + half).fract();
                self.stepping = true;
                for f in feet.iter_mut() {
                    f.duty = gait.duty;
                }
                    feet[first].from_rest = true;
            }
            // A planted foot left further behind than a steady stride (setting off, speeding
            // up) hurries the stride, as people take quick steps then.
            let stride_time = 2.0 / gait.cadence;
            let mut late = 0.0f64;
            for (side, (f, s)) in feet.iter().zip(&spots).enumerate() {
                #[allow(clippy::cast_precision_loss)] // 0 or 1
                let into = (self.phase - 0.5 * side as f64).rem_euclid(1.0);
                // (Braking, feet land short on purpose: the stride does not hurry for them.)
                if f.down && into < f.duty && aim != DVec3::ZERO && self.ahead > -BRAKING {
                    // Steady, a planted foot goes from half its stance ahead of its spot to half behind.
                    let steady = pace * stride_time * (into - 0.5 * f.duty);
                    let behind = (*s - f.plant).dot(aim) / pace.max(1e-9);
                    late = late.max(behind - steady - 0.03);
                }
            }
            late = late.max(self.drop - CROUCH);
            let step = gait.step_length(pace.max(SHUFFLE));
            let hurry = (1.0 + 4.0 * late.max(0.0) / step).min(HURRY);
            // Stepping in place (settling, turning round: `stop.rs`), small quick steps,
            // eased in so the stride's rate never jumps (a hand's swing with it).
            let hasty = aim == DVec3::ZERO && !moving && !self.stopping;
            self.haste += ((hasty.then_some(2.0)).unwrap_or(1.0) - self.haste) * (8.0 * dt).min(1.0);
            let hurry = (hurry * self.haste).min(HURRY);
            self.phase = (self.phase + dt * hurry * gait.cadence / 2.0).fract();
            upper::moving(&mut turns, &gait, speed, self.carriage, self.phase, lean);
        } else {
            upper::standing(&mut turns, lean);
        }
        if let Some(progress) = self.swing {
            upper::swing(&mut turns, progress);
        }
        { let tw = self.twist; facing::turned(tw, &mut turns); }
        let stride = 2.0 / gait.cadence;
        let mut targets = [(DVec3::ZERO, up); 2];
        let mut throughs = [Through::Stance(0.5); 2];
        let mut lands_in = [0.0; 2];
        // Where the body will be `t` from now, braking no further than it stops.
        let brake = (-self.ahead).max(0.0);
        let travel = |t: f64| {
            let s = aim.length();
            if s > 0.0 && brake > 0.0 {
                let t = t.min(s / brake);
                aim * (t - 0.5 * brake * t * t / s)
            } else {
                aim * t
            }
        };
        for side in 0..2 {
            #[allow(clippy::cast_precision_loss)] // 0 or 1
            let along_stride = (self.phase - 0.5 * side as f64).rem_euclid(1.0);
            // To where it lands, half its ground time on: in the air, time to landing; just
            // landed, the time since, counted back.
            let f = &feet[side];
            let swinging = along_stride >= if f.down { f.duty } else { f.lift_at };
            let to_land = if swinging {
                (1.0 - along_stride) * stride
            } else {
                -along_stride * stride
            };
            let left = to_land + 0.5 * gait.duty * stride;
            let landing = feet::shortened(&ground_at, spots[side], travel(left), up);
            lands_in[side] = to_land.max(0.0);
            if pace > 0.0 {
                (targets[side], throughs[side]) =
                    feet[side].step(along_stride, &gait, landing, forward, up);
            } else {
                targets[side] = (feet[side].plant, feet[side].normal);
            }
        }
        if self.stopping && stop::over(feet, &rest, self.stop_up) {
            self.stopping = false;
            self.stepping = false;
        }
        // Each foot rolled over its stride: ankle, sole's normal, way it points (planted: as
        // landed; swinging: from as lifted to the way faced).
        let ankles: [(DVec3, DVec3, DVec3); 2] = std::array::from_fn(|side| {
            if pace > 0.0 && self.stepping {
                let (from, to) = if feet[side].down {
                    (feet[side].facing, feet[side].facing)
                } else {
                    (feet[side].lifted_facing, forward)
                };
                feet::rolled(
                    side,
                    targets[side].0,
                    targets[side].1,
                    from,
                    to,
                    throughs[side],
                    feet[side].from_rest,
                )
            } else {
                (
                    targets[side].0 + targets[side].1 * ANKLE_HEIGHT,
                    targets[side].1,
                    feet[side].facing,
                )
            }
        });
        let reached = std::array::from_fn(|side| hips::Reached {
            ankle: ankles[side].0,
            through: throughs[side],
            aimed: feet[side].aimed,
            lands_in: lands_in[side],
        });
        let going = hips::Going {
            up,
            forward,
            along,
            ahead: self.ahead,
        };
        let stepping = pace > 0.0 && self.stepping;
        let needed = hips::needed(&root, &going, &reached, stepping).max(0.0);
        self.lower_hips(needed, fresh, dt);
        // Stooping to what is held low (`holding.rs`).
        let (stoop, squat) = self.stoop(&mut turns, up, forward, dt);
        root.position -= up * (self.drop + squat);
        // The trunk leans about the hips, so the legs keep their reach.
        let hips = 0.5 * (joints[skeleton::HIP[0]].2 + joints[skeleton::HIP[1]].2);
        let at = root.transform_point(hips);
        let tilt = DQuat::from_axis_angle(up.cross(forward).normalize_or(DVec3::X), lean + stoop);
        root.rotation = (tilt * root.rotation).normalize();
        root.position = at - root.rotation * hips;
        let mode = if self.stepping {
            Mode::Stepping
        } else {
            Mode::Standing
        };
        (mode, root, turns, ankles)
    }
}
