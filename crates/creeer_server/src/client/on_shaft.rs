//! What the hands hold, put on a shaft aimed at (ADR-0166): its hole over the shaft, from the end
//! that is free, as far along as the crosshair is; how it is turned about the shaft and which face
//! goes on first are the player's. The shaft guides it as it does a hand's: nothing is snapped to.

use super::{Connection, Rests};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::MechSpec;
use creeer_sim::reach;

/// Aimed so near a shaft (m), it is meant; and past its end by so much.
const NEAR: f64 = 0.06;
/// So far off what stops it there it is left (m): a hand's hair.
const OFF: f64 = 0.002;
/// So far before the shaft's end it is clear of it (m).
pub const CLEAR: f64 = 0.03;
/// What is in its way is felt for at so many places round it, at these parts of how far it reaches.
const FELT: u8 = 12;
const RINGS: [f64; 3] = [0.97, 0.66, 0.33];
/// The hole so much narrower (m) than the shaft goes on it yet, pressed.
const PRESSED: f64 = 1e-4;
/// It is on a shaft that goes through its hole so near its middle (m), no more askew (rad).
const ON_IT: (f64, f64) = (0.02, 0.2);

/// How a thing goes on a shaft.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnShaft {
    /// Where the crosshair is on it (the world).
    pub on: DVec3,
    /// Where its middle goes (the world), and how it is turned.
    pub spot: DVec3,
    pub turn: DQuat,
    /// The way along the shaft to its free end, and how far that way it is clear of it (m).
    pub out: DVec3,
    pub far: f64,
    /// How far off the shaft it reaches (m).
    pub reach: f64,
    /// Whether its hole is wide enough.
    pub fits: bool,
}

/// A shaft: its middle, its way, half its length and its radius (m).
type Shaft = (DVec3, DVec3, f64, f64);

/// How far along the line from `at` along `along` the way from `eye` comes nearest to it, how far
/// off it then is, and how far from the eye (m).
fn nearest((at, along): (DVec3, DVec3), (eye, way): (DVec3, DVec3)) -> Option<(f64, f64, f64)> {
    let (off, slant) = (eye - at, along.dot(way));
    let level = 1.0 - slant * slant;
    if level < 1e-3 {
        return None; // (Looked straight along it.)
    }
    let far = (off.dot(along) * slant - off.dot(way)) / level;
    let on = off.dot(along) + far * slant;
    Some((on, (off + way * far - along * on).length(), far))
}

impl Connection {
    fn shafts(&self) -> impl Iterator<Item = Shaft> + '_ {
        (self.mech.parts.iter()).filter_map(|p| match p.spec {
            MechSpec::Axle { radius, length } => Some((p.pos, p.axis, 0.5 * length, radius)),
            _ => None,
        })
    }

    /// How what the hands hold at `turn`, its hole that of `sides`, goes on the shaft that the way
    /// `aim` from the eyes comes to; whether it fits or not.
    pub fn on_shaft(&self, aim: (DVec3, DVec3), turn: DQuat, sides: &Rests) -> Option<OnShaft> {
        sides.hole?;
        let me = self.avatar()?.position;
        let up = me.normalize();
        self.shafts()
            .filter_map(|s| {
                let (on, off, far) = nearest((s.0, s.1), aim)?;
                let aimed = off < s.3 + NEAR && on.abs() < s.2 + NEAR && far > 0.0;
                let within = reach::within(me, up, s.0 + s.1 * on);
                (aimed && within).then_some((s, on, far))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .and_then(|(s, on, far)| {
                let met = self.aim_skipping(aim.0, aim.1, far, self.own_load());
                // (What it is to stand against may be a little before the shaft's own middle.)
                if met.is_some_and(|m| (m.point - aim.0).length() < far - NEAR - s.3) {
                    return None;
                }
                self.goes_on(s, on, turn, sides, me)
            })
    }

    /// On `shaft`, as near to `on` along it as there is room for it, from its nearer free end.
    fn goes_on(
        &self,
        (at, along, half, radius): Shaft,
        on: f64,
        turn: DQuat,
        sides: &Rests,
        me: DVec3,
    ) -> Option<OnShaft> {
        let hole = sides.hole?;
        let near = if (me - at).dot(along) < 0.0 {
            -1.0
        } else {
            1.0
        };
        [near, -near].into_iter().find_map(|side| {
            let out = along * side;
            // Its middle no nearer the end than half of it, no farther on than there is room.
            let least = half - self.room((at + out * half, out), half, sides);
            let (least, most) = (least + hole.half + OFF, half - hole.half);
            if least > most {
                return None;
            }
            let there = at + out * (on * side).clamp(least, most);
            let goes = turn * hole.axis;
            let goes = if goes.dot(out) < 0.0 { -goes } else { goes };
            let turn = (DQuat::from_rotation_arc(goes, out) * turn).normalize();
            Some(OnShaft {
                on: at + along * on,
                spot: there - turn * hole.middle,
                turn,
                out,
                far: (at + out * half - there).dot(out) + hole.half + CLEAR,
                reach: hole.reach,
                fits: hole.radius + PRESSED > radius,
            })
        })
    }

    /// How far in from the shaft's `end` (`out` of it, `half` as long as it is) nothing is in the
    /// way of a thing as broad as `sides` (m).
    fn room(&self, (end, out): (DVec3, DVec3), half: f64, sides: &Rests) -> f64 {
        let reach = sides.hole.map_or(0.0, |h| h.reach);
        let before = 2.0 * sides.hole.map_or(0.0, |h| h.half) + CLEAR;
        let (u, v) = {
            let u = out.any_orthonormal_vector();
            (u, out.cross(u))
        };
        let far = 2.0 * half + before;
        let load = self.own_load();
        (RINGS.iter())
            .flat_map(|ring| (0..FELT).map(move |k| (ring * reach, k)))
            .filter_map(|(off, k)| {
                let round = std::f64::consts::TAU * f64::from(k) / f64::from(FELT);
                let (sin, cos) = creeer_math::det::sin_cos(round);
                let from = end + out * before + (u * cos + v * sin) * off;
                let met = self.aim_skipping(from, -out, far, load)?;
                Some((from - met.point).dot(out) - before)
            })
            .fold(2.0 * half, f64::min)
    }

    /// The shaft that goes through the hole of what the hands hold, at `at` and turned `turned`: where
    /// it is on it, to go off it by its free end.
    pub fn off_shaft(&self, (at, turned): (DVec3, DQuat), sides: &Rests) -> Option<OnShaft> {
        let hole = sides.hole?;
        let (middle, axis) = (at + turned * hole.middle, turned * hole.axis);
        let me = self.avatar()?.position;
        self.shafts().find_map(|s| {
            let on = (middle - s.0).dot(s.1);
            let beside = (middle - s.0 - s.1 * on).length();
            let askew = axis.angle_between(s.1);
            let askew = askew.min(std::f64::consts::PI - askew);
            if beside > ON_IT.0 || askew > ON_IT.1 || on.abs() > s.2 + hole.half {
                return None;
            }
            self.goes_on(s, on, turned, sides, me)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The place on a line nearest to where one looks, however slantwise.
    #[test]
    fn the_place_aimed_at_along_a_shaft_is_where_the_way_passes_it() {
        let line = (DVec3::new(1.0, 1.0, 0.0), DVec3::Z);
        for on in [-0.3, 0.0, 0.42] {
            let eye = DVec3::new(0.2, 1.7, -0.9);
            let way = (line.0 + line.1 * on - eye).normalize();
            let (at, off, far) = nearest(line, (eye, way)).expect("not along it");
            assert!((at - on).abs() < 1e-9 && off < 1e-9, "{at}, {off} m off");
            assert!((far - (line.0 + line.1 * on - eye).length()).abs() < 1e-9);
        }
        assert_eq!(nearest(line, (DVec3::ZERO, DVec3::Z)), None);
    }
}
