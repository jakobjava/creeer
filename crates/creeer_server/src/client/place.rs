//! Direct spatial holding of what the hands carry (ADR-0036 redesign): held along the view ray
//! from an upper-chest origin (`HOLD_ORIGIN_DROP` below the standing eyes) at a scroll-controlled
//! distance with live clearance so long beams never poke into the camera. Orientation is one
//! world-space quaternion (`Q` + mouse/wheel, `Z` 90° roll, `R` stand/lay, `Ctrl` lock, `H` brace).

use super::Connection;
use super::hold::heading;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::{EntityId, Kind, Shape as NetShape};
use creeer_net::message::Hold;
use creeer_sim::{carry, reach, solid::SolidBody};

/// How far below the standing eyes the spatial hold ray starts (m: lower-chest / upper-elbow
/// height, so carried items stay naturally below the horizon instead of shoved in the face).
pub const HOLD_ORIGIN_DROP: f64 = 0.40;
/// Closest hold distance from the hold origin (m).
pub const MIN_HOLD_DIST: f64 = 0.38;
/// Minimum clearance between the held part's near surface and the hold origin along the view (m).
pub const CLEAR_OF_EYES: f64 = 0.26;
/// Maximum hold distance for compact handheld items (sticks, stones; m).
pub const HANDHELD_MAX_DIST: f64 = 0.72;
/// Bounding radius (m) above which a carried part gets full placing scroll reach.
const LONG_PART_RADIUS: f64 = 0.75;

impl Connection {
    /// The hold ray origin (upper chest, relative to the standing avatar) and local planet `up`.
    pub fn hold_origin(&self) -> Option<(DVec3, DVec3)> {
        let avatar = self.avatar()?;
        let up = avatar.position.normalize();
        let origin = reach::eye(avatar.position, up) - up * HOLD_ORIGIN_DROP;
        Some((origin, up))
    }

    /// Hold ray origin for a given camera `forward`: upper chest when carrying level (below the
    /// horizon), blending smoothly up to the standing eye when pitching downward. Anchored strictly
    /// to the standing avatar (never to the animated stooping `self.eyes`) so carrying and picking
    /// up off the ground can never feed back into stooping.
    pub fn hold_ray_origin(&self, forward: DVec3) -> Option<(DVec3, DVec3)> {
        let avatar = self.avatar()?;
        let up = avatar.position.normalize();
        let eye = reach::eye(avatar.position, up);
        let carry_origin = eye - up * HOLD_ORIGIN_DROP;
        let down = (-forward.dot(up)).clamp(0.0, 1.0);
        let aim_share = (down * 2.0).clamp(0.0, 1.0);
        Some((carry_origin.lerp(eye, aim_share), up))
    }

    /// Whether what is held takes both hands: the shared rule (`carry::two_hands` on its
    /// bounding radius and mass), or as the server told this grab held. A part taken at its
    /// balance point can still be told one-handed at this instant, before its first steered
    /// hold flips it — every caller (the across-turn here, the client's one-hand diagonal)
    /// asks this one question, so they can never disagree.
    pub fn hold_two_handed(&self) -> bool {
        if !self.own_carried().is_some_and(|c| c.one_hand) {
            return true;
        }
        let Some(load) = self.own_load() else {
            return false;
        };
        let Some(corners) = self.corners(load) else {
            return false;
        };
        let radius = corners.iter().map(|c| c.length()).fold(0.0, f64::max);
        let mass = match self.kinds.get(&load) {
            Some(Kind::Body(_, m)) => m.mass,
            Some(Kind::Solid(s)) => s.matter.mass,
            _ => 0.0,
        };
        carry::two_hands(radius, mass)
    }

    /// Initial `(orientation, distance)` for a newly grabbed part: keeps its exact horizontal
    /// heading and roll while leveling any pitch tilt (or squaring upright if grabbed standing),
    /// and brings compact items comfortably into hand reach (instead of floating 1.4 m away at
    /// ground-pickup distance while forcing full arm lockout and stooping).
    ///
    /// A two-hand part lying end-on to the holder (its long axis along the holder→part line,
    /// the way it was aimed at and taken) is turned across both hands here — the one place,
    /// shared by the game client and scripted builders — and a two-hand carry starts at the
    /// skeleton's own carrying distance (`carry::held` from the chest), so a fresh grab is
    /// within the drawn arms' reach instead of on its own axis ~1 m out. Scrolling out to
    /// placing reach remains the player's choice.
    pub fn initial_hold(&self) -> Option<(DQuat, f64)> {
        let load = self.own_load()?;
        let (origin, up) = self.hold_origin()?;
        let avatar = self.avatar()?;
        let pose = self.poses().get(&load).copied()?;
        let q = pose.orientation.normalize();
        // The holder→part line level with `up`: the heading the part was taken along.
        let heading = (pose.position - origin).reject_from(up).try_normalize();
        let (orientation, max_init) = if let Some(corners) = self.corners(load) {
            let local_long = long_axis(&corners);
            let world_long = (q * local_long).normalize();
            let upright = world_long.dot(up).abs() > 0.707;
            let target = if upright {
                up * world_long.dot(up).signum()
            } else {
                world_long.reject_from(up).normalize_or(world_long)
            };
            let mut turn = (DQuat::from_rotation_arc(world_long, target) * q).normalize();
            let radius = corners.iter().map(|c| c.length()).fold(0.0, f64::max);
            #[allow(clippy::cast_precision_loss)] // corners
            let mean = corners.iter().sum::<DVec3>() / corners.len().max(1) as f64;
            // A beam, not a near-cube (half-length > 3x cross-section standoff).
            let (half_long, cross) = corners.iter().fold((0.0f64, 0.0f64), |(half, cross), c| {
                let off = *c - mean;
                let along = off.dot(local_long);
                (
                    half.max(along.abs()),
                    cross.max((off - local_long * along).length()),
                )
            });
            let two_hands = self.hold_two_handed();
            if two_hands
                && !upright
                && half_long > 3.0 * cross
                && let Some(heading) = heading
            {
                let flat = (turn * local_long).normalize();
                if flat.dot(heading).abs() > 0.75 {
                    let across = up.cross(heading).normalize_or(flat);
                    let target = if flat.dot(across) < 0.0 {
                        -across
                    } else {
                        across
                    };
                    turn = (DQuat::from_rotation_arc(flat, target) * turn).normalize();
                }
            }
            // Compact sticks/stones/blocks come into bent-elbow reach (~0.50 m); a two-hand
            // carry starts at `carry::held` so the drawn arms reach it.
            let comfortable = (0.50 + 0.35 * (radius - 0.6).max(0.0)).clamp(MIN_HOLD_DIST, 1.15);
            let max_init = match (two_hands, heading) {
                (true, Some(facing)) => (carry::held(avatar.position, up, facing) - origin)
                    .length()
                    .clamp(MIN_HOLD_DIST, comfortable),
                _ => comfortable,
            };
            (turn, max_init)
        } else {
            (q, 0.52)
        };
        let distance = (pose.position - origin)
            .length()
            .clamp(MIN_HOLD_DIST, max_init);
        Some((orientation, distance))
    }

    /// Maximum scroll-wheel hold distance for the currently carried part: real arm reach for
    /// compact handheld items (sticks, stones), full placing reach for long building timbers.
    pub fn hold_max_distance(&self) -> Option<f64> {
        let load = self.own_load()?;
        let corners = self.corners(load)?;
        let radius = corners.iter().map(|c| c.length()).fold(0.0, f64::max);
        Some(if radius < LONG_PART_RADIUS {
            HANDHELD_MAX_DIST
        } else {
            reach::PLACING
        })
    }

    /// Computes a direct spatial [`Hold`] for what the hands carry: positioned at `distance`
    /// along `view` from the hold origin (expanded cleanly if needed so long parts pointed along
    /// the view clear the camera), oriented at `orientation`, and held steady in world space
    /// when `steady` is true (braced with `H` or while fastening).
    pub fn direct_hold(
        &self,
        view: DQuat,
        orientation: DQuat,
        distance: f64,
        steady: bool,
    ) -> Option<Hold> {
        let load = self.own_load()?;
        let avatar = self.avatar()?;
        let up = avatar.position.normalize();
        let eye = reach::eye(avatar.position, up);
        let corners = self.corners(load)?;
        let turn = orientation.normalize();
        let forward = (view * DVec3::NEG_Z).normalize();
        let (origin, _) = self.hold_ray_origin(forward)?;
        // Horizontal clearance along the view heading so a tall standing post does not get
        // pushed away when looking down at its foot, while a long beam pointed along the view
        // still keeps its near end clear of the eyes.
        let one_hand = self.own_carried().is_some_and(|c| c.one_hand);
        let down = (-forward.dot(up)).clamp(0.0, 1.0);
        // When carrying one-handed and looking up at trees/sky, damp upward pitch so the stick
        // stays comfortably down by your right side instead of rising into your face.
        let aim_dir = if one_hand && forward.dot(up) > 0.0 {
            let flat = forward.reject_from(up);
            (flat + up * (forward.dot(up) * 0.30)).normalize_or(forward)
        } else {
            forward
        };
        // One-handed sticks ride off to the right of the hip/ribs, so they need less axial push.
        let eye_clear = if one_hand { 0.16 } else { CLEAR_OF_EYES };
        let min_dist = clear_distance(&corners, turn, aim_dir, eye_clear)
            .clamp(MIN_HOLD_DIST, reach::PLACING - 0.05);
        let d = distance.clamp(min_dist, reach::PLACING);
        // One-handed items ride naturally at right elbow/rib height (~1.18 m, 25 cm right)
        // instead of in your face, blending smoothly to centre when looking straight down to place.
        let hand_shift = if one_hand {
            let right = (view * DVec3::X)
                .reject_from(up)
                .normalize_or(view * DVec3::X);
            let share = 1.0 - down;
            (right * 0.25 - up * 0.10) * share
        } else {
            DVec3::ZERO
        };
        let raw_centre = origin + hand_shift + aim_dir * d;
        // Keep the grip point within placing reach of the eyes, matching server `hands.rs`.
        let grip = turn * self.own_carried().map_or(DVec3::ZERO, |c| c.grip);
        let centre = eye + (raw_centre + grip - eye).clamp_length_max(reach::PLACING) - grip;
        Some(Hold {
            offset: centre - avatar.position,
            turn,
            steady,
        })
    }

    /// Toggles `orientation` cleanly between standing upright (long axis along `up`) and lying
    /// level (long axis horizontal across `view`'s heading, cross-section level).
    pub fn hold_stand_or_lay(&self, view: DQuat, orientation: DQuat) -> Option<DQuat> {
        let load = self.own_load()?;
        let up = self.avatar()?.position.normalize();
        let corners = self.corners(load)?;
        let local_long = long_axis(&corners);
        let world_long = (orientation * local_long).normalize();
        let standing = world_long.dot(up).abs() > 0.707;
        if !standing {
            // Stand up: minimal rotation bringing the nearer end of the long axis to `up`.
            let from = if world_long.dot(up) < 0.0 {
                -world_long
            } else {
                world_long
            };
            Some((DQuat::from_rotation_arc(from, up) * orientation).normalize())
        } else {
            // Lay level: preserve horizontal direction if tilted, else lay across the view.
            let h = heading(view, up);
            let across = (h * DVec3::X).reject_from(up).normalize_or(DVec3::X);
            let target_long = world_long.reject_from(up).try_normalize().unwrap_or(across);
            let from = if world_long.dot(target_long) < 0.0 {
                -world_long
            } else {
                world_long
            };
            let laid = (DQuat::from_rotation_arc(from, target_long) * orientation).normalize();
            // Level its cross-section to the nearest quarter-turn about `target_long` so a board
            // laid down from standing doesn't land at a skewed roll angle.
            let local_side = if local_long == DVec3::X {
                DVec3::Y
            } else {
                DVec3::X
            };
            let side = (laid * local_side)
                .reject_from(target_long)
                .normalize_or(up);
            let right = target_long.cross(up).normalize_or_zero();
            let candidates = [up, -up, right, -right];
            let best = candidates
                .into_iter()
                .max_by(|a, b| side.dot(*a).total_cmp(&side.dot(*b)))
                .unwrap_or(up);
            Some((DQuat::from_rotation_arc(side, best) * laid).normalize())
        }
    }

    /// Rolls `orientation` by `angle` (rad) about the held part's own long axis in world space.
    pub fn hold_roll(&self, orientation: DQuat, angle: f64) -> Option<DQuat> {
        let axis = self.hold_long_axis(orientation)?;
        Some((DQuat::from_axis_angle(axis, angle) * orientation).normalize())
    }

    /// The held part's current long axis in world space (unit vector).
    pub fn hold_long_axis(&self, orientation: DQuat) -> Option<DVec3> {
        let load = self.own_load()?;
        let corners = self.corners(load)?;
        Some((orientation * long_axis(&corners)).normalize())
    }

    /// How the held part's long axis currently lies relative to `view` (rad yaw from across the
    /// view's heading, rad tilt up from level): useful for scripts and diagnostics.
    pub fn held_turn(&self, view: DQuat) -> Option<(f64, f64)> {
        let load = self.own_load()?;
        let up = self.avatar()?.position.normalize();
        let q = self.poses().get(&load)?.orientation;
        let axis = q * long_axis(&self.corners(load)?);
        let h = heading(view, up);
        let (across, ahead) = (h * DVec3::X, h * DVec3::NEG_Z);
        let (a, f) = (axis.dot(across), axis.dot(ahead));
        let axis = if a < 0.0 || (a == 0.0 && f < 0.0) {
            -axis
        } else {
            axis
        };
        let yaw = creeer_math::det::atan2(axis.dot(ahead), axis.dot(across));
        let tilt = creeer_math::det::asin(axis.dot(up).clamp(-1.0, 1.0));
        Some((yaw, tilt))
    }

    /// The corners of `id`'s shape about its drawn frame, as this connection knows it.
    fn corners(&self, id: EntityId) -> Option<Vec<DVec3>> {
        Some(match self.kinds.get(&id)? {
            Kind::Body(NetShape::Box(h), _) => box_corners(-*h, *h).to_vec(),
            Kind::Body(NetShape::Sphere(r), _) => DVec3::AXES
                .iter()
                .flat_map(|a| [*a * *r, -*a * *r])
                .collect(),
            Kind::Body(NetShape::Hull(corners), _) => corners.clone(),
            Kind::Structure(frame) => frame.nodes.clone(),
            Kind::Solid(sol) => {
                let mut out = Vec::new();
                if let Some((lo, hi)) = self.solids.get(&id).and_then(SolidBody::bounds) {
                    out.extend(box_corners(lo, hi));
                }
                for p in &sol.pieces {
                    let b = self.solids.get(&EntityId(p.id)).and_then(SolidBody::bounds);
                    out.extend(b.into_iter().flat_map(|(lo, hi)| {
                        box_corners(lo, hi).map(|c| p.local_pos + p.local_turn * c)
                    }));
                }
                (!out.is_empty()).then_some(out)?
            }
            _ => return None,
        })
    }
}

/// The eight corners of an axis-aligned box from `lo` to `hi`.
fn box_corners(lo: DVec3, hi: DVec3) -> [DVec3; 8] {
    std::array::from_fn(|k| {
        DVec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        )
    })
}

/// The axis (in the shape's frame) along which `corners` reach farthest about their middle.
fn long_axis(corners: &[DVec3]) -> DVec3 {
    #[allow(clippy::cast_precision_loss)] // corners
    let mean = corners.iter().sum::<DVec3>() / corners.len().max(1) as f64;
    let spread = |a: DVec3| {
        corners
            .iter()
            .map(|c| (*c - mean).dot(a).abs())
            .fold(0.0, f64::max)
    };
    [DVec3::X, DVec3::Y, DVec3::Z]
        .into_iter()
        .fold((DVec3::X, -1.0), |(best, s), a| {
            let t = spread(a);
            if t > s { (a, t) } else { (best, s) }
        })
        .0
}

/// Least hold distance (m along `aim`) keeping the near surface `eye_clear` m from the hold
/// origin, measured along `aim` so beams pitched down-forward never clip the eyes.
fn clear_distance(corners: &[DVec3], turn: DQuat, aim: DVec3, eye_clear: f64) -> f64 {
    support(corners, turn, -aim) + eye_clear
}

/// How far the shape's `corners`, turned `turn`, reach along `way` from its centre (m).
fn support(corners: &[DVec3], turn: DQuat, way: DVec3) -> f64 {
    corners
        .iter()
        .map(|c| (turn * *c).dot(way))
        .fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::clear_distance;
    use creeer_math::glam::{DQuat, DVec3};

    #[test]
    fn a_beam_pointed_down_forward_clears_the_eyes_along_the_aim() {
        // A 3 m beam (half 1.5 m along x) turned to lie along an aim pitched 45° down:
        // its near end reaches the full half-length back along the aim. (Along the level
        // heading it reaches only ~1.1 m, which let the tip approach the eyes.)
        let corners: Vec<DVec3> = (0..8)
            .map(|k| {
                let s = |b: usize| if k & b == 0 { -1.5 } else { 1.5 };
                DVec3::new(s(1), s(2) * 0.04, s(4) * 0.04)
            })
            .collect();
        let aim = DVec3::new(0.0, -1.0, 1.0).normalize_or(DVec3::Z);
        let turn = DQuat::from_rotation_arc(DVec3::X, aim);
        let d = clear_distance(&corners, turn, aim, 0.26);
        assert!((d - (1.5 + 0.26)).abs() < 0.02, "clear distance {d}");
    }
}
