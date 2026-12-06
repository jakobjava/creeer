use super::*;
use crate::animate::feet::Ground;
use crate::animate::{Animator, Body, skeleton};
use creeer_math::glam::{DQuat, DVec3};
use creeer_server::play::Play;
use creeer_server::play::bridge_demo::bridge_demo_world;
use creeer_server::play::record::Act;
use creeer_server::play::scenes::terrain;
use creeer_server::world::site::BridgeSite;

/// A query's cost on the reference planet (G1.3g's budget): a walking character makes
/// about six a frame.
#[test]
fn the_ground_under_a_foot_is_found_quickly_and_on_the_surface() {
    let terrain =
        creeer_server::world::load_terrain(&creeer_data::Data::base(), "planets/home.ron")
            .expect("the reference planet");
    let ground = PlanetGround::terrain(&terrain);
    let up = DVec3::new(0.3, 0.9, 0.2).normalize();
    let surface = up * (terrain.planet().datum.radius(up) + terrain.surface_height(up));
    let queries = 2000u32;
    let start = std::time::Instant::now();
    let mut found = None;
    for k in 0..queries {
        let at = surface + up * 0.5 + DVec3::X * (f64::from(k) * 1e-5);
        found = std::hint::black_box(ground.under(at, up));
    }
    let each = start.elapsed().as_secs_f64() * 1e3 / f64::from(queries);
    println!("a ground query takes {each:.4} ms");
    let (point, normal) = found.expect("ground under the point");
    assert!(
        terrain.density(point).abs() < 1e-3,
        "{}",
        terrain.density(point)
    );
    assert!(normal.dot(up) > 0.5);
    assert!(each * 6.0 < 0.05, "{each} ms a query");
}

/// Above a dug gully (where the dig capsule's gradient points downward above its axis), terrain
/// queries must return `None` rather than a phantom mid-air surface with an inverted normal.
#[test]
fn gully_has_no_phantom_surface_above_it() {
    let terrain = terrain();
    let world = bridge_demo_world(terrain.clone());
    let site = BridgeSite::of(&world, 1);
    let up = site.middle.normalize();
    let ground = PlanetGround::terrain(&terrain);
    for dx in [-0.4, 0.0, 0.4] {
        let deck_level = site.middle + site.across * dx + up * 0.20;
        let hit = ground.under(deck_level + up * 0.5, up);
        assert!(
            hit.is_none(),
            "phantom terrain hit over gully at dx={dx}: {hit:?}"
        );
    }
}

/// Standing and walking across the built footbridge over the 1.8 m gully finds the wooden deck
/// (including across the 10 cm gaps between deck boards), keeps both boots upright on the deck,
/// and never folds the knees or pops into airborne flight.
#[test]
fn character_stands_and_walks_on_bridge_deck_without_floating() {
    let terrain = terrain();
    let world = bridge_demo_world(terrain.clone());
    let site = BridgeSite::of(&world, 1);
    let mut play = Play::new(world, "bridge_ground", &["ada"], &terrain);
    // Let the bridge settle and reach the client's playback snapshots.
    for _ in 0..30 {
        play.tick(&[Act::default()]);
    }
    let up = site.middle.normalize();
    let ground = PlanetGround::new(&terrain, play.client(0));
    let expected_deck = site.middle + up * 0.20;

    // Sample right across the middle of the deck: over boards AND over the 10 cm gaps between them.
    for k in -4..=4 {
        let along_bridge = f64::from(k) * 0.0625;
        let probe = expected_deck + site.across * along_bridge;
        let (pt, n) = ground
            .under(probe + up * 0.5, up)
            .expect("deck surface under foot");
        let err = (pt - probe).dot(up).abs();
        assert!(
            err < 0.04,
            "deck height error {err:.3} m at x={along_bridge}"
        );
        assert!(n.dot(up) > 0.9, "deck normal not upward: {n:?}");
    }

    // Animate standing and walking across the bridge over the gully.
    let height = creeer_sim::character::heights().0;
    let rot = DQuat::from_rotation_arc(DVec3::Y, up);
    let mut animator = Animator::default();
    let dt = 1.0 / 60.0;
    // Standing still on the middle of the bridge deck.
    for _ in 0..30 {
        let body = Body::Standing(expected_deck + up * height, rot);
        let bones = animator.bones(1, &body, dt, &ground);
        for side in 0..2 {
            let bend = bones[skeleton::THIGH[side]]
                .rotation
                .angle_between(bones[skeleton::SHANK[side]].rotation)
                .to_degrees();
            assert!(bend < 20.0, "standing knee folded to {bend:.1}°");
            let foot_up = bones[skeleton::FOOT[side]].rotation * DVec3::Y;
            assert!(
                foot_up.dot(up) > 0.9,
                "boot flipped: dot={}",
                foot_up.dot(up)
            );
        }
    }
    // Walking continuously across the bridge deck from near end over the gully to the far end.
    let mut walker = Animator::default();
    for frame in 0..90 {
        let t = f64::from(frame) * dt;
        let pos = expected_deck + site.across * (-0.9 + 1.2 * t);
        let body = Body::Standing(pos + up * height, rot);
        let bones = walker.bones(2, &body, dt, &ground);
        assert!(
            walker.feet(2).is_some(),
            "character entered airborne mode while walking on bridge deck at frame {frame}"
        );
        for side in 0..2 {
            let foot_up = bones[skeleton::FOOT[side]].rotation * DVec3::Y;
            assert!(foot_up.dot(up) > 0.3, "walking boot flipped on bridge");
            let bend = bones[skeleton::THIGH[side]]
                .rotation
                .angle_between(bones[skeleton::SHANK[side]].rotation)
                .to_degrees();
            assert!(
                bend < 95.0,
                "walking knee folded to {bend:.1}° on bridge at frame {frame}"
            );
        }
    }
}
