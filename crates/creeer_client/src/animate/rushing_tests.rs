//! No joint of an arm is faster than a person's, whatever it is told to do next.

use super::super::arms::tests::{DT, Flat, KEY, centre, engineer};
use super::super::{Animator, Body, Work};
use super::{FASTEST, joints};
use crate::work_view::gripped;
use creeer_math::glam::{DMat3, DQuat, DVec3};

/// A saw's upright handle before a body that faces +z, its right at -x, so far ahead of it (m).
fn sawing(ahead: f64) -> Work {
    let turn = DQuat::from_mat3(&DMat3::from_cols(DVec3::Y, DVec3::Z, DVec3::X));
    gripped(DVec3::new(-0.2, 1.05, ahead), turn, 0.014)
}

#[test]
fn an_arm_goes_from_one_thing_to_the_next_no_faster_than_a_persons() {
    let mut animator = Animator::default();
    animator.set_hands(engineer());
    let body = Body::Standing(centre(), DQuat::IDENTITY);
    let mut was = joints(&animator.bones(KEY, &body, DT, &Flat));
    let (mut fastest, mut off) = (0.0_f64, Vec::new());
    // Hanging, at a cut, at one far from it at once, and let go again.
    for work in [None, Some(sawing(0.35)), Some(sawing(0.6)), None] {
        for frame in 0..90 {
            animator.works(KEY, work);
            let bones = animator.bones(KEY, &body, DT, &Flat);
            let now = joints(&bones);
            for (a, b) in was.iter().flatten().zip(now.iter().flatten()) {
                fastest = fastest.max(a.angle_between(*b) / DT);
            }
            was = now;
            if let Some(w) = work.filter(|_| frame == 89) {
                let held = bones[5] * engineer().shapes()[0].rest(w.hold());
                off.push((held.position - w.grip.position).length());
            }
        }
    }
    println!("at most {fastest:.2} rad/s; the hand off its handle {off:.4?} m");
    assert!(fastest < 1.02 * FASTEST, "{fastest} rad/s");
    assert!(fastest > 0.9 * FASTEST, "nothing was asked of it");
    assert!(off.iter().all(|off| *off < 0.01), "never there: {off:?} m");
}
