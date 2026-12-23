//! Coming to rest (ADR-0128, decision 6): however the stride stands when the key is let go, the
//! last step ends with the body, and none is taken once it stands.

use super::super::arms::tests::Flat;
use super::super::{Animator, Body};
use creeer_math::glam::{DQuat, DVec3};

/// Walks at `pace` for `walked` ticks, then brakes at `brake` (m/s²): how long after the body
/// stood still each foot was set down (s; negative: before), and the feet's way apart (m).
fn stop(pace: f64, brake: f64, walked: u32) -> (Vec<f64>, f64, f64) {
    let mut animator = Animator::default();
    let mut at = DVec3::Y * creeer_sim::character::heights().0;
    let (mut v, mut down, mut set, mut still) = (0.0f64, [true; 2], Vec::new(), 0);
    let mut feet = [DVec3::ZERO; 2];
    for tick in 0..walked + 150 {
        let going = tick < walked;
        v = if going {
            (v + 6.0 / 60.0).min(pace)
        } else {
            (v - brake / 60.0).max(0.0)
        };
        at.z += v / 60.0;
        if v > 0.0 {
            still = tick;
        }
        let body = Body::Standing(at, DQuat::IDENTITY);
        animator.looking(1, Some(DVec3::Z));
        animator.bones(1, &body, 1.0 / 60.0, &Flat);
        let f = animator.feet(1).expect("feet");
        for side in 0..2 {
            if f[side].1 && !down[side] && !going {
                set.push(tick);
                println!(
                    "  side {side} at {:.2}, body {:.2} v {v:.2}",
                    f[side].0.z, at.z
                );
            }
            (down[side], feet[side]) = (f[side].1, f[side].0);
        }
    }
    let set = set
        .into_iter()
        .map(|t| (f64::from(t) - f64::from(still)) / 60.0)
        .collect();
    (set, (feet[0] - feet[1]).z.abs(), at.z)
}

#[test]
fn the_last_step_ends_with_the_body_wherever_the_stride_stood() {
    let mut wrong = Vec::new();
    for (pace, brake) in [(1.4, 4.0), (3.0, 4.0), (3.0, 3.0), (4.0, 4.0)] {
        for k in 0..12 {
            let (set, apart, end) = stop(pace, brake, 120 + 4 * k);
            println!(
                "{pace} m/s, {brake} m/s2, {k}: at {end:.2} set down {set:.2?}, {apart:.2} m apart"
            );
            // Down in at most three steps (four if the body takes a second to stop, as from a run),
            // the last with the body; stopped within one step of a walk, the foot left behind
            // closes up at once.
            let last = set.last().copied().unwrap_or(0.0);
            let (steps, late) = (
                if pace / brake > 0.9 { 4 } else { 3 },
                if pace < 2.0 { 0.25 } else { 0.1 },
            );
            if set.len() > steps || last > late || apart > 0.32 {
                wrong.push((pace, brake, k));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
