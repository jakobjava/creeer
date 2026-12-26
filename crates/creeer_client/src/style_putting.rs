//! The body close up as it puts a timber down (`--style-board <file> --putting <sheet.png>`; the
//! user, 2026-12-23: "the upper body looks completely deformed again"): on the ground, a table
//! and a steep bed, before it and aside; each from before its left, before its right and behind.

use crate::animate::grasp::Load;
use crate::animate::{Animator, Body};
use crate::demo::DemoMeshes;
use crate::people::People;
use crate::style_people::look;
use crate::style_strikes::{AT, DT, Floor, SIDE, three_views};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_render::{Image, Instance, Lighting, Material, Renderer, Scene, Sky};
use creeer_sim::character::{self, bones};

/// Where it is put (from the feet: aside, up, ahead), how the surface slopes (rad) and how it is
/// turned on it (rad).
const PLACES: [([f64; 3], f64, f64); 7] = [
    ([0.0, 0.05, 0.6], 0.0, 0.0),
    ([0.3, 0.05, 0.5], 0.0, 0.5),
    ([0.0, 0.8, 0.6], 0.0, 0.0),
    ([-0.3, 0.8, 0.5], 0.0, -0.5),
    ([0.0, 1.09, 0.72], -1.05, 0.0),
    ([0.0, 1.09, 0.72], -1.05, 0.5),
    ([0.0, 1.5, 0.6], 0.0, 0.0),
];
/// The timber's half sizes (m).
const HALF: DVec3 = DVec3::new(0.36, 0.05, 0.04);

/// The sheet: a row for each view, a column for each place.
pub(crate) fn putting_sheet(
    renderer: &mut Renderer,
    people: &People,
    meshes: &DemoMeshes,
    on: (&Sky, &Lighting),
    board: &Scene,
) -> Option<Image> {
    let centre = DVec3::new(AT, character::heights().0, 0.0);
    let body = Body::Standing(centre, DQuat::IDENTITY);
    let mut sheet = Image {
        width: SIDE * u32::try_from(PLACES.len()).ok()?,
        height: SIDE * 3,
        rgba: vec![0; SIDE as usize * SIDE as usize * PLACES.len() * 3 * 4],
    };
    for (column, (place, slope, yaw)) in PLACES.into_iter().enumerate() {
        let mut animator = Animator::default();
        animator.set_hands(people.hands()?.clone());
        animator.bones(1, &body, DT, &Floor);
        let at = DVec3::new(AT, 0.0, 0.0) + DVec3::from_array(place);
        let mut held = Load {
            id: 8,
            frame: Frame64::from_position(centre),
            centre: DVec3::ZERO,
            half: HALF,
            grip: DVec3::ZERO,
            one_hand: true,
            points: std::sync::Arc::default(),
            ball: None,
            sunk: None,
        };
        let mut carried = held.clone();
        let mut posed = Vec::new();
        for k in 0..150 {
            let borne = carried.borne(centre, DVec3::Y, animator.trunk(1).unwrap_or(DVec3::Z));
            carried.frame = borne;
            let turn = DQuat::from_rotation_x(slope) * DQuat::from_rotation_y(yaw) * borne.rotation;
            let part = ((f64::from(k) * DT - 0.5) / 0.4).clamp(0.0, 1.0);
            held.frame = Frame64::new(
                borne.position.lerp(at, part),
                borne.rotation.slerp(turn, part),
            );
            let shoulders = creeer_sim::reach::shoulders(centre, DVec3::Y);
            animator.looking(1, Some((at - shoulders).normalize()));
            animator.holding(1, Some(&held));
            posed = animator.bones(1, &body, DT, &Floor);
        }
        let mut scene = board.clone();
        scene.characters.clear();
        let outfit = &bones::STARTING_OUTFIT[..];
        (scene.characters).push(people.holding(&look(outfit), &posed, animator.holds(1)));
        scene.add(
            meshes.cube,
            Instance {
                frame: held.frame,
                scale: (2.0 * HALF).as_vec3(),
                material: Material::dielectric([0.784, 0.631, 0.416], 0.7),
                heat: None,
            },
        );
        let middle = DVec3::new(AT, if place[1] < 0.1 { 0.6 } else { 1.05 }, 0.3);
        if std::env::args().any(|a| a == "--flanks") {
            let middle = DVec3::new(AT, if place[1] < 0.1 { 0.7 } else { 1.2 }, 0.05);
            three_views(&mut sheet, column, renderer, &scene, on, middle, 1.35);
        } else {
            three_views(&mut sheet, column, renderer, &scene, on, middle, 2.6);
        }
    }
    Some(sheet)
}
