//! Where a person carries what they hold (ADR-0128, decision 1): by the body, not by where the
//! eyes look. A thing in one hand is beside the waist, the forearm a little down; one in both is
//! low against the belly; one that stands taller than the shoulders is beside the body, out of
//! the way of the eyes. Shared: the player's client steers there (`creeer_server::client`), and
//! every client that draws them chooses the hands' hold for it (`creeer_client::animate`).

use crate::{carry, character, reach};
use creeer_math::glam::{DQuat, DVec3};

/// The palm of a hand that carries beside the waist: so far aside of the body's middle, before
/// it and below the shoulders (m): the upper arm hanging, the elbow bent about 65° (the
/// ragdoll's arm: 0.31 m to the elbow, 0.26 m on to the wrist, 0.09 m to the palm).
const PALM: (f64, f64, f64) = (0.25, 0.32, 0.45);
/// The nearest what is held comes before the body's middle (m): the trunk's half depth (0.11 m)
/// in a jacket, and room to breathe.
const BEFORE: f64 = 0.16;
/// How far below the shoulders the bottom of what both hands carry is (m): on forearms a little
/// below level; and the lowest it goes to keep a tall thing's top off the chest.
const BOTTOM: f64 = 0.46;
const LOWEST: f64 = 0.80;
/// How far below the shoulders its top stays, if it can (m).
const TOP: f64 = 0.14;
/// A pole or beam across both hands: how far before the body's middle and below the shoulders
/// its middle is (m).
const ACROSS: (f64, f64) = (0.26, 0.30);
/// How far aside something taller than the shoulders is carried (m).
const ASIDE: f64 = 0.22;
/// How far off the ground what is carried stays (m).
const OFF_GROUND: f64 = 0.08;

/// Whether a thing with these `corners` is a stick or a pole: its section under a third of its
/// length (its least moment under a tenth of its largest: `carry::SLENDER`).
pub fn slender(corners: &[DVec3]) -> bool {
    let (lo, hi) = corners
        .iter()
        .fold((DVec3::MAX, DVec3::MIN), |(l, h), c| (l.min(*c), h.max(*c)));
    let h = (0.5 * (hi - lo)).to_array();
    let moments = [0, 1, 2].map(|k: usize| {
        let (a, b) = (h[(k + 1) % 3], h[(k + 2) % 3]);
        a * a + b * b
    });
    let least = moments.iter().copied().fold(f64::MAX, f64::min);
    let most = moments.iter().copied().fold(0.0, f64::max);
    least < carry::SLENDER * most
}

/// Where the centre of a thing (its `corners` about it, turned `turn`) is carried by a person
/// whose body's centre is at `centre`, upright along `up`, their trunk facing `facing` (level),
/// in the right hand alone (`one_hand`) or in both.
pub fn place(
    centre: DVec3,
    up: DVec3,
    facing: DVec3,
    (corners, turn): (&[DVec3], DQuat),
    one_hand: bool,
) -> DVec3 {
    let right = facing.cross(up).normalize_or(DVec3::X);
    let shoulders = reach::shoulders(centre, up);
    let to = |way: DVec3| {
        let way = turn.inverse() * way;
        corners.iter().map(|c| c.dot(way)).fold(0.0, f64::max)
    };
    let stick = slender(corners);
    let (aside, before, below) = if one_hand {
        let (a, f, d) = PALM;
        if stick {
            (a, f, d)
        } else {
            // From the palm on its outer side inwards, clear of the belly.
            (a - to(right), f.max(BEFORE + to(-facing)), d)
        }
    } else if to(up) > BOTTOM + TOP {
        // Standing taller than the shoulders: beside the head, not before the eyes.
        (ASIDE + to(-right), BEFORE.max(0.24) + to(-facing), ACROSS.1)
    } else if stick {
        (0.0, ACROSS.0.max(BEFORE + to(-facing)), ACROSS.1)
    } else {
        let low = (BOTTOM - to(-up)).max(TOP + to(up));
        (0.0, BEFORE + to(-facing), low.min(LOWEST - to(-up)))
    };
    let at = shoulders + right * aside + facing * before - up * below;
    // Never into the ground it stands on.
    let feet = centre - up * character::heights().0;
    let low = (at - feet).dot(up) - to(-up);
    at + up * (OFF_GROUND - low).max(0.0)
}

/// How much further aside (m, to the right) what both hands carry against the belly goes while
/// its bearer looks steeply down along `look` (unit): onto the hip, out of the way of what they
/// look at by their feet; nothing for what is not there (a stick, or what is beside them).
pub fn aside(
    up: DVec3,
    facing: DVec3,
    (corners, turn): (&[DVec3], DQuat),
    one_hand: bool,
    look: DVec3,
) -> f64 {
    let right = facing.cross(up).normalize_or(DVec3::X);
    let to = |way: DVec3| {
        let way = turn.inverse() * way;
        corners.iter().map(|c| c.dot(way)).fold(0.0, f64::max)
    };
    if one_hand || slender(corners) || to(up) > BOTTOM + TOP {
        return 0.0;
    }
    let s = ((-look.dot(up) - DOWN.0) / (DOWN.1 - DOWN.0)).clamp(0.0, 1.0);
    (to(-right) + CLEAR).min(HIP) * s * s * (3.0 - 2.0 * s)
}

/// Looking down (the sine of it) it begins to go aside, and is there: 58° and 72°.
const DOWN: (f64, f64) = (0.85, 0.95);
/// How far its side is then from the line looked along (m), and the most it goes aside: as far
/// as the other arm still reaches across the belly.
const CLEAR: f64 = 0.03;
const HIP: f64 = 0.36;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looking_down_by_the_feet_what_is_carried_goes_onto_the_hip() {
        let block = cuboid(DVec3::new(0.15, 0.1, 0.1));
        let go = |deg: f64, corners: &[DVec3], one: bool| {
            let (s, c) = creeer_math::det::sin_cos(deg.to_radians());
            let look = DVec3::Z * c - DVec3::Y * s;
            aside(DVec3::Y, DVec3::Z, (corners, DQuat::IDENTITY), one, look)
        };
        assert_eq!(go(50.0, &block, false), 0.0, "in view of the way ahead");
        assert!((go(75.0, &block, false) - 0.18).abs() < 1e-9);
        assert_eq!(go(75.0, &block, true), 0.0, "in one hand");
        let pole = cuboid(DVec3::new(1.5, 0.05, 0.05));
        assert_eq!(go(75.0, &pole, false), 0.0, "across both hands");
    }

    fn cuboid(h: DVec3) -> Vec<DVec3> {
        (0..8)
            .map(|k| {
                let s = |b: usize| if k & b == 0 { -1.0 } else { 1.0 };
                h * DVec3::new(s(1), s(2), s(4))
            })
            .collect()
    }

    /// Standing on y = 0, facing +z (their right is −x): where it is carried.
    fn carried(half: DVec3, turn: DQuat, one_hand: bool) -> DVec3 {
        let centre = DVec3::Y * character::heights().0;
        place(centre, DVec3::Y, DVec3::Z, (&cuboid(half), turn), one_hand)
    }

    #[test]
    fn a_small_thing_is_beside_the_waist_and_a_large_one_low_before_the_belly() {
        let small = carried(DVec3::splat(0.05), DQuat::IDENTITY, true);
        assert!(small.x < -0.15 && small.z > 0.2, "{small}");
        assert!((0.9..1.1).contains(&small.y), "{small}");
        let half = DVec3::new(0.15, 0.1, 0.1);
        let large = carried(half, DQuat::IDENTITY, false);
        assert!(large.x.abs() < 1e-9 && large.y + half.y < 1.35, "{large}");
        assert!(large.z - half.z >= BEFORE - 1e-9, "{large}");
    }

    #[test]
    fn a_post_stood_up_is_beside_the_head_and_off_the_ground() {
        let half = DVec3::new(0.05, 1.5, 0.05);
        let post = carried(half, DQuat::IDENTITY, false);
        assert!(post.x + half.x <= -ASIDE + 1e-9, "{post}");
        assert!(post.y - half.y >= OFF_GROUND - 1e-9, "{post}");
        // Laid across, it is before the body at the height of the forearms held level (the elbow's,
        // 1.15 m).
        let turn = DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2);
        let across = carried(half, turn, false);
        assert!(across.x.abs() < 1e-9 && (1.05..1.2).contains(&across.y));
    }
}
