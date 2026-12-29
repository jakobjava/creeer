//! The engineer's jacket on his body with an arm raised (`people_skin.rs`).

use super::*;
use crate::animate::{Animator, Body, feet, hands::Hands};
use creeer_art::palette::Palette;
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3, Vec3};
use creeer_render::skin::DualQuat;
use creeer_sim::character::{self, bones};
use std::collections::HashMap;

/// A hand below the armpit (m up).
const RIBS: f64 = 1.28;

struct Floor;
impl feet::Ground for Floor {
    fn under(&self, at: DVec3, _: DVec3) -> Option<(DVec3, DVec3)> {
        Some((DVec3::new(at.x, 0.0, at.z), DVec3::Y))
    }
    fn depth(&self, _: DVec3) -> f64 {
        f64::NEG_INFINITY
    }
}

fn model() -> Model {
    let data = crate::content::data();
    let palette = Palette::from_data(&data).expect("palette");

    Model::read(data.binary("models/engineer.glb").expect("he"), &palette).expect("model")
}

/// By vertex: where it was at rest, where it is, and the trunk's share of it.
type Cloth = HashMap<u32, (DVec3, DVec3, f32)>;

/// Where each vertex of the jacket (its finest level) is with the arms posed as `bones`, where it
/// was at rest, and the trunk's share of it; the trunk's and the upper arms' only.
fn posed(model: &Model, bones: &[Frame64]) -> Cloth {
    let frames: Vec<Option<DualQuat>> = (model.bones.iter())
        .map(|b| {
            let frame = match b.name.as_str() {
                "shoulder.R" => Some(Upper::of(0).unturned(bones)),
                "shoulder.L" => Some(Upper::of(1).unturned(bones)),
                n => (bones::SEGMENT_NAMES.iter())
                    .position(|s| *s == n)
                    .map(|s| bones[s]),
            }?;
            let (turn, at) = (frame.rotation.as_quat(), frame.position.as_vec3());
            Some(DualQuat::from_rigid(turn, at))
        })
        .collect();
    (jacket(model).flatten().copied())
        .filter_map(|i| {
            let v = &model.vertices[i as usize];
            let by: Vec<(DualQuat, f32)> = (0..4)
                .filter(|&k| v.weights[k] > 0.0)
                .map(|k| Some((frames[usize::from(v.bones[k])]?, v.weights[k])))
                .collect::<Option<_>>()?;
            let trunk = (0..4)
                .filter(|&k| model.bones[usize::from(v.bones[k])].name == "torso")
                .map(|k| v.weights[k])
                .sum();
            let p = Vec3::from(v.position);
            let now = DualQuat::blend(&by).point(p).as_dvec3();
            Some((i, (p.as_dvec3(), now, trunk)))
        })
        .collect()
}

/// The jacket's triangles at its finest level.
fn jacket(model: &Model) -> impl Iterator<Item = &[u32]> {
    (model.parts.iter())
        .filter(|p| p.piece == "jacket" && p.level == 0)
        .flat_map(|p| model.indices[p.first..p.first + p.count].chunks(3))
}

/// The cloth, half the trunk's or more, squashed to less than half its width one way (cm²).
fn creased(model: &Model, at: &Cloth) -> f64 {
    let mut out = 0.0;
    for t in jacket(model) {
        let [Some(a), Some(b), Some(c)] = [t[0], t[1], t[2]].map(|i| at.get(&i)) else {
            continue;
        };
        let (e, f) = (b.0 - a.0, c.0 - a.0);
        let area = e.cross(f).length() / 2.0;
        if a.2 + b.2 + c.2 < 1.5 || area < 1e-8 {
            continue;
        }
        // The less of the two principal stretches of the map from the one triangle to the other.
        let (g, h) = (b.1 - a.1, c.1 - a.1);
        let u = e.normalize();
        let w = f.reject_from(u).normalize();
        let p = g / e.dot(u);
        let q = (h - p * f.dot(u)) / f.dot(w);
        let (p2, q2, pq) = (p.length_squared(), q.length_squared(), p.dot(q));
        let least = 0.5 * (p2 + q2) - creeer_math::det::hypot(0.5 * (p2 - q2), pq);
        if least < 0.25 {
            out += area * 1e4;
        }
    }
    out
}

/// An arm held any way and turned about itself as far as it goes: the ribs stay where they are,
/// and turning the arm alone moves neither them nor the shoulder blade.
#[test]
fn the_ribs_stay_as_the_arm_moves() {
    let mut model = model();
    let hands = Hands::new(&model.bones).expect("fingers");
    wind_along_the_arms(&mut model).expect("wound");
    for v in &model.vertices {
        assert!((v.weights.iter().sum::<f32>() - 1.0).abs() < 1e-3);
    }
    let mut animator = Animator::default();
    animator.set_hands(hands);
    let centre = DVec3::new(0.0, character::heights().0, 0.0);
    let body = Body::Standing(centre, DQuat::IDENTITY);
    let standing = animator.bones(1, &body, 0.02, &Floor);
    let [shoulder, elbow] = Upper::of(0).ends();
    let hangs = (elbow - shoulder).normalize();
    for (name, way) in [
        ("hanging", hangs),
        ("ahead", DVec3::Z),
        ("ahead and down", DVec3::new(0.0, -1.0, 1.0)),
        ("across", DVec3::new(0.6, -0.5, 1.0)),
        ("out", DVec3::NEG_X),
        ("up", DVec3::new(-0.3, 1.0, 0.3)),
    ] {
        let mut still: Option<Cloth> = None;
        for turn in [0.0f64, -80.0, 80.0] {
            let mut bones = standing.clone();
            let q = DQuat::from_rotation_arc(hangs, way.normalize())
                * DQuat::from_axis_angle(hangs, turn.to_radians());
            let q = (bones[1].rotation * q).normalize();
            let arm = Frame64::new(bones[1].transform_point(shoulder) - q * shoulder, q);
            (bones[3], bones[4], bones[5]) = (arm, arm, arm);
            let at = posed(&model, &bones);
            let (mut ribs, mut wound) = (0.0f64, 0.0f64);
            for (i, (rest, now, trunk)) in &at {
                if *trunk <= 0.5 {
                    continue;
                }
                // (The ribs: the trunk's from a hand below the armpit down.)
                if rest.y < RIBS {
                    let along = bones[1].inverse().transform_point(*now) - *rest;
                    ribs = ribs.max(along.length());
                }
                if let Some((_, was, _)) = still.as_ref().and_then(|s| s.get(i)) {
                    wound = wound.max((*now - *was).length());
                }
            }
            let creased = creased(&model, &at);
            println!(
                "{name}, turned {turn}: ribs {:.0} mm along, {:.0} mm by its turn, {creased:.0} cm2 creased",
                ribs * 1e3,
                wound * 1e3
            );
            // (Overhead a jacket rides up.)
            let most = if name == "up" { 0.045 } else { 0.03 };
            assert!(ribs < most, "{name} {turn}: the ribs go {ribs} m with it");
            assert!(creased < 140.0, "{name} {turn}: {creased} cm2 creased");
            assert!(wound < 0.06, "{name} {turn}: it winds them {wound} m along");
            still.get_or_insert(at);
        }
    }
}
