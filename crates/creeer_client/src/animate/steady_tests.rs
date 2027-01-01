//! The free hand on what is struck, as drawn (ADR-0128, decision 7): it comes to a stone on the
//! ground within reach, the body stooped to it, and lies on its surface with the elbow and wrist
//! at ease; and goes back, the body straight again.

use super::super::arms::tests::{DT, Flat, KEY, centre, engineer, load, lump};
use super::super::{Animator, Body, skeleton};
use super::*;
use creeer_math::glam::DQuat;

#[test]
fn it_lies_on_a_stone_before_the_feet() {
    let places = [(0.4, 0.0), (0.6, 0.0), (0.6, 0.25), (0.7, -0.1), (1.0, 0.0)];
    // A round stone, and a flat one two centimetres thick.
    for (k, (ahead, aside)) in (0..2).flat_map(|k| places.map(|p| (k, p))) {
        let half = [DVec3::splat(0.06), DVec3::new(0.06, 0.01, 0.05)][k];
        let points = [lump(0.06), Vec::new()][k].clone();
        let at = DVec3::new(aside, half.y, ahead);
        let stone = load(half, points, at, DQuat::IDENTITY, true);
        let mut animator = Animator::default();
        animator.set_hands(engineer());
        let body = Body::Standing(centre(), DQuat::IDENTITY);
        let standing = animator.bones(KEY, &body, DT, &Flat);
        let mut bones = Vec::new();
        for _ in 0..60 {
            animator.steadying(KEY, Some(&(stone.clone(), false)));
            bones = animator.bones(KEY, &body, DT, &Flat);
        }
        let state = &animator.states[&KEY];
        let hold = state.steady.hold.expect("a hold");
        let rest = state.hands[FREE].rest(hold.hold);
        // Where the palm is, against where it holds, on the stone's skin.
        let palm = bones[11].transform_point(rest.position);
        let off = (palm - (stone.frame * hold.frame).position).length();
        let skin = Shape::of(&stone).apart(stone.frame.inverse().transform_point(palm));
        let low = bones[1].position.y - standing[1].position.y;
        println!("{ahead},{aside}: palm {off:.4} m short, {skin:.4} m off its skin, down {low:.2}");
        assert!(
            off < 0.03 && skin.abs() < 0.03,
            "{ahead}: {off} m, {skin} m"
        );
        assert!(matches!(state.holds[FREE], Hold::Fitted(_)));
        assert!(palm.y > 0.0);
        // No finger in the ground (its bone: a fingertip is 7 mm thick about it).
        let fingers = state.fingers.as_deref().expect("fingers");
        let posed = fingers.pose(&bones, state.holds);
        let lowest = (fingers.heads(FREE).iter().enumerate())
            .map(|(d, h)| posed[FREE * 15 + d * 3 + 2].transform_point(h[3]).y)
            .fold(f64::MAX, f64::min);
        println!("{k}: lowest fingertip {:.1} mm up", lowest * 1e3);
        assert!(lowest > -0.003, "{ahead}: a fingertip {lowest} m up");
        // The other hand is left as it was: not reaching for it.
        assert_eq!(state.holds[0], Hold::Relaxed);
        for _ in 0..90 {
            animator.steadying(KEY, None);
            bones = animator.bones(KEY, &body, DT, &Flat);
        }
        assert_eq!(animator.states[&KEY].holds[FREE], Hold::Relaxed);
        let back = (bones[11].position - standing[11].position).length();
        assert!(back < 0.02, "{ahead}: the hand {back} m from hanging");
    }
}

/// Bent over a stone by the feet, the eyes past it, the way looked turns round behind (seen in
/// play, 2026-12-23: the body turned with it and was drawn sunk into the ground): it stays bent
/// to the stone, its hips over the ground, whatever the eyes do.
#[test]
fn it_stays_over_the_stone_wherever_the_eyes_look() {
    let half = DVec3::new(0.05, 0.02, 0.05);
    for (ahead, aside) in [(0.3, 0.37), (0.47, 0.0), (0.2, -0.3), (0.9, 0.3)] {
        let at = DVec3::new(aside, half.y, ahead);
        let stone = load(half, lump(0.05), at, DQuat::IDENTITY, true);
        let mut animator = Animator::default();
        animator.set_hands(engineer());
        let body = Body::Standing(centre(), DQuat::IDENTITY);
        let way = at.reject_from(DVec3::Y);
        let (mut low, mut off) = (f64::MAX, 0.0f64);
        for k in 0..400 {
            let on = (60..300).contains(&k);
            animator.steadying(KEY, on.then_some(&(stone.clone(), false)));
            let turned = if (100..250).contains(&k) { -way } else { way };
            animator.looking(KEY, Some(turned - DVec3::Y));
            let bones = animator.bones(KEY, &body, DT, &Flat);
            let hip = creeer_sim::character::bones::joints()[skeleton::HIP[0]].2;
            low = low.min(bones[0].transform_point(hip).y);
            if (120..300).contains(&k) {
                let hold = animator.states[&KEY].steady.hold.expect("a hold");
                let rest = animator.states[&KEY].hands[FREE].rest(hold.hold);
                let palm = bones[11].transform_point(rest.position);
                off = off.max((palm - (stone.frame * hold.frame).position).length());
            }
        }
        println!("{ahead},{aside}: hips {low:.2} m up at least, palm {off:.3} m off");
        assert!(low > 0.25, "{ahead},{aside}: hips {low} m up");
        assert!(off < 0.05, "{ahead},{aside}: palm {off} m off");
    }
}
