//! How what is held is tipped to run out over a place (ADR-0168): about the corner of its rim it
//! runs out over, that corner over the place.

use super::Connection;
use creeer_math::glam::{DQuat, DVec3};

/// How far over the place the corner is (m), and the rest of it at the least.
const LIP_OVER: f64 = 0.06;
const REST_OVER: f64 = 0.03;
/// What runs out moves on as it falls (m): the corner is so much short of the place.
const FALLS_ON: f64 = 0.015;

/// How a thing of these `corners` (its own frame, its opening up its y), held upright turned
/// `upright`, is tipped by `tilt` (rad) to the `side` (level, unit), the corner of its rim that goes
/// lowest over `place`: where its middle is, and how it is turned.
pub(crate) fn tipped(
    corners: &[DVec3],
    upright: DQuat,
    (place, up): (DVec3, DVec3),
    side: DVec3,
    tilt: f64,
) -> Option<(DVec3, DQuat)> {
    let (lo, hi) =
        (corners.iter()).fold((DVec3::MAX, DVec3::MIN), |(a, b), c| (a.min(*c), b.max(*c)));
    // (Set upright however it hung in the hands.)
    let stands = DQuat::from_rotation_arc((upright * DVec3::Y).normalize(), up) * upright;
    let level = |c: DVec3| (stands * c).reject_from(up).normalize_or_zero();
    let lip = [(lo.x, lo.z), (lo.x, hi.z), (hi.x, lo.z), (hi.x, hi.z)]
        .map(|(x, z)| DVec3::new(x, hi.y, z))
        .into_iter()
        .max_by(|a, b| level(*a).dot(side).total_cmp(&level(*b).dot(side)))?;
    // (With a corner to that side: over a straight edge it runs out as wide as that is.)
    let round = DQuat::from_rotation_arc(level(lip).try_normalize()?, side);
    let turn = DQuat::from_axis_angle(up.cross(side), tilt) * round * stands;
    let turn = turn.normalize();
    let lowest = (corners.iter())
        .map(|c| (turn * *c).dot(up))
        .fold(f64::INFINITY, f64::min);
    let at_lip = turn * lip;
    let high = (LIP_OVER - at_lip.dot(up)).max(REST_OVER - lowest);
    Some((
        place - side * FALLS_ON - at_lip.reject_from(up) + up * high,
        turn,
    ))
}

impl Connection {
    /// Where what is held is, and how turned, tipped so by its holder ([`tipped`]).
    pub fn tips(
        &self,
        upright: DQuat,
        place: DVec3,
        side: DVec3,
        tilt: f64,
    ) -> Option<(DVec3, DQuat)> {
        let up = self.avatar()?.position.normalize();
        let corners = self.corners(self.own_load()?)?;
        tipped(&corners, upright, (place, up), side, tilt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pot of 9 cm tipped over a place: the lowest corner of its rim stays over that, a hand's
    /// breadth up, once it hangs lower than its foot; and no part of it is lower than the place.
    #[test]
    fn it_turns_about_the_corner_it_runs_out_over() {
        let h = 0.045;
        let corners: Vec<DVec3> = (0..8)
            .map(|k| {
                let s = |b: i32| if k & b == 0 { -h } else { h };
                DVec3::new(s(1), s(2), s(4))
            })
            .collect();
        let (place, up, side) = (DVec3::new(0.3, 1.0, -0.2), DVec3::Y, DVec3::X);
        for turned in [0.0, 0.3, 1.1, 2.9] {
            for tilt in [0.0, 0.5, 1.0, 1.6, 2.1] {
                let upright = DQuat::from_rotation_y(turned);
                let (at, turn) = tipped(&corners, upright, (place, up), side, tilt).unwrap();
                let rim = corners.iter().filter(|c| c.y > 0.0);
                let lip = rim
                    .map(|c| at + turn * *c)
                    .min_by(|a, b| a.y.total_cmp(&b.y))
                    .unwrap();
                let over = lip - (place - side * FALLS_ON);
                if tilt > 0.0 {
                    assert!(over.reject_from(up).length() < 1e-9, "{over} at {tilt}");
                }
                assert!(over.y > LIP_OVER - 1e-9, "{over} at {tilt}");
                let low = (corners.iter()).map(|c| (at + turn * *c).y);
                assert!(low.fold(f64::INFINITY, f64::min) > place.y + REST_OVER - 1e-9);
            }
        }
    }
}
