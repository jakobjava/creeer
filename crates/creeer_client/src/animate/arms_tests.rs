//! The arms holding things as they are carried (ADR-0128), on the engineer's hands as exported:
//! for things small and large, no wrist past ease, no forearm wrung, the fingers and palm on the
//! surface and not in it, the arms clear of the trunk and the load; held out of reach, the arm
//! as straight as it goes and nothing undefined; low before the feet, the body stooped to it.

use super::super::feet::Ground;
use super::super::grasp::{Load, Shape};
use super::super::hands::Hands;
use super::super::{Animator, Body};
use super::*;
use creeer_art::Palette;
use creeer_art::model::Model;
use creeer_sim::{borne, character};

/// The ground at y = 0.
pub(in crate::animate) struct Flat;

impl Ground for Flat {
    fn under(&self, at: DVec3, up: DVec3) -> Option<(DVec3, DVec3)> {
        Some((at - up * at.y, DVec3::Y))
    }
    fn depth(&self, _: DVec3) -> f64 {
        -100.0
    }
}

pub(in crate::animate) const KEY: u32 = 1;
pub(in crate::animate) const DT: f64 = 1.0 / 60.0;

/// The engineer's hands, as the game loads them.
pub(in crate::animate) fn engineer() -> Hands {
    let data = crate::content::data();
    let palette = Palette::from_data(&data).expect("palette");
    let bytes = data.binary("models/engineer.glb").expect("the engineer");
    Hands::new(&Model::read(bytes, &palette).expect("model").bones).expect("fingers")
}

/// Ada standing at `centre` facing +z: her body.
pub(in crate::animate) fn centre() -> DVec3 {
    DVec3::new(0.0, character::heights().0, 0.0)
}

/// A load whose centre is at `at` (the world), turned `turn`: a hull of `points`, or a box.
pub(in crate::animate) fn load(
    half: DVec3,
    points: Vec<DVec3>,
    at: DVec3,
    turn: DQuat,
    one: bool,
) -> Load {
    Load {
        id: 7,
        frame: Frame64::new(at, turn),
        centre: DVec3::ZERO,
        half,
        grip: DVec3::ZERO,
        one_hand: one,
        points: points.into(),
        ball: None,
        sunk: None,
    }
}

/// A round bar `half` long either side and `r` thick, along x.
pub(in crate::animate) fn bar(half: f64, r: f64) -> Vec<DVec3> {
    (0..24)
        .map(|k| {
            let (s, c) = creeer_math::det::sin_cos(f64::from(k / 2) * std::f64::consts::PI / 6.0);
            DVec3::new(if k % 2 == 0 { -half } else { half }, r * c, r * s)
        })
        .collect()
}

/// A lump `r` round (a ball's corners, rough).
pub(in crate::animate) fn lump(r: f64) -> Vec<DVec3> {
    (0..40)
        .map(|k| {
            let y = 1.0 - 2.0 * (f64::from(k) + 0.5) / 40.0;
            let (s, c) = creeer_math::det::sin_cos(2.399_963 * f64::from(k));
            let flat = (1.0 - y * y).sqrt();
            DVec3::new(c * flat, y, s * flat) * r * (1.0 - 0.06 * f64::from(k % 3))
        })
        .collect()
}

/// Holding `load` for `frames`: the animator and the last bones.
pub(in crate::animate) fn hold(load: &Load, frames: usize) -> (Animator, Vec<Frame64>) {
    let mut animator = Animator::default();
    animator.set_hands(engineer());
    let body = Body::Standing(centre(), DQuat::IDENTITY);
    animator.bones(KEY, &body, DT, &Flat);
    let mut bones = Vec::new();
    for _ in 0..frames {
        animator.holding(KEY, Some(load));
        bones = animator.bones(KEY, &body, DT, &Flat);
    }
    (animator, bones)
}

/// One hand of a hold as drawn, measured.
#[derive(Debug)]
struct Seen {
    /// The wrist's bend and the forearm's turn (degrees).
    bend: f64,
    turn: f64,
    /// How deep each digit's bones are in it at most, the palm's skin off it, and the forearm in
    /// it (m); how far in the trunk (a share of its half breadth).
    fingers: [f64; 5],
    palm: f64,
    forearm: f64,
    trunk: f64,
    /// Which way the palm faces, and how fast it is held (m short).
    faces: DVec3,
    off: f64,
}

fn seen(load: &Load, animator: &Animator, bones: &[Frame64], side: usize) -> Seen {
    let state = &animator.states[&KEY];
    let hands = engineer();
    let shape = Shape::of(load);
    let into = load.frame.inverse();
    let apart = |p: DVec3| shape.apart(into.transform_point(p));
    let [upper, fore, hand] = [[3, 4, 5], [9, 10, 11]][side].map(|k| bones[k]);
    let grasp = state.grasps[side].expect("a hand on it");
    let rest = state.hands[side].rest(grasp.hold);
    let held = load.frame * grasp.frame;
    let arm = Reached {
        side,
        torso: &bones[1],
        rest,
        held,
        up: DVec3::Y,
        forward: DVec3::Z,
    };
    let [_, e, w] = arm.joints();
    let ([_, plain], _) = arm.limb(
        fore.transform_point(w),
        state.swivels[side].expect("placed").swivel,
    );
    let wrist = arm.wrist(&plain, hand.rotation);
    let _ = upper;
    let fingers = hands.pose(bones, state.holds);
    let heads = hands.heads(side);
    let mut deep = [0.0f64; 5];
    for (k, deep) in deep.iter_mut().enumerate() {
        for j in 0..3 {
            let f = fingers[side * 15 + k * 3 + j];
            let [a, b] = [heads[k][j], heads[k][j + 1]];
            for t in [0.2, 0.4, 0.6, 0.8, 1.0] {
                *deep = deep.max(-apart(f.transform_point(a.lerp(b, t))));
            }
        }
    }
    let drawn = hand * rest;
    Seen {
        bend: creeer_math::det::hypot(wrist.bend, wrist.side).to_degrees(),
        turn: wrist.turn.to_degrees(),
        fingers: deep,
        palm: [0.0, 0.015, 0.03, 0.045, 0.06]
            .map(|b| apart(drawn.position - drawn.rotation * DVec3::Z * b))
            .into_iter()
            .fold(f64::MAX, f64::min),
        forearm: [0.3, 0.6, 0.9]
            .map(|t| -apart(fore.transform_point(e.lerp(w, t))))
            .into_iter()
            .fold(f64::MIN, f64::max),
        trunk: [0.0, 0.5, 1.0]
            .map(|t| in_trunk(&bones[1], fore.transform_point(e.lerp(w, t))))
            .into_iter()
            .fold(0.0, f64::max),
        faces: hand.rotation * state.hands[side].palm,
        off: (drawn.position - held.position).length(),
    }
}

/// What people carry about here, and how each lies as it is carried: a stick aslant in the fist,
/// the rest level, across the body if long.
fn things() -> Vec<(&'static str, Load)> {
    let v = DVec3::new;
    let aslant = DQuat::from_rotation_arc(DVec3::X, v(0.42, 0.85, 0.30).normalize());
    let level = DQuat::IDENTITY;
    let list = [
        ("flake", v(0.04, 0.012, 0.025), vec![], level, true),
        ("lump", DVec3::splat(0.06), lump(0.06), level, true),
        ("cobble", DVec3::splat(0.045), lump(0.045), level, true),
        ("stick", v(0.3, 0.015, 0.015), bar(0.3, 0.015), aslant, true),
        ("stone", v(0.16, 0.13, 0.15), lump(0.16), level, false),
        ("block", v(0.15, 0.1, 0.1), vec![], level, false),
        ("crate", DVec3::splat(0.2), vec![], level, false),
        ("board", v(0.56, 0.019, 0.075), vec![], level, false),
        ("pole", v(1.5, 0.05, 0.05), bar(1.5, 0.05), level, false),
        ("beam", v(1.5, 0.075, 0.0375), vec![], level, false),
    ];
    (list.into_iter())
        .map(|(name, half, points, turn, one)| {
            let corners = if points.is_empty() {
                bar(half.x, half.y.max(half.z))
            } else {
                points.clone()
            };
            let corners = if points.is_empty() {
                (corners.iter())
                    .map(|c| half * v(c.x.signum(), c.y.signum(), c.z.signum()))
                    .collect()
            } else {
                corners
            };
            let at = borne::place(centre(), DVec3::Y, DVec3::Z, (&corners, turn), one);
            (name, load(half, points, at, turn, one))
        })
        .collect()
}

#[test]
fn what_is_carried_is_held_as_a_person_holds_it() {
    let mut wrong = Vec::new();
    for (name, thing) in things() {
        let (animator, bones) = hold(&thing, 90);
        let stoop = animator.states[&KEY].stoop;
        for side in 0..if thing.one_hand { 1 } else { 2 } {
            let s = seen(&thing, &animator, &bones, side);
            println!(
                "{name} {side}: bend {:.0} turn {:.0}, fingers in {:?} mm, palm {:.0} mm, forearm {:.0} mm, trunk {:.2}, faces {:.1}, off {:.0} mm, stoop {:.2}",
                s.bend,
                s.turn,
                s.fingers.map(|f| (f * 1e3).round()),
                s.palm * 1e3,
                s.forearm * 1e3,
                s.trunk,
                s.faces,
                s.off * 1e3,
                stoop[0]
            );
            let deep = s.fingers.into_iter().fold(0.0, f64::max);
            for (what, bad) in [
                ("wrist", s.bend > 40.0),
                ("forearm wrung", s.turn.abs() > 80.0),
                ("fingers in it", deep > 0.003),
                ("palm off it", s.palm.abs() > 0.012),
                ("forearm in it", s.forearm > -0.03),
                ("arm in trunk", s.trunk > 0.05),
                ("not there", s.off > 0.01),
                ("palm on top", s.faces.y < -0.35),
                ("stooping", stoop[0] > 0.02),
            ] {
                if bad {
                    wrong.push(format!("{name} {side}: {what}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What is to go down into a vice is held by what stays over the jaws, taken so or gripped lower
/// down before. (The arm went under the front jaw and up through it; 2026-12-26.)
#[test]
fn no_hand_goes_down_between_the_jaws() {
    // A blank on its edge before them, its lower half to go in.
    let half = DVec3::new(0.16, 0.16, 0.011);
    let mut blank = load(
        half,
        Vec::new(),
        DVec3::new(0.0, 1.0, 0.5),
        DQuat::IDENTITY,
        true,
    );
    let held = |blank: &Load, animator: &Animator| {
        let grasps = animator.states[&KEY].grasps;
        let over: Vec<f64> = (grasps.iter().flatten())
            .map(|g| (blank.frame * g.frame).position.y - blank.frame.position.y)
            .collect();
        println!("the hands {over:.3?} m over the jaws");
        assert!(
            !over.is_empty() && over.iter().all(|o| *o > 0.03),
            "{over:?}"
        );
    };
    let sunk = Some((DVec3::Y, 0.0));
    let (mut animator, _) = hold(&blank, 60);
    blank.sunk = sunk;
    let body = Body::Standing(centre(), DQuat::IDENTITY);
    for _ in 0..90 {
        animator.holding(KEY, Some(&blank));
        animator.bones(KEY, &body, DT, &Flat);
    }
    held(&blank, &animator);
    let (animator, _) = hold(&blank, 60);
    held(&blank, &animator);
}
