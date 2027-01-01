//! Audit-client m14(c): an unchanged standing solid's spec bytes must not be
//! re-hashed every frame to test staleness (its length grows with cut
//! history), and the tree/stress views share the frame's one poses sample.
//! The drawn paint/meshes are identical either way; marks ride the rebuild.

use super::*;
use crate::physics_sandbox::PhysicsSnapshot;
use crate::planet_view::PlanetView;
use crate::solid_pieces::HASH_LOCK;
use crate::stress_view::StressView;
use creeer_math::codec::Writer;
use creeer_math::glam::DVec3;
use creeer_net::message::TreeCut;
use creeer_render::{MeshArena, MeshId, Scene};
use creeer_server::client::Status;
use creeer_server::world::site::Inspection;
use creeer_sim::solid::{MARK_LINE, SolidBase, SolidBody, StemRing};
use std::time::{Duration, Instant};

/// Serializes the hash-counting tests: the `fnv64` counter is process-wide,
/// so parallel emit work in another test must not land inside a count (one lock
/// for every counting test, standing and entity alike).
const ZERO_INPUT: (DVec3, bool, DVec3) = (DVec3::ZERO, false, DVec3::ZERO);

/// A joined singleplayer view with its avatar in the world (as
/// `poses_frame_tests` polls).
fn joined_view() -> PlanetView {
    let mut view = PlanetView::singleplayer(false).expect("a game");
    let start = Instant::now();
    loop {
        view.session.update(0.01, ZERO_INPUT);
        let c = &view.session.connection;
        if c.status() == &Status::Joined && c.avatar().is_some() && !c.poses().is_empty() {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "never joined");
        std::thread::sleep(Duration::from_millis(10));
    }
    view
}

/// A curved stem of the given ring radii (m), as a carved lower trunk's
/// solid: fixed-size fields, so equal ring counts encode equal lengths.
fn stem(material: &str, radii: [f64; 4]) -> SolidBody {
    let rings = [
        (0.0, radii[0]),
        (0.7, radii[1]),
        (1.4, radii[2]),
        (2.1, radii[3]),
    ]
    .into_iter()
    .map(|(z, radius)| StemRing {
        center: DVec3::new(0.0, 0.0, z),
        radius,
    })
    .collect();
    SolidBody::from_base(
        SolidBase::CurvedStem {
            rings,
            sides: 10,
            bark: true,
            r#gen: creeer_sim::solid::STEM_GEN,
        },
        material,
        450.0,
        Some(DVec3::Z),
    )
}

fn spec_bytes(solid: &SolidBody) -> Vec<u8> {
    let mut w = Writer::new();
    w.put(&solid.spec());
    w.finish()
}

/// A joined view whose connection tells of one notched standing tree (the
/// tree nearest the avatar), its spec bytes and its species' wood.
fn notched_view() -> (PlanetView, u64, String, Vec<u8>) {
    let mut view = joined_view();
    let avatar = view.session.connection.avatar().expect("avatar");
    view.update_trees(avatar.position);
    let trees = view.trees.as_ref().expect("trees about the camera");
    let near = trees.nearest(avatar.position, 0.0).expect("a tree about");
    let (standing, forest) = trees.standing(near.id).expect("the nearest tree stands");
    let wood = forest.species[usize::from(standing.species)].wood.clone();
    let bytes = spec_bytes(&stem(&wood, [0.16, 0.15, 0.145, 0.14]));
    view.session.connection.trees.insert(
        near.id,
        TreeCut {
            id: near.id,
            z: 0.8,
            cuts: Vec::new(),
            down: false,
            solid: bytes.clone(),
        },
    );
    (view, near.id, wood, bytes)
}

/// One frame of standing-notch drawing into a fresh scene.
fn emit_frame(view: &mut PlanetView, arena: &mut MeshArena) -> Scene {
    let mut scene = Scene::default();
    let trees = view.trees.as_ref().expect("trees about the camera");
    view.solids.emit_standing_notches(
        trees,
        &crate::part_meshes::PartMeshes::default(),
        &view.session.connection,
        arena,
        &mut scene,
    );
    scene
}

fn mesh_ids(view: &PlanetView, id: u64) -> [Option<MeshId>; 6] {
    let c = view.solids.standing.get(&id).expect("the notch is cached");
    [c.bark, c.cut, c.natural, c.marks, c.chalk_marks, c.fresh]
}

fn swap_spec(view: &mut PlanetView, id: u64, bytes: Vec<u8>) {
    view.session
        .connection
        .trees
        .get_mut(&id)
        .expect("the notch is told")
        .solid = bytes;
}

/// m14(c): two frames over the same standing solid: the second performs no
/// `fnv64` at all for it, and the drawn meshes are the first frame's.
#[test]
fn unchanged_solid_specs_are_not_rehashed_per_frame() {
    let _guard = HASH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut view, id, _wood, _bytes) = notched_view();
    let mut arena = MeshArena::default();
    reset_fnv64_calls();
    let scene1 = emit_frame(&mut view, &mut arena);
    let first_hashes = fnv64_calls();
    assert!(
        first_hashes >= 1,
        "the first frame builds (and hashes) the solid"
    );
    assert!(scene1.instance_count() > 0, "the notch draws");
    let ids1 = mesh_ids(&view, id);
    reset_fnv64_calls();
    let scene2 = emit_frame(&mut view, &mut arena);
    assert_eq!(
        fnv64_calls(),
        0,
        "an unchanged spec is not re-hashed on the next frame"
    );
    assert_eq!(mesh_ids(&view, id), ids1, "the same meshes draw");
    assert_eq!(
        scene2.instance_count(),
        scene1.instance_count(),
        "the same paint instances emit"
    );
}

/// m14(c): a grown spec (a mark laid: 49 more spec bytes) rebuilds exactly
/// once on the next frame, its marks riding that same rebuild.
#[test]
fn a_longer_spec_rebuilds_the_paint() {
    let _guard = HASH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut view, id, wood, first) = notched_view();
    let mut arena = MeshArena::default();
    let _ = emit_frame(&mut view, &mut arena);
    let mut marked = stem(&wood, [0.16, 0.15, 0.145, 0.14]);
    assert!(
        marked.lay_mark(
            DVec3::new(0.15, 0.0, 0.7),
            DVec3::new(0.145, 0.0, 1.4),
            MARK_LINE,
        ),
        "the mark lays"
    );
    let second = spec_bytes(&marked);
    assert!(
        second.len() > first.len(),
        "the marked spec is longer ({} > {})",
        second.len(),
        first.len()
    );
    swap_spec(&mut view, id, second.clone());
    reset_fnv64_calls();
    let scene = emit_frame(&mut view, &mut arena);
    assert_eq!(fnv64_calls(), 1, "one hash for the one rebuild");
    assert_eq!(
        view.solids.standing.get(&id).expect("cached").hash,
        fnv64(&second),
        "the cache now names the new spec"
    );
    assert!(scene.instance_count() > 0, "the rebuilt paint draws");
}

/// m14(c): a same-length spec change (fatter rings, same byte count) still
/// rebuilds. This forbids keying staleness on (id, len) alone: such a key
/// would leave the first frame's paint standing over different wood.
#[test]
fn a_same_length_spec_change_rebuilds_the_paint() {
    let _guard = HASH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut view, id, wood, first) = notched_view();
    let mut arena = MeshArena::default();
    let _ = emit_frame(&mut view, &mut arena);
    let second = spec_bytes(&stem(&wood, [0.20, 0.19, 0.185, 0.18]));
    assert_eq!(
        second.len(),
        first.len(),
        "fatter rings, same spec length: a len-only key cannot tell them apart"
    );
    assert_ne!(second, first, "but the bytes themselves differ");
    swap_spec(&mut view, id, second.clone());
    reset_fnv64_calls();
    let scene = emit_frame(&mut view, &mut arena);
    assert_eq!(fnv64_calls(), 1, "one hash for the one rebuild");
    assert_eq!(
        view.solids.standing.get(&id).expect("cached").hash,
        fnv64(&second),
        "the cache now names the new spec, not the same-length old one"
    );
    assert!(scene.instance_count() > 0, "the rebuilt paint draws");
}

/// The tree and stress views join the frame's one shared poses sample: one
/// stamp consuming both builds at most one shared map, equal to the clone
/// API's values.
#[test]
fn tree_and_stress_views_share_one_poses_sample() {
    let mut view = joined_view();
    view.session.update(1.0 / 60.0, ZERO_INPUT);
    let avatar = view.session.connection.avatar().expect("avatar");
    view.update_trees(avatar.position);
    let builds0 = view.session.connection.poses_shared_builds();
    let mut snapshot = PhysicsSnapshot::default();
    view.trees
        .as_ref()
        .expect("trees about the camera")
        .draw(&mut snapshot, &view.session.connection);
    let mut arena = MeshArena::default();
    let meshes = crate::demo::DemoMeshes::register(&mut arena);
    let mut scene = Scene::default();
    let seen = Inspection {
        shares: Vec::new(),
        failures: Vec::new(),
    };
    StressView { on: true }.draw_when(&mut scene, &meshes, &view.session.connection, &seen, true);
    let builds = view.session.connection.poses_shared_builds() - builds0;
    assert!(
        builds <= 1,
        "one shared poses sample serves both views (built {builds})"
    );
    assert_eq!(
        *view.session.connection.poses_shared(),
        view.session.connection.poses(),
        "the shared values are the clone API's values"
    );
}
