//! The engineer on the style board (G1.3e–g): standing in the base layer and in the starting
//! outfit, fallen (a ragdoll let fall and come to rest), and a sheet of a walk cycle
//! (`--style-board <file> --walk <sheet.png>`), animated as the game animates him.

use crate::animate::feet::Ground;
use crate::animate::hands::Hold;
use crate::animate::{Animator, Body, gait};
use crate::people::People;
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::Look;
use creeer_physics::world::World;
use creeer_physics::world::shape::StaticShape;
use creeer_render::{Camera, Character, DebugLines, Frame, Image, Lighting, Renderer, Scene, Sky};
use creeer_sim::character::{self, bones, ragdoll};

/// The board's ground: the plane y = 0.
pub(crate) struct Flat;

impl Ground for Flat {
    fn under(&self, at: DVec3, _up: DVec3) -> Option<(DVec3, DVec3)> {
        Some((DVec3::new(at.x, 0.0, at.z), DVec3::Y))
    }
    fn depth(&self, _at: DVec3) -> f64 {
        f64::NEG_INFINITY
    }
}

/// How the engineer looks on the board: the first player colour, a middle skin tone, brown
/// hair, wearing `outfit`.
pub(crate) fn look(outfit: &[&str]) -> Look {
    Look {
        colour: 0,
        skin: 4,
        hair: 2,
        outfit: outfit.iter().map(|&w| w.to_owned()).collect(),
    }
}

/// The board's engineers: standing in the base layer and in the starting outfit behind the
/// crates, and one fallen in front of them.
pub fn add(people: &People, scene: &mut Scene) {
    for (x, outfit) in [
        (-0.8, &["base_layer"][..]),
        (0.8, &bones::STARTING_OUTFIT[..]),
    ] {
        let centre = DVec3::new(x, character::heights().0, -1.4);
        let standing = bones::standing_bones(centre, DQuat::from_rotation_y(-0.3 * x));
        scene
            .characters
            .push(people.character(&look(outfit), &standing));
    }
    let lying = fallen(DVec3::new(0.6, 0.0, 1.3));
    scene
        .characters
        .push(people.character(&look(&bones::STARTING_OUTFIT), &lying));
}

/// The ten skin tones side by side in the base layer (G1.3i), lightest on the left, in a scene
/// of their own over `ground`'s slab.
pub fn add_tones(people: &People, scene: &mut Scene) {
    for skin in 0..10u8 {
        let x = (f64::from(skin) - 4.5) * 0.62;
        let centre = DVec3::new(x, character::heights().0, -1.4);
        let standing = bones::standing_bones(centre, DQuat::IDENTITY);
        let look = Look {
            skin,
            ..look(&["base_layer"])
        };
        scene.characters.push(people.character(&look, &standing));
    }
}

/// A ragdoll fallen from standing, tipped over, at rest on the plane, its feet near `at`.
fn fallen(at: DVec3) -> Vec<Frame64> {
    let dt = 1.0 / 60.0;
    let mut world = World::new(dt);
    world.statics.push(StaticShape::Plane {
        normal: DVec3::Y,
        offset: 0.0,
    });
    let mut body = character::body(at, DVec3::Y, dt);
    body.structure.orientation[0] = DQuat::from_rotation_z(0.5) * DQuat::from_rotation_y(0.9);
    body.solver.reset_history(&body.structure);
    let index = world.add(body);
    let parts = ragdoll::fall(&mut world, index);
    for _ in 0..240 {
        world.step();
    }
    let poses: Vec<(DVec3, DQuat)> = (parts.iter())
        .map(|&i| {
            let s = &world.bodies[i].structure;
            (s.position[0], s.orientation[0])
        })
        .collect();
    bones::fallen_bones(&poses)
}

/// A way of going on the sheet: how fast (m/s), seen from ahead, and jumping.
pub type Way = (f64, bool, bool);
/// The ways on the sheet, one under the other: walking, running, and jumping from standing,
/// running and walking.
pub const WAYS: [Way; 8] = [
    (1.4, false, false),
    (1.4, true, false),
    (3.5, false, false),
    (3.5, true, false),
    (0.0, false, true),
    (0.0, true, true),
    (3.5, false, true),
    (1.4, false, true),
];

/// Renders eight frames of the engineer going at `speed` (m/s: walking at 1.4, running at 3.5),
/// seen from his side, or from `ahead` of him, as one sheet: one stride, or a jump from pushing
/// off to standing (or running) again.
pub fn walk_sheet(
    renderer: &mut Renderer,
    people: &People,
    (sky, lighting): (&Sky, &Lighting),
    board: &Scene,
    (speed, ahead, jumps): Way,
) -> Image {
    const FRAMES: u32 = 8;
    let dt = 1.0 / 120.0;
    // Three seconds first, into his stride; and the time from frame to frame.
    let start: f64 = 3.0;
    let between = if jumps {
        0.11
    } else {
        2.0 / gait::at(speed).cadence / f64::from(FRAMES)
    };
    let mut animator = Animator::default();
    let look = look(&bones::STARTING_OUTFIT);
    let mut t = 0.0;
    let mut images = Vec::new();
    while images.len() < FRAMES as usize {
        // Across the board's slab, beside its crates; jumping, as a body thrown up falls.
        let flies = (t - start).max(0.0);
        let high = character::JUMP_SPEED * flies - 0.5 * 9.806_65 * flies * flies;
        let high = if jumps { high.max(0.0) } else { 0.0 };
        let centre = DVec3::new(4.5, character::heights().0 + high, speed * t - 3.5);
        let bones = animator.bones(1, &Body::Standing(centre, DQuat::IDENTITY), dt, &Flat);
        #[allow(clippy::cast_precision_loss)] // eight at most
        if t >= start + 0.03 + between * images.len() as f64 {
            let mut camera = Camera::new(DVec3::new(centre.x + 3.2, 1.0, centre.z));
            camera.yaw = std::f64::consts::FRAC_PI_2;
            if ahead {
                camera.position = DVec3::new(centre.x, 1.0, centre.z + 3.2);
                camera.yaw = 0.0;
            }
            let mut scene = board.clone();
            scene.characters.clear();
            let drawn: Character = people.character(&look, &bones);
            scene.characters.push(drawn);
            images.push(renderer.capture(Frame {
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
            }));
        }
        t += dt;
    }
    side_by_side(&images)
}

/// The engineer standing with each tool carried in his right hand in turn (G1.4c), seen from his
/// right side, as one sheet.
pub fn tools_sheet(
    renderer: &mut Renderer,
    people: &mut People,
    (sky, lighting): (&Sky, &Lighting),
    board: &Scene,
) -> Image {
    let centre = DVec3::new(4.5, character::heights().0, 0.0);
    let at = centre + DVec3::new(-3.0, 0.1, 0.01);
    let d = centre - at;
    let mut camera = Camera::new(at);
    camera.yaw = creeer_math::det::atan2(-d.x, -d.z);
    camera.pitch = creeer_math::det::asin(d.y / d.length());
    camera.fov_y = 40f32.to_radians();
    let mut images = Vec::new();
    // Each spawn recipe (tools.ron) made as an item, drawn in his hand as a made
    // thing's parts (W3-4: no catalogue meshes any more — the parts are the tool).
    let data = crate::content::data();
    let densities = creeer_sim::items::kit::Densities::from_data(&data).unwrap_or_default();
    for tool in creeer_sim::tools::Recipe::all(&data).unwrap_or_default() {
        let mut scene = board.clone();
        scene.characters.clear();
        let made = tool.item(&densities).ok().and_then(|item| match item {
            creeer_sim::items::Item::Made(a) => Some(made_view(&a, &densities)),
            _ => None,
        });
        let person = crate::people::DrawnPerson {
            key: 1,
            look: look(&bones::STARTING_OUTFIT),
            body: Body::Standing(centre, DQuat::IDENTITY),
            swing: None,
            captured: None,
            swing_pitch: None,
            swing_aim: None,
            in_hand: Vec::new(),
            holding: None,
            steadying: None,
            made,
        };
        people.draw(&[person], 1.0 / 60.0, &Flat, &mut scene);
        images.push(renderer.capture(Frame {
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
        }));
    }
    side_by_side(&images)
}

/// The right hand close up (G1.4b): gloved and bare, relaxed and closed on a 35 mm handle, as
/// one sheet.
pub fn hands_sheet(
    renderer: &mut Renderer,
    people: &People,
    (sky, lighting): (&Sky, &Lighting),
    board: &Scene,
) -> Image {
    // Beside the board's crates, where the walk goes.
    let centre = DVec3::new(4.5, character::heights().0, 0.0);
    let standing = bones::standing_bones(centre, DQuat::IDENTITY);
    let hand = standing[5].transform_point(bones::centres()[5]);
    // From in front and to the right, a little below the hand, looking at it.
    let at = hand + DVec3::new(-0.4, -0.08, 0.55);
    let d = hand - at;
    let mut camera = Camera::new(at);
    camera.yaw = creeer_math::det::atan2(-d.x, -d.z);
    camera.pitch = creeer_math::det::asin(d.y / d.length());
    camera.fov_y = 24f32.to_radians();
    let mut images = Vec::new();
    for outfit in [&bones::STARTING_OUTFIT[..], &["base_layer"][..]] {
        for hold in [Hold::Relaxed, Hold::Grip(0.0175)] {
            let mut scene = board.clone();
            scene.characters.clear();
            let drawn = people.holding(&look(outfit), &standing, [hold, Hold::Relaxed]);
            scene.characters.push(drawn);
            images.push(renderer.capture(Frame {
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
            }));
        }
    }
    side_by_side(&images)
}

/// The middle `CROP` pixels of images of one size, side by side.
pub(crate) fn side_by_side(images: &[Image]) -> Image {
    const CROP: u32 = 420;
    let (full, h) = (images[0].width, images[0].height);
    let (w, left) = (CROP.min(full), (full - CROP.min(full)) / 2);
    let count = u32::try_from(images.len()).expect("few frames");
    let mut rgba = vec![0u8; (w * count * h * 4) as usize];
    for (k, image) in images.iter().enumerate() {
        for y in 0..h as usize {
            let row = y * full as usize * 4 + left as usize * 4;
            let from = &image.rgba[row..row + w as usize * 4];
            let at = (y * (w * count) as usize + k * w as usize) * 4;
            rgba[at..at + w as usize * 4].copy_from_slice(from);
        }
    }
    Image {
        width: w * count,
        height: h,
        rgba,
    }
}

/// Sheets of one size, one under the other.
pub(crate) fn stacked(sheets: &[Image]) -> Image {
    Image {
        width: sheets[0].width,
        height: sheets.iter().map(|s| s.height).sum(),
        rgba: sheets.iter().flat_map(|s| s.rgba.iter().copied()).collect(),
    }
}

/// A made assembly as the net tells it (parts about their centre, grip at its
/// balance), for drawing on the board.
fn made_view(
    a: &creeer_sim::items::Assembly,
    densities: &creeer_sim::items::kit::Densities,
) -> (Vec<creeer_net::message::Part>, DVec3) {
    use creeer_sim::items::Form;
    let total: f64 = a.parts.iter().map(|p| p.piece.mass()).sum();
    let centroid = a
        .parts
        .iter()
        .fold(DVec3::ZERO, |m, p| m + p.at * p.piece.mass())
        / total.max(1e-9);
    let half = |form: Form| match form {
        Form::Block { size } | Form::Lump { size } => size * 0.5,
        Form::Ball { radius } => DVec3::splat(radius),
        Form::Rod { radius, length } => DVec3::new(length * 0.5, radius, radius),
    };
    let parts = (a.parts.iter())
        .map(|p| creeer_net::message::Part {
            at: p.at - centroid,
            turn: p.turn,
            half: half(p.piece.form),
            colour: densities
                .colour(&p.piece.material)
                .unwrap_or([128, 120, 110]),
            mass: p.piece.mass(),
            twist: p.piece.twist(),
        })
        .collect();
    (parts, DVec3::X * a.swinging().carry - centroid)
}
