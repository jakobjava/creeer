//! How a part just taken is first held (split from `place.rs`): level, across both hands, at
//! the distance the arms carry it.

use super::Connection;
use super::place::{MIN_HOLD_DIST, long_axis};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Hold;
use creeer_sim::{borne, carry};

impl Connection {
    /// The [`Hold`] that carries what the hands hold by the body, its trunk facing `trunk`
    /// (`borne::place`), turned `orientation`: however the eyes look about (ADR-0128); only
    /// looking along `view` steeply down does it make way for them (`borne::aside`).
    pub fn borne_hold(&self, trunk: DVec3, orientation: DQuat, view: DVec3) -> Option<Hold> {
        let load = self.own_load()?;
        let avatar = self.avatar()?;
        let up = avatar.position.normalize();
        let facing = trunk.reject_from(up).try_normalize()?;
        let corners = self.corners(load)?;
        let turn = orientation.normalize();
        let one_hand = !self.hold_two_handed();
        let at = borne::place(avatar.position, up, facing, (&corners, turn), one_hand);
        let aside = borne::aside(up, facing, (&corners, turn), one_hand, view);
        Some(Hold {
            offset: at - avatar.position + facing.cross(up) * aside,
            turn,
            steady: false,
            lays: false,
        })
    }

    /// `orientation` turned about the up, the least it can, so that a side of what is held (its
    /// frame's) faces along `heading`; none for a stick or a pole, whose length is its way.
    pub fn hold_squared(&self, orientation: DQuat, heading: DVec3) -> Option<DQuat> {
        let load = self.own_load()?;
        let up = self.avatar()?.position.normalize();
        if borne::slender(&self.corners(load)?) {
            return None;
        }
        // The axis that lies most nearly level, and how far it is off the nearest quarter turn.
        let axis = (DVec3::AXES.into_iter())
            .map(|a| orientation * a)
            .min_by(|a, b| a.dot(up).abs().total_cmp(&b.dot(up).abs()))?
            .reject_from(up)
            .try_normalize()?;
        let off = creeer_math::det::atan2(heading.cross(axis).dot(up), heading.dot(axis));
        let quarter = std::f64::consts::FRAC_PI_2;
        let off = off - (off / quarter).round() * quarter;
        Some((DQuat::from_axis_angle(up, -off) * orientation).normalize())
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
}
