//! A squared beam at holding distance (playtest 2026-12-11, symptom 8): the drawn hands
//! must lie on its bottom face, spread by the torque law, with no forearm through it;
//! and a vertical squared plank's drawn hands must reach its body-facing face with the
//! body-relative frame (review minor: no animator-level vertical coverage before).

use super::super::skeleton::ELBOW;
use super::tests::{before, hold, load};
use crate::animate::hands::Hold;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::carry;
use creeer_sim::character::bones;

#[test]
fn a_squared_beam_at_hold_distance_is_gripped_on_its_bottom_face() {
    // A 3 m stringer, 150×75 mm, across the body at `carry::held`, held at its balance
    // point (the steered grip): level and across.
    let beam = load(
        DVec3::new(1.5, 0.075, 0.0375),
        DVec3::ZERO,
        before(0.0),
        DQuat::IDENTITY,
        false,
    );
    let (animator, bones, off) = hold(beam.clone(), 60);
    let state = &animator.states[&1];
    let drawn: Vec<DVec3> = (0..2)
        .map(|s| {
            let hold = state.holds[s];
            (bones[[5, 11][s]] * state.hands[s].rest(hold)).position
        })
        .collect();
    for (s, o) in off.iter().enumerate() {
        assert!(o.expect("both hands") < 0.01, "hand {s} off by {o:?}");
    }
    // On the bottom face (75 mm below the axis), palms up under it, spread 1.1 m.
    let bottom = before(0.0).y - 0.075;
    for (s, p) in drawn.iter().enumerate() {
        assert!(
            (p.y - bottom).abs() < 0.01,
            "hand {s} at {p}, bottom face y {bottom}"
        );
        assert_eq!(state.holds[s], Hold::Edge, "hand {s}");
    }
    let apart = (drawn[0] - drawn[1]).length();
    assert!(
        (apart - carry::hands_span(3.0)).abs() < 0.02,
        "{apart} m apart, want {}",
        carry::hands_span(3.0)
    );
    // No forearm midpoint inside the beam's box (grown 1 cm).
    let joints = bones::joints();
    let inv = beam.frame.inverse();
    for s in 0..2 {
        let elbow = bones[ELBOW[s]].transform_point(joints[ELBOW[s]].2);
        let wrist = bones[ELBOW[s] + 1].transform_point(joints[ELBOW[s] + 1].2);
        for t in [0.25, 0.5, 0.75] {
            let local = inv.transform_point(elbow.lerp(wrist, t));
            let inside = local.x.abs() < 1.51 && local.y.abs() < 0.085 && local.z.abs() < 0.0475;
            assert!(!inside, "hand {s} forearm at {local} inside the beam");
        }
    }
}

#[test]
fn a_vertical_planks_drawn_hands_reach_its_body_facing_face() {
    // A deck board stood upright before the body, centre above shoulder height (its top
    // well over the head, as an upright post is): both drawn hands reach the face toward
    // the body, arms finite and reaching, no forearm through the board.
    let at = before(0.0) + DVec3::Y * 0.3;
    let plank = load(
        DVec3::new(0.0375, 0.5625, 0.075),
        DVec3::ZERO,
        at,
        DQuat::IDENTITY,
        false,
    );
    let (animator, bones, off) = hold(plank.clone(), 60);
    assert!(
        bones
            .iter()
            .all(|b| b.position.is_finite() && b.rotation.is_finite()),
        "undefined bones holding a vertical plank"
    );
    let state = &animator.states[&1];
    let joints = bones::joints();
    let inv = plank.frame.inverse();
    for s in 0..2 {
        let o = off[s].expect("both hands hold");
        assert!(o < 0.02, "hand {s} off by {o} m reaching a vertical plank");
        let drawn = (bones[[5, 11][s]] * state.hands[s].rest(state.holds[s])).position;
        assert!(
            (drawn.z - (at.z - 0.075)).abs() < 0.02 && drawn.x.abs() < 0.02,
            "hand {s} at {drawn}, body-facing face z {} x 0",
            at.z - 0.075
        );
        let elbow = bones[ELBOW[s]].transform_point(joints[ELBOW[s]].2);
        let wrist = bones[ELBOW[s] + 1].transform_point(joints[ELBOW[s] + 1].2);
        for t in [0.25, 0.5, 0.75] {
            let local = inv.transform_point(elbow.lerp(wrist, t));
            let inside = local.x.abs() < 0.0475 && local.y.abs() < 0.5725 && local.z.abs() < 0.085;
            assert!(!inside, "hand {s} forearm at {local} inside the plank");
        }
    }
}
