//! A character on its feet (G1.3g; G1.4a): standing, stepping, in the air or in the water,
//! each made as a pose in the frame of its feet (`pose.rs`), a change smoothed by
//! inertialization. Stopping ends in the step that brings the feet beside each other (people
//! stop within about a step: Ridge et al. 2013); no steps in place after it unless a foot
//! stands well off where it would, or the body has turned across it (`stop.rs`).

use super::aloft::{REACH, TAKE_OFF, tilted};
use super::facing::{self, STILL};
use super::feet::{self, Foot, Ground, Through};
use super::pose::{Ankles, Mode, Pose};
use super::{State, gait, hips, rushing, stop, upper};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones;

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
/// The fastest the stopping steps go (m/s): as it walked, so the last step keeps its time.
const STOP_PACE: f64 = 3.0;
/// How much quicker than walked steps are taken in place: pivoting, in about 0.3 s each.
const PIVOTING: f64 = 2.6;
/// Slowing faster than this, it is braking to a stop, not walking more slowly (m/s²).
const BRAKING: f64 = 0.5;
/// How long the arms take to change carriage walking to running (s): within a step.
const CARRIAGE: f64 = 0.15;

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
        self.upright = Some(up);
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
            // push is given in a tick; nothing on the ground speeds it up so). Rising: landing
            // stops a fall as suddenly, and read as a leap it hung in the air for 0.15 s more.
            self.leapt = climb.min(climb - self.climb) > TAKE_OFF;
            let sinking = (self.climb - climb) / span;
            self.sinking += (sinking - self.sinking) * (FOLLOW * span).min(1.0);
            self.climb = climb;
            self.slowing.seen(seen.reject_from(up), span);
        }
        self.centre = centre;
        let along = self.velocity - up * self.velocity.dot(up);
        let speed = along.length();
        // What takes the attention (`facing.rs`), and the head/trunk/pelvis turned to it.
        let (want, deadband) = self.attention(up, speed, along, centre);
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
        let bones = drawn.bones(&base, forward, up, &self.soles);
        let bones = self.reach_out(bones, (up, forward), dt, ground);
        let bones = self.steady_out(bones, (up, forward), dt);
        let bones = self.wield_out(bones, (up, forward), dt);
        let mut bones = self.work_out(bones, (up, forward), dt);
        // (A blow is as fast as it is: it goes by the clock, with what it strikes.)
        let blow = self.swing.is_some() || self.wield.drawn.is_some();
        if !self.last.is_empty() && self.rising.is_none() && !blow {
            rushing::no_faster(&mut bones, &rushing::joints(&self.last), dt);
        }
        bones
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
    ) -> (Mode, Frame64, [DQuat; 14], Ankles) {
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
        if let Some(aloft) = self.aloft(
            (root, turns),
            &spots,
            &ground_at,
            (up, forward, speed, dt),
            ground,
        ) {
            return aloft;
        }
        let rest = spots.map(level);
        let fresh = self.feet.is_none();
        if fresh {
            // Down from the air or water on both feet: a stride begins anew.
            (self.stepping, self.stopping) = (false, false);
            if self.mode == Mode::Airborne {
                // Or from a stride's flight, goes on.
                let gait = gait::at(speed);
                let lands = self.leap.strides(&spots, &level, &gait, (along, forward));
                if let Some((feet, phase)) = lands {
                    (self.feet, self.phase, self.stepping) = (Some(feet), phase, true);
                }
                self.leap.lands();
            }
        }
        let gave = self.leap.gives(dt);
        let feet = self
            .feet
            .get_or_insert_with(|| rest.map(|(g, n)| Foot::planted(g, n, forward)));
        // (Off by its way over the ground: a foot beside a log is not off by the log's height.)
        let near: [_; 2] = std::array::from_fn(|k| {
            let (g, n) = rest[k];
            (g + up * (level(feet[k].plant).0 - g).dot(up), n)
        });
        let settled = stop::settled(feet, &near);
        let strayed = stop::strayed(feet, &near, speed, forward, up);
        // Braking, the feet once down where the body will stop stay there while it comes to rest
        // over them (`stop.rs`): the last step is part of the stop, none comes after it.
        let rests = self.slowing.halt(BRAKING);
        let halt = rests.map(|r| r.0);
        self.halted = stop::halted(feet, &spots, halt, self.halted, (self.ahead, speed > STILL));
        let halt = if speed > STILL {
            halt
        } else {
            self.stopping.then_some(DVec3::ZERO)
        };
        let moving = speed > STILL && !self.halted;
        if self.halted {
            (self.stepping, self.stopping) = (false, false);
        }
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
        } else if self.halted || (!strayed && (settled || !self.stepping)) {
            self.stepping = false;
            (0.0, DVec3::ZERO)
        } else {
            (SHUFFLE, DVec3::ZERO)
        };
        let gait = gait::at(pace.max(SHUFFLE));
        self.carriage += (gait.running - self.carriage) * (dt / CARRIAGE).min(1.0);
        let lean = upper::lean(self.carriage, self.ahead) + self.leap.bends();
        // (The way it is posed this frame: told as standing the frame its last foot lands, the
        // change to standing the next went unsmoothed, a runner's arms dropped at 100 rad/s.)
        let strides = pace > 0.0;
        let facing = aim.normalize_or(forward).dot(forward);
        if strides {
            if !self.stepping {
                // Setting off: a foot lifts at once (half a stride on, the other planted), or
                // it stays behind as the body goes on: the right; into place, the furthest off.
                let off = |s: usize| stop::astray(&feet[s], rest[s].0, forward, up);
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
                    // Steady, a planted foot goes from half its stance ahead of its spot to half behind (nearly: `passed`).
                    let steady =
                        pace * stride_time * (into - feet::passed(f.duty, gait.running, facing));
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
            self.haste += ((if hasty { PIVOTING } else { 1.0 }) - self.haste) * (8.0 * dt).min(1.0);
            // The last step is down as the body comes to rest.
            let last = match rests {
                Some((on, t)) if on.length() < stop::WAITS => {
                    let left = |side: usize| {
                        #[allow(clippy::cast_precision_loss)] // 0 or 1
                        let into = (self.phase - 0.5 * side as f64).rem_euclid(1.0);
                        if feet[side].down {
                            0.0
                        } else {
                            (1.0 - into) * stride_time
                        }
                    };
                    stop::in_time(left(0).max(left(1)), t)
                }
                _ => 1.0,
            };
            let hurry = (hurry * self.haste).min(HURRY).max(last);
            self.phase = (self.phase + dt * hurry * gait.cadence / 2.0).fract();
            let pace = (speed, self.carriage);
            upper::moving(&mut turns, pace, self.phase, lean, self.twist[0]);
        } else {
            upper::standing(&mut turns, lean);
        }
        if let Some(progress) = self.swing {
            upper::swing(&mut turns, progress, self.swing_pitch);
        }
        {
            let tw = self.twist;
            facing::turned(tw, &mut turns);
        }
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
        // Turning on the spot, a foot is set down turned on towards the way it turns to.
        let on = stop::leading(self.turning_to, aim == DVec3::ZERO);
        let turned_on = DQuat::from_axis_angle(up, on);
        let ahead_on = turned_on * forward;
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
            let left = to_land + feet::passed(gait.duty, gait.running, facing) * stride;
            let spot = base.position + turned_on * (spots[side] - base.position);
            // The last step lands where the foot will stand, not where the stride would have it.
            let on = halt.filter(|on| (*on - travel(to_land.max(0.0))).length() < stop::WAITS);
            let landing = feet::shortened(&ground_at, spot, on.unwrap_or_else(|| travel(left)), up);
            lands_in[side] = to_land.max(0.0);
            // A foot down where it will stand stays there; the other comes to it.
            let stays = stop::stays(&feet[side], spots[side], halt);
            if pace > 0.0 && !stays {
                (targets[side], throughs[side]) =
                    feet[side].step(along_stride, &gait, landing, ahead_on, up);
            } else {
                (targets[side], throughs[side]) = feet[side].stays(dt);
            }
        }
        if self.stopping && stop::over(feet, &near, self.stop_up) {
            self.stopping = false;
            self.stepping = false;
        }
        // Each foot rolled over its stride: ankle, sole's normal, way it points (planted: as
        // landed; swinging: from as lifted to the way faced).
        let ankles: Ankles = std::array::from_fn(|side| {
            let (from, to) = if feet[side].down {
                (feet[side].facing, feet[side].facing)
            } else {
                (feet[side].lifted_facing, ahead_on)
            };
            let ((at, n), through) = (targets[side], throughs[side]);
            self.soles[side] = n;
            feet::rolled(side, at, n, from, to, through, feet[side].from_rest)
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
        let sunk = if stepping {
            hips::sunk(self.phase, &gait, facing)
        } else {
            0.0
        };
        let needed = hips::needed(&root, &going, &reached, stepping).max(sunk);
        self.lower_hips(needed, fresh, dt);
        // Stooping to what is held low (`holding.rs`).
        let (stoop, squat, back) = self.stoop(&mut turns, up, forward, dt);
        // (Both follow as springs: together never lower than folded legs hold the hips.)
        let down = (self.drop + squat + gave).min(self.drop.max(super::holding::deepest()));
        root.position -= up * down + forward * back;
        let root = tilted(root, lean + stoop, up, forward);
        let mode = if strides {
            Mode::Stepping
        } else {
            Mode::Standing
        };
        (mode, root, turns, ankles)
    }
}
