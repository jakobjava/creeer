//! The right hand close up on what it holds (ADR-0128: "the hands have to look natural too"),
//! to judge its grips by (`--style-board <file> --grips <sheet.png>`): at ease, on a tool's
//! handle, a thin one held as a pencil is, a stick, a stone, a flake, a board's edge and a broad flat side; each from the thumb's
//! side, from in front of the palm and from the back of the hand; a row gloved.

use crate::animate::hands::Hold;
use crate::demo::DemoMeshes;
use crate::people::People;
use crate::style_people::look;
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3, Vec3};
use creeer_render::{Camera, DebugLines, Frame, Image, Instance, Lighting, Material, Renderer};
use creeer_render::{Scene, Sky};
use creeer_sim::character::{self, bones};

/// What is held, in the hand's own axes (x out of the palm, y across it past the index finger, z
/// down it) from the palm's skin at the fingers' roots: a bar along y or a ball `r` thick, or a
/// box of these half sizes.
#[derive(Clone, Copy)]
enum Thing {
    Nothing,
    Handle(f64),
    Pencil(f64),
    /// A knife: its handle's radius; the handle 110 mm, its blade 95 on from it.
    Knife(f64),
    Bar(f64),
    Ball(f64),
    Block(DVec3),
}

const THINGS: [Thing; 9] = [
    Thing::Nothing,
    Thing::Handle(0.0175),
    Thing::Pencil(0.0125),
    Thing::Knife(0.0135),
    Thing::Bar(0.015),
    Thing::Ball(0.045),
    Thing::Block(DVec3::new(0.012, 0.05, 0.04)),
    Thing::Block(DVec3::new(0.02, 0.3, 0.1)),
    Thing::Block(DVec3::new(0.15, 0.2, 0.2)),
];
/// Each picture's side (pixels).
const SIDE: u32 = 360;

/// How far `p` is from a box of half sizes `h` about the origin (m, negative within).
fn from_box(p: DVec3, h: DVec3) -> f64 {
    let q = p.abs() - h;
    q.max(DVec3::ZERO).length() + q.max_element().min(0.0)
}

/// The sheet: a row for each view, a column for each thing.
pub fn grips_sheet(
    renderer: &mut Renderer,
    people: &People,
    meshes: &DemoMeshes,
    (sky, lighting): (&Sky, &Lighting),
    board: &Scene,
) -> Option<Image> {
    let hands = people.hands()?;
    let centre = DVec3::new(4.5, character::heights().0, 0.0);
    let mut standing = bones::standing_bones(centre, DQuat::IDENTITY);
    // The arm held out before him, clear of his body.
    let shoulder = standing[3].transform_point(bones::joints()[2].2);
    let up = DQuat::from_rotation_x(-1.3) * DQuat::from_rotation_z(-0.3);
    for bone in &mut standing[3..6] {
        *bone = Frame64::new(
            shoulder + up * (bone.position - shoulder),
            up * bone.rotation,
        );
    }
    let shape = hands.shapes()[0];
    let palm = shape.rest(Hold::Open);
    let sign = shape.palm_sign();
    let mut sheet = Image {
        width: SIDE * 9,
        height: SIDE * 3,
        rgba: vec![0; (SIDE * SIDE * 9 * 3 * 4) as usize],
    };
    for (column, thing) in THINGS.into_iter().enumerate() {
        // Its middle in the palm's frame, and how far a point there is from it.
        let (middle, apart): (DVec3, Box<dyn Fn(DVec3) -> f64>) = match thing {
            Thing::Nothing | Thing::Handle(_) | Thing::Pencil(_) | Thing::Knife(_) => {
                (DVec3::ZERO, Box::new(|_| 1.0))
            }
            Thing::Bar(r) => (
                DVec3::new(r, 0.0, -0.01),
                Box::new(move |p| creeer_math::det::hypot(p.x, p.z) - r),
            ),
            Thing::Ball(r) => (DVec3::new(r, 0.0, -0.01), Box::new(move |p| p.length() - r)),
            Thing::Block(h) => {
                // (Its edge under the fingers' roots, past the palm.)
                let z = if h.z > 0.05 { h.z - 0.09 } else { 0.0 };
                (DVec3::new(h.x, 0.0, z), Box::new(move |p| from_box(p, h)))
            }
        };
        let middle = DVec3::new(middle.x * sign, middle.y, middle.z);
        let to_thing = palm.inverse();
        let hold = match thing {
            Thing::Nothing => Hold::Relaxed,
            Thing::Handle(r) => Hold::Grip(r),
            Thing::Pencil(r) => Hold::Pinch(r),
            Thing::Knife(r) => Hold::Slant(r),
            _ => Hold::Fitted(hands.fit(0, &|p| apart(to_thing.transform_point(p) - middle))),
        };
        let mut scene = board.clone();
        scene.characters.clear();
        let outfit = &bones::STARTING_OUTFIT[..];
        scene
            .characters
            .push(people.holding(&look(outfit), &standing, [hold, Hold::Relaxed]));
        let frame = standing[5]
            * match thing {
                Thing::Handle(r) => hands.grip(0, r),
                Thing::Knife(r) => shape.rest(Hold::Slant(r)),
                Thing::Pencil(r) => {
                    shape.rest(Hold::Pinch(r)) * Frame64::from_position(DVec3::Y * -0.06)
                }
                _ => palm * Frame64::from_position(middle),
            };
        let mut draw = |mesh, turn: DQuat, size: DVec3| {
            #[allow(clippy::cast_possible_truncation)] // metres, to the GPU's f32
            let s = size.as_vec3();
            scene.add(
                mesh,
                Instance {
                    frame: frame * Frame64::new(DVec3::ZERO, turn),
                    scale: Vec3::new(s.x, s.y, s.z),
                    material: Material::dielectric([0.784, 0.631, 0.416], 0.7),
                    heat: None,
                },
            );
        };
        match thing {
            Thing::Nothing => {}
            Thing::Handle(r) | Thing::Bar(r) => {
                draw(
                    meshes.cylinder,
                    DQuat::IDENTITY,
                    DVec3::new(2.0 * r, 0.5, 2.0 * r),
                );
            }
            Thing::Pencil(r) => draw(
                meshes.cylinder,
                DQuat::IDENTITY,
                DVec3::new(2.0 * r, 0.18, 2.0 * r),
            ),
            Thing::Knife(r) => {
                draw(
                    meshes.cylinder,
                    DQuat::IDENTITY,
                    DVec3::new(2.0 * r, 0.11, 2.0 * r),
                );
                draw(meshes.cube, DQuat::IDENTITY, DVec3::new(0.0027, 0.3, 0.02));
            }
            Thing::Ball(r) => draw(meshes.sphere, DQuat::IDENTITY, DVec3::splat(2.0 * r)),
            Thing::Block(h) => draw(meshes.cube, DQuat::IDENTITY, h * 2.0),
        }
        let hand = standing[5].transform_point(palm.position + shape.palm * 0.02);
        let way = |v: DVec3| standing[5].rotation * v;
        let (across, out, down) = (way(shape.across), way(shape.palm), way(shape.down));
        let views = [
            across + out * 0.35,
            out + across * 0.35,
            across * 0.6 - out + down * 0.2,
        ];
        for (row, from) in views.into_iter().enumerate() {
            let at = hand + from.normalize() * 0.55;
            let d = (hand - at).normalize();
            let mut camera = Camera::new(at);
            camera.yaw = creeer_math::det::atan2(-d.x, -d.z);
            camera.pitch = creeer_math::det::asin(d.y);
            camera.fov_y = 26f32.to_radians();
            let image = renderer.capture(Frame {
                camera: &camera,
                scene: &scene,
                terrain: &[],
                terrain_frames: &[],
                lighting,
                lines: &DebugLines::default(),
                sky: Some(sky),
                heatmap: None,
                overlay: None,
                clear_color: creeer_render::wgpu::Color::BLACK,
            });
            into(&mut sheet, &image, (column, row), SIDE);
        }
    }
    Some(sheet)
}

/// The middle square of `image`, scaled to `side` pixels, into the sheet's place.
pub fn into(sheet: &mut Image, image: &Image, (column, row): (usize, usize), side: u32) {
    let (side, wide) = (side as usize, sheet.width as usize);
    let (w, h) = (image.width as usize, image.height as usize);
    let square = w.min(h);
    for y in 0..side {
        for x in 0..side {
            let from =
                ((y * square / side + (h - square) / 2) * w + x * square / side + (w - square) / 2)
                    * 4;
            let at = ((row * side + y) * wide + column * side + x) * 4;
            sheet.rgba[at..at + 4].copy_from_slice(&image.rgba[from..from + 4]);
        }
    }
}
