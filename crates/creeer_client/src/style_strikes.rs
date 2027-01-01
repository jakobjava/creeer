//! The body close up as it strikes with a stone in its hand (`--style-board <file> --strikes
//! <sheet.png>`; the user, 2026-12-23: "do you not see how he holds the stone"): over a stone at
//! the feet, waiting, raised and at the blow; over one a metre off; and standing at something
//! breast high; each from before its left, before its right and behind.

use crate::animate::feet::Ground;
use crate::animate::grasp::Load;
use crate::animate::{Animator, Body};
use crate::demo::DemoMeshes;
use crate::people::People;
use crate::style_people::look;
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3, Vec3};
use creeer_render::{Camera, DebugLines, Frame, Image, Instance, Lighting, Material, Renderer};
use creeer_render::{Scene, Sky};
use creeer_sim::character::{self, bones};

/// The board's floor.
pub(crate) struct Floor;

impl Ground for Floor {
    fn under(&self, at: DVec3, _: DVec3) -> Option<(DVec3, DVec3)> {
        Some((DVec3::new(at.x, 0.0, at.z), DVec3::Y))
    }
    fn depth(&self, _: DVec3) -> f64 {
        f64::NEG_INFINITY
    }
}

pub(crate) const DT: f64 = 1.0 / 60.0;
/// Each picture's side (pixels), and where he stands on the board.
pub(crate) const SIDE: u32 = 420;
pub(crate) const AT: f64 = 4.5;
/// What is struck (from the feet: up, ahead), and how far through the swing (none: waiting).
const POSES: [(f64, f64, Option<f64>); 7] = [
    (0.03, 0.47, None),
    (0.03, 0.47, Some(0.0)),
    (0.03, 0.47, Some(1.0)),
    (0.03, 1.0, Some(0.0)),
    (0.03, 1.0, Some(1.0)),
    (1.1, 0.7, Some(0.0)),
    (1.1, 0.7, Some(1.0)),
];

fn stone(id: u32, half: DVec3, at: DVec3) -> Load {
    Load {
        id,
        frame: Frame64::from_position(at),
        centre: DVec3::ZERO,
        half,
        grip: DVec3::ZERO,
        one_hand: true,
        points: std::sync::Arc::default(),
        ball: ((half.x - half.y).abs() < 1e-9).then_some(half.x),
        sunk: None,
    }
}

/// The close-up sheets asked for (`--grips <file>`, `--strikes <file>`), drawn and saved.
pub fn asked(
    renderer: &mut Renderer,
    people: &People,
    meshes: &DemoMeshes,
    on: (&Sky, &Lighting),
    board: &Scene,
) -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    for (name, what) in [
        ("--grips", "the right hand close up on what it holds"),
        ("--strikes", "striking with a stone in the hand"),
        ("--putting", "putting a timber down"),
    ] {
        let Some(file) = (args.iter().position(|a| a == name)).and_then(|i| args.get(i + 1)) else {
            continue;
        };
        let sheet = if name == "--grips" {
            crate::style_grips::grips_sheet(renderer, people, meshes, on, board)
        } else if name == "--putting" {
            crate::style_putting::putting_sheet(renderer, people, meshes, on, board)
        } else {
            strikes_sheet(renderer, people, meshes, on, board)
        };
        sheet
            .ok_or("the engineer has no fingers")?
            .save_png(std::path::Path::new(file))?;
        println!("saved {file}: {what} (ADR-0128)");
    }
    Ok(())
}

/// The sheet: a row for each view, a column for each pose.
fn strikes_sheet(
    renderer: &mut Renderer,
    people: &People,
    meshes: &DemoMeshes,
    (sky, lighting): (&Sky, &Lighting),
    board: &Scene,
) -> Option<Image> {
    let centre = DVec3::new(AT, character::heights().0, 0.0);
    let body = Body::Standing(centre, DQuat::IDENTITY);
    let wide = POSES.len();
    let mut sheet = Image {
        width: SIDE * u32::try_from(wide).ok()?,
        height: SIDE * 3,
        rgba: vec![0; SIDE as usize * SIDE as usize * wide * 3 * 4],
    };
    for (column, (high, ahead, swing)) in POSES.into_iter().enumerate() {
        let mut animator = Animator::default();
        animator.set_hands(people.hands()?.clone());
        animator.bones(1, &body, DT, &Floor);
        let at = DVec3::new(AT, high, ahead);
        let struck = stone(9, DVec3::new(0.06, 0.03, 0.05), at);
        let mut held = stone(8, DVec3::splat(0.045), centre);
        let mut posed = Vec::new();
        for _ in 0..90 {
            let trunk = animator.trunk(1).unwrap_or(DVec3::Z);
            held.frame = held.borne(centre, DVec3::Y, trunk);
            animator.holding(1, Some(&held));
            let held = (struck.clone(), false);
            animator.steadying(1, (high < 0.1).then_some(&held));
            animator.swing(1, swing, 0.0);
            animator.aims(1, swing.map(|_| at + DVec3::Y * 0.03));
            posed = animator.bones(1, &body, DT, &Floor);
        }
        let frame = animator.wielded(1).map_or(held.frame, |w| w.1);
        let mut scene = board.clone();
        scene.characters.clear();
        let outfit = &bones::STARTING_OUTFIT[..];
        (scene.characters).push(people.holding(&look(outfit), &posed, animator.holds(1)));
        for (mesh, frame, size) in [
            (meshes.sphere, frame, Vec3::splat(0.09)),
            (meshes.cube, struck.frame, Vec3::new(0.12, 0.06, 0.10)),
        ] {
            scene.add(
                mesh,
                Instance {
                    frame,
                    scale: size,
                    material: Material::dielectric([0.784, 0.631, 0.416], 0.7),
                    heat: None,
                },
            );
        }
        let middle = DVec3::new(AT, if high < 0.1 { 0.55 } else { 1.05 }, 0.4 * ahead);
        let far = if high < 0.1 { 2.3 } else { 3.2 };
        let on = (sky, lighting);
        three_views(&mut sheet, column, renderer, &scene, on, middle, far);
    }
    Some(sheet)
}

/// The `scene` about `middle` in a sheet's `column`: from before its left, before its right and
/// behind, `far` off (m).
pub(crate) fn three_views(
    sheet: &mut Image,
    column: usize,
    renderer: &mut Renderer,
    scene: &Scene,
    (sky, lighting): (&Sky, &Lighting),
    middle: DVec3,
    far: f64,
) {
    let views = [
        DVec3::new(0.9, 0.25, 0.8),
        DVec3::new(-0.9, 0.25, 0.8),
        DVec3::new(-0.5, 0.35, -1.0),
    ];
    for (row, from) in views.into_iter().enumerate() {
        let eye = middle + from.normalize() * far;
        let d = (middle - eye).normalize();
        let mut camera = Camera::new(eye);
        camera.yaw = creeer_math::det::atan2(-d.x, -d.z);
        camera.pitch = creeer_math::det::asin(d.y);
        camera.fov_y = 38f32.to_radians();
        let image = renderer.capture(Frame {
            camera: &camera,
            scene,
            terrain: &[],
            terrain_frames: &[],
            lighting,
            lines: &DebugLines::default(),
            sky: Some(sky),
            heatmap: None,
            overlay: None,
            clear_color: creeer_render::wgpu::Color::BLACK,
        });
        crate::style_grips::into(sheet, &image, (column, row), SIDE);
    }
}
