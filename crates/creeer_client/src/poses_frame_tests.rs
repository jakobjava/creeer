//! Per-frame sampling (audit-client M3, m14): poses are sampled once a frame and
//! shared, loose things are built once a frame, and the drawn snapshot is built
//! once a frame stamp — the values identical to the uncached builds each time.

use crate::planet_view::PlanetView;
use creeer_math::glam::DVec3;
use creeer_server::client::Status;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A joined singleplayer view with its avatar in the world (as `planet_net_tests` polls).
fn joined_view() -> PlanetView {
    let mut view = PlanetView::singleplayer(false).expect("a game");
    let zero = (DVec3::ZERO, false, DVec3::ZERO);
    let start = Instant::now();
    loop {
        view.session.update(0.01, zero);
        let c = &view.session.connection;
        if c.status() == &Status::Joined && c.avatar().is_some() && c.poses().iter().count() >= 1 {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "never joined");
        std::thread::sleep(Duration::from_millis(10));
    }
    view
}

/// M3: one walking frame asks for drawn poses from the snapshot, the people
/// ground, the crossings and the aim — one shared sample serves them all, and
/// the shared map's values are the clone API's values.
#[test]
fn a_walking_frame_samples_poses_once() {
    let mut view = joined_view();
    // Move the frame stamp on past the settle loop's last sample, so the asks
    // below are the first of their stamp.
    view.session
        .update(1.0 / 60.0, (DVec3::ZERO, false, DVec3::ZERO));
    let c = &view.session.connection;
    let avatar = c.avatar().expect("avatar");
    let up = avatar.position.normalize();
    let heading = DVec3::X.reject_from(up).normalize();
    let eye = creeer_sim::reach::eye(avatar.position, up);
    let camera = crate::planet_view::place(eye, heading);
    let builds0 = c.poses_shared_builds();
    let samples0 = c.pose_samples();
    let snapshot = view.snapshot();
    let _ground = crate::people_ground::PlanetGround::new(&view.terrain, c);
    let mut lines = creeer_render::DebugLines::default();
    crate::crossings::draw_crossings(&mut lines, &camera, c);
    let shared1 = c.poses_shared();
    let shared2 = c.poses_shared();
    let _aimed = c.aim(camera.position, camera.forward(), 10.0);
    assert_eq!(
        c.poses_shared_builds() - builds0,
        1,
        "one shared map built for the whole frame"
    );
    assert_eq!(
        c.pose_samples() - samples0,
        1,
        "one poses sample for the whole frame"
    );
    assert!(
        Arc::ptr_eq(&shared1, &shared2),
        "every caller holds the same shared map"
    );
    assert_eq!(
        *shared1,
        c.poses(),
        "the shared map's values are the clone API's values"
    );
    assert!(!shared1.is_empty(), "the scene has posed entities");
    assert!(snapshot.counts.0 > 0, "the snapshot drew the world in view");
}

/// m14(b): two snapshot asks inside one frame stamp build it once (the source
/// look/parts clones happen on that one build), and the next frame builds again.
#[test]
fn snapshot_is_built_once_per_frame_stamp() {
    let mut view = joined_view();
    let zero = (DVec3::ZERO, false, DVec3::ZERO);
    let builds0 = view.session.snapshot_builds();
    let first = view.session.snapshot();
    let second = view.session.snapshot();
    assert_eq!(
        view.session.snapshot_builds() - builds0,
        1,
        "the second ask in the stamp reuses the build"
    );
    assert_eq!(first.boxes, second.boxes);
    assert_eq!(first.people, second.people, "look/parts values identical");
    assert_eq!(first.counts, second.counts);
    assert_eq!(first.time, second.time);
    assert_eq!(
        format!("{:?}", first.things),
        format!("{:?}", second.things),
        "the drawn things identical"
    );
    assert!(!first.people.is_empty(), "the characters are drawn");
    view.session.update(1.0 / 60.0, zero);
    let _third = view.session.snapshot();
    assert_eq!(
        view.session.snapshot_builds() - builds0,
        2,
        "a new frame stamp builds anew"
    );
}

/// m14(a): the three per-frame things patterns (draw, aim, ground cover) share
/// one build inside a frame stamp; a stamp change or a taken change rebuilds,
/// with contents (order included) as the uncached build gave them.
#[test]
fn things_are_built_once_per_frame_stamp() {
    use crate::loose_view::LooseView;
    let data = crate::content::data();
    let terrain =
        creeer_server::world::load_terrain(&data, crate::planet_net::PLANET).expect("terrain");
    let mut view = LooseView::new(&terrain).expect("scatter");
    let spawn = creeer_server::world::spawn_point(&terrain);
    view.update(&terrain, spawn, (0, 0));
    let rocks = &terrain.planet().geology.rocks;
    let taken_empty: BTreeSet<u64> = BTreeSet::new();
    let laid: BTreeMap<u64, creeer_net::message::Laid> = BTreeMap::new();
    let first = view.things(&taken_empty, &laid, rocks);
    assert!(!first.is_empty(), "something lies about");
    assert_eq!(view.things_builds(), 1, "the first ask builds");
    let second = view.things(&taken_empty, &laid, rocks);
    assert_eq!(view.things_builds(), 1, "the same stamp does not rebuild");
    assert_eq!(first, second, "same contents, same order");
    // A taken change inside the stamp rebuilds (and only drops that thing).
    let mut taken = BTreeSet::new();
    taken.insert(first[0].id);
    let third = view.things(&taken, &laid, rocks);
    assert_eq!(view.things_builds(), 2, "a changed taken set rebuilds");
    assert_eq!(
        third.as_slice(),
        &first[1..],
        "only the taken thing is gone"
    );
    // The next frame stamp (a fresh update) rebuilds again, same contents.
    view.update(&terrain, spawn, (0, 0));
    let fourth = view.things(&taken, &laid, rocks);
    assert_eq!(view.things_builds(), 3, "a new frame stamp rebuilds");
    assert_eq!(fourth, third);
}
