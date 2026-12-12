//! Stake preview behaviour on the reference planet (playtest 2026-12-11, symptom 7):
//! the preview follows the crosshair in both walk and fly, panning translates it without
//! rotating it, it rests on the highest ground under its footprint, a body under the
//! crosshair is projected to the ground beneath it, and clicking pins the current aim.

use super::*;
use creeer_building::draft::{Folio, PlannedMember, Sheet, SheetPlane};
use creeer_terrain::Terrain;
use creeer_terrain::edits::{Brush, Edit, Edits};
use std::sync::Arc;

fn terrain() -> Arc<Terrain> {
    creeer_server::world::load_terrain(&creeer_data::Data::base(), "planets/home.ron")
        .expect("the reference planet")
}

/// A bare connection carrying `terrain` (with `edits` applied), nothing in view.
fn connection(terrain: Arc<Terrain>, edits: Edits) -> Connection {
    let (end, _server) = creeer_net::link::memory();
    let mut connection = Connection::memory(end, "stake-test", 0);
    connection.edits = edits;
    connection.attach_terrain(terrain, &creeer_data::Data::base());
    connection
}

/// The ground surface point on the column through `p` (m, planet-centred).
fn ground_at(terrain: &Terrain, p: DVec3) -> DVec3 {
    let direction = p.normalize();
    direction * (terrain.planet().datum.radius(p) + terrain.surface_height(p))
}

/// A spot whose natural ground varies by under 0.10 m over a disc a stake footprint
/// spans, as `(up, east, north, aim)` in planet-centred metres.
fn flat_spot(terrain: &Terrain) -> (DVec3, DVec3, DVec3, DVec3) {
    let base_up = DVec3::new(0.8, 0.35, 0.42).normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(base_up);
    let offsets = [
        (0.0, 0.0),
        (2.0, 0.0),
        (-2.0, 0.0),
        (0.0, 2.0),
        (0.0, -2.0),
        (2.0, 2.0),
        (-2.0, -2.0),
        (3.5, 0.0),
        (-3.5, 0.0),
    ];
    for step in 0..120 {
        let aim = ground_at(terrain, base_up) + east * f64::from(step) * 3.0;
        let heights: Vec<f64> = offsets
            .iter()
            .map(|(a, b)| ground_at(terrain, aim + east * a + north * b).length())
            .collect();
        let lo = heights.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if hi - lo < 0.10 {
            let up = aim.normalize();
            let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
            return (up, east, north, ground_at(terrain, aim));
        }
    }
    panic!("no flat spot found on the reference planet");
}

fn camera_at(eye: DVec3, target: DVec3) -> Camera {
    crate::planet_view::place(eye, (target - eye).normalize())
}

fn staking(folio: Folio) -> Drafting {
    let mut drafting = Drafting::default();
    drafting.pad.folio = folio;
    drafting.toggle_stake();
    drafting
}

fn axis(frame: &Frame64) -> DVec3 {
    frame.rotation * DVec3::X
}

#[test]
fn panning_does_not_rotate_a_stake_preview() {
    let terrain = terrain();
    let connection = connection(Arc::clone(&terrain), Edits::default());
    let (up, east, north, aim) = flat_spot(&terrain);
    let mut drafting = staking(Folio::starter_footbridge());
    let eye = aim - east * 2.5 + up * 1.8;
    drafting.update(&camera_at(eye, aim), &connection);
    let first = drafting.stake_preview.expect("a preview");
    // Scroll turns the folio by one 15 degree step about its own up.
    assert!(drafting.wheel(1.0, false, false));
    drafting.update(&camera_at(eye, aim), &connection);
    let scrolled = drafting.stake_preview.expect("a preview");
    let turned = axis(&first).dot(axis(&scrolled));
    assert!(
        (0.94..0.99).contains(&turned),
        "one scroll step turns it about 15 degrees, dot {turned}"
    );
    // Pan the view 90 degrees and aim 3 m north: the folio must translate to the new
    // aim point carrying the scrolled yaw, not pivot about the player.
    let aim2 = ground_at(&terrain, aim + north * 3.0);
    let eye2 = aim2 - north * 2.5 + up * 1.8;
    drafting.update(&camera_at(eye2, aim2), &connection);
    let panned = drafting.stake_preview.expect("a preview");
    assert!(
        (panned.position - aim2).length() < 0.35,
        "the preview moved to the new aim point"
    );
    let kept = axis(&scrolled).dot(axis(&panned));
    assert!(
        kept > 0.9999,
        "panning kept the scrolled yaw, axis dot {kept}"
    );
}

#[test]
fn a_stake_preview_follows_the_aim_while_flying() {
    // The fly branch of the planet frame drives `Drafting::update` with a camera that
    // translates and turns freely between frames (no walking); after the fix that call
    // is made in both modes, before the walk/fly split. Here the update is driven the
    // same way in sequence.
    let terrain = terrain();
    let connection = connection(Arc::clone(&terrain), Edits::default());
    let (up, east, north, aim) = flat_spot(&terrain);
    let mut drafting = staking(Folio::starter_footbridge());
    let eye = aim - east * 2.5 + up * 1.8;
    drafting.update(&camera_at(eye, aim), &connection);
    let first = drafting.stake_preview.expect("a preview");
    // Fly up and over: high to the north-west, looking back down at a new aim point.
    let aim2 = ground_at(&terrain, aim + north * 4.0 + east * 1.0);
    let eye2 = aim2 - east * 1.0 - north * 3.0 + up * 5.0;
    drafting.update(&camera_at(eye2, aim2), &connection);
    let flown = drafting.stake_preview.expect("a preview");
    assert!(
        (flown.position - aim2).length() < 0.35,
        "the preview followed the flying aim"
    );
    let kept = axis(&first).dot(axis(&flown));
    assert!(
        kept > 0.9999,
        "flying to the new aim did not rotate the folio, axis dot {kept}"
    );
}

#[test]
fn a_stake_settles_on_the_highest_ground_under_its_footprint() {
    let terrain = terrain();
    let (up, east, _north, aim) = flat_spot(&terrain);
    // Raise the ground at the far end of the starter footbridge by filling a ball
    // whose top stands about 0.4 m over the natural surface there.
    let far = ground_at(&terrain, aim + east * 2.0);
    let rock = terrain
        .planet()
        .geology
        .rocks
        .rock("granite")
        .expect("granite");
    let mut edits = Edits::default();
    edits.push(Edit::Fill(
        Brush::Sphere {
            center: far - far.normalize() * 1.0,
            radius: 1.5,
        },
        rock,
    ));
    let connection = connection(Arc::clone(&terrain), edits);
    // Sanity: the far end really is raised ground now (the natural surface point at
    // the far stringer end is inside the fill).
    let far_end = ground_at(&terrain, aim + east * 1.5);
    assert!(
        terrain.density(far_end + up * 0.2) < 0.0,
        "the fill raised the far end"
    );
    let mut drafting = staking(Folio::starter_footbridge());
    let eye = aim - east * 2.5 + up * 1.8;
    drafting.update(&camera_at(eye, aim), &connection);
    let origin = drafting.stake_preview.expect("a preview");
    let lifted = (origin.position - aim).dot(up);
    assert!(
        lifted > 0.12,
        "the stake was lifted onto the high ground, lifted {lifted} m"
    );
    let slots = drafting.pad.folio.world_slots(origin, None);
    let mut lowest = f64::INFINITY;
    for slot in &slots {
        for corner in slot.corners() {
            let density = terrain.density(corner);
            lowest = lowest.min(density);
            assert!(
                density >= -0.03,
                "no slot corner is buried, density {density} at {corner}"
            );
        }
    }
    assert!(
        lowest < 0.15,
        "the lowest corner rests on the ground, density {lowest}"
    );
}

#[test]
fn a_stake_click_pins_the_current_aim_not_the_cached_preview() {
    let terrain = terrain();
    let connection = connection(Arc::clone(&terrain), Edits::default());
    let (up, east, _north, aim) = flat_spot(&terrain);
    let mut drafting = staking(Folio::starter_footbridge());
    let eye = aim - east * 2.5 + up * 1.8;
    drafting.update(&camera_at(eye, aim), &connection);
    assert!(drafting.stake_preview.is_some(), "a preview stands");
    // Move the aim 3 m east without another update (the last frame in fly mode, or a
    // scroll-then-click batch), then click: what pins is the aim now, not the cache.
    let aim2 = ground_at(&terrain, aim + east * 3.0);
    let eye2 = aim2 - east * 2.5 + up * 1.8;
    assert!(drafting.click(&camera_at(eye2, aim2), &connection));
    let origin = drafting
        .staked
        .expect("the click pinned the stake")
        .origin
        .position;
    assert!(
        (origin - aim2).length() < 0.35,
        "the pinned origin is at the current aim"
    );
    assert!(
        (origin - aim).length() > 1.0,
        "the pinned origin is not the cached preview"
    );
}

#[test]
fn a_stake_aimed_at_a_body_rests_on_the_ground_below_it() {
    use crate::planet_view::PlanetView;
    use creeer_net::entity::EntityId;
    use creeer_net::message::Command;
    use std::time::{Duration, Instant};

    fn run(view: &mut PlanetView, secs: f64) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    let mut view = PlanetView::singleplayer(true).expect("a singleplayer game");
    let joined = Instant::now();
    while view.session.connection.status() != &creeer_server::client::Status::Joined {
        assert!(joined.elapsed() < Duration::from_secs(20), "never joined");
        run(&mut view, 0.05);
    }
    let terrain = Arc::clone(&view.terrain);
    let avatar = view.session.connection.avatar().expect("avatar");
    let up = avatar.position.normalize();
    let (_east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let drop_at = ground_at(&terrain, avatar.position + north * 0.8) + up * 0.2;
    let kit = creeer_sim::items::kit::kit(&creeer_data::Data::base()).expect("the kit");
    let stringer = u8::try_from(
        kit.iter()
            .position(|k| k.name == "stringer")
            .expect("a stringer in the kit"),
    )
    .expect("kit index fits");
    view.send(Command::Kit {
        item: stringer,
        at: drop_at,
    });
    run(&mut view, 1.5);
    let own = view
        .session
        .connection
        .welcome
        .as_ref()
        .expect("joined")
        .avatar;
    let part: EntityId = view
        .session
        .connection
        .poses()
        .into_iter()
        .filter(|(id, _)| *id != own)
        .min_by(|a, b| {
            (a.1.position - drop_at)
                .length()
                .total_cmp(&(b.1.position - drop_at).length())
        })
        .map(|(id, _)| id)
        .expect("the stringer is there");
    let pose = view
        .session
        .connection
        .poses()
        .get(&part)
        .copied()
        .expect("the stringer pose");
    // A small 0.5 m folio whose bottom rests at its origin level, so settling over
    // its footprint is negligible on the flat spawn ground.
    let mut sheet = Sheet::new("Side", SheetPlane::Side, 0.0);
    sheet.members.push(PlannedMember {
        start: [-0.25, 0.075],
        end: [0.25, 0.075],
        width: 0.15,
        thickness: 0.075,
        part_name: Some("stringer".into()),
        on_edge: true,
    });
    view.draft.pad.folio = Folio {
        name: "Aim test".into(),
        sheets: vec![sheet],
    };
    view.draft.toggle_stake();
    let avatar = view.session.connection.avatar().expect("avatar");
    let up = avatar.position.normalize();
    let eye = creeer_sim::reach::eye(avatar.position, up);
    let at = pose.position + up * 0.05;
    let camera = crate::planet_view::place(eye, (at - eye).normalize());
    let hit = view
        .session
        .connection
        .aim(camera.position, camera.forward(), STAKE_REACH)
        .expect("the aim meets the part");
    assert!(hit.body.is_some(), "the aim hit a body, got {hit:?}");
    view.draft.update(&camera, &view.session.connection);
    let origin = view.draft.stake_preview.expect("a preview");
    let up = hit.point.normalize();
    let below = (origin.position - hit.point).dot(up);
    assert!(
        below < -0.08,
        "the stake dropped to the ground below the body, {below} m from the hit"
    );
    let density = terrain.density(origin.position);
    assert!(
        density.abs() < 0.08,
        "the stake origin lies on the ground surface, density {density}"
    );
}

#[test]
fn world_slots_are_cached_against_the_folio_revision() {
    let mut drafting = Drafting::default();
    let origin = creeer_math::Frame64::IDENTITY;
    let first = drafting.cached_slots(origin, Some(0));
    let second = drafting.cached_slots(origin, Some(0));
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "same revision and origin: the built slots are reused, not rebuilt"
    );
    // A folio mutation (revision bump) rebuilds.
    drafting.pad.push_undo();
    let third = drafting.cached_slots(origin, Some(0));
    assert!(!std::sync::Arc::ptr_eq(&first, &third));
    // A different stake origin rebuilds too.
    let moved = creeer_math::Frame64::new(
        creeer_math::glam::DVec3::new(5.0, 0.0, 0.0),
        creeer_math::glam::DQuat::IDENTITY,
    );
    let fourth = drafting.cached_slots(moved, Some(0));
    assert!(!std::sync::Arc::ptr_eq(&third, &fourth));
    assert_eq!(fourth.len(), first.len());
}
