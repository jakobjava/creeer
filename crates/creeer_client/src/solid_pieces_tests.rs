//! Entity solids (ADR-0104's sequel): replicated `Kind::Solid` pieces are cached by
//! byte equality against the spec bytes each entry was built from, so an unchanged
//! solid costs a memcmp, not an FNV fold per frame (m14(c) for entities).

use crate::planet_view::PlanetView;
use crate::solid_view::{fnv64, fnv64_calls, reset_fnv64_calls};
use creeer_math::{codec::Writer, glam::DVec3};
use creeer_net::entity::{EntityId, Kind};
use creeer_render::{MeshArena, MeshId, Scene};
use creeer_server::client::Status;
use creeer_sim::solid::{SolidBase, SolidBody};
use std::time::{Duration, Instant};

/// Serializes the hash-counting tests: the `fnv64` counter is process-wide, one
/// lock for every counting test (standing and entity alike).
use crate::solid_pieces::HASH_LOCK;

const ZERO_INPUT: (DVec3, bool, DVec3) = (DVec3::ZERO, false, DVec3::ZERO);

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

fn enc(s: &SolidBody) -> Vec<u8> {
    let mut w = Writer::new();
    w.put(&s.spec());
    w.finish()
}

fn matter() -> creeer_net::entity::Matter {
    creeer_net::entity::Matter {
        mass: 1.0,
        friction: 0.5,
        restitution: 0.1,
        surface: [1e9, 0.3, 0.002],
        predicted: false,
        colour: None,
        glow: None,
    }
}

/// One replicated solid entity in view at the avatar's id (its pose exists).
fn entity_view() -> (PlanetView, EntityId) {
    let mut view = joined_view();
    let avatar = view
        .session
        .connection
        .welcome
        .as_ref()
        .expect("welcome")
        .avatar;
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.2, 0.1, 0.1),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "spruce_green",
        450.0,
        Some(DVec3::X),
    );
    view.session.connection.kinds.insert(
        avatar,
        Kind::Solid(creeer_net::entity::SolidEntity {
            spec: enc(&solid),
            revision: solid.revision,
            matter: matter(),
            foliage_seed: None,
            pieces: Vec::new(),
            local_pos: creeer_math::glam::DVec3::ZERO,
        }),
    );
    (view, avatar)
}

fn emit_entity_frame(view: &mut PlanetView, arena: &mut MeshArena) -> Scene {
    let mut scene = Scene::default();
    view.solids
        .emit_entities(&view.session.connection, arena, &mut scene);
    scene
}

fn mesh_ids_of(view: &PlanetView, id: EntityId) -> [Option<MeshId>; 6] {
    let c = view
        .solids
        .entities
        .get(&(id, id.0))
        .expect("the entity is cached");
    [c.bark, c.cut, c.natural, c.marks, c.chalk_marks, c.fresh]
}

fn swap_entity_spec(view: &mut PlanetView, id: EntityId, bytes: Vec<u8>) {
    let kind = view.session.connection.kinds.get_mut(&id).expect("told");
    let Kind::Solid(sol) = kind else {
        panic!("a solid");
    };
    sol.spec = bytes;
}

/// m14(c) sequel: two frames over the same replicated entity solid: the second
/// performs no `fnv64` at all for it, and the drawn meshes are the first frame's.
#[test]
fn unchanged_entity_solid_specs_are_not_rehashed_per_frame() {
    let _guard = HASH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut view, id) = entity_view();
    let mut arena = MeshArena::default();
    reset_fnv64_calls();
    let scene1 = emit_entity_frame(&mut view, &mut arena);
    let first_hashes = fnv64_calls();
    assert!(
        first_hashes >= 1,
        "the first frame builds (and hashes) the solid"
    );
    assert!(scene1.instance_count() > 0, "the entity draws");
    let ids1 = mesh_ids_of(&view, id);
    reset_fnv64_calls();
    let scene2 = emit_entity_frame(&mut view, &mut arena);
    assert_eq!(
        fnv64_calls(),
        0,
        "an unchanged entity spec is not re-hashed on the next frame"
    );
    assert_eq!(mesh_ids_of(&view, id), ids1, "the same meshes draw");
    assert_eq!(
        scene2.instance_count(),
        scene1.instance_count(),
        "the same paint instances emit"
    );
}

/// The entity's spec swapped for a cut solid's (longer bytes): rebuilds exactly
/// once on the next frame, its meshes replaced, the cache naming the new spec.
#[test]
fn a_longer_entity_spec_rebuilds_the_paint() {
    let _guard = HASH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut view, id) = entity_view();
    let mut arena = MeshArena::default();
    let first = emit_entity_frame(&mut view, &mut arena);
    let ids1 = mesh_ids_of(&view, id);
    let mut cut = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.2, 0.1, 0.1),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "spruce_green",
        450.0,
        Some(DVec3::X),
    );
    assert!(
        cut.apply(creeer_sim::solid::SolidCut::Wedge {
            point: DVec3::new(0.2, 0.0, 0.0),
            into: DVec3::NEG_X,
            edge: DVec3::Y,
            depth: 0.1,
            half_angle: 0.4,
            half_width: 0.1,
            surface: creeer_sim::solid::FaceSurface::CutWood,
        })
        .changed
    );
    let second = enc(&cut);
    let before = view
        .solids
        .entities_specs
        .get(&(id, id.0))
        .map_or(0, |s| s.len());
    assert!(second.len() > before, "the cut spec grows");
    swap_entity_spec(&mut view, id, second.clone());
    reset_fnv64_calls();
    let scene = emit_entity_frame(&mut view, &mut arena);
    assert_eq!(fnv64_calls(), 1, "one hash for the one rebuild");
    assert_eq!(
        view.solids.entities.get(&(id, id.0)).expect("cached").hash,
        fnv64(&second),
        "the cache names the new spec"
    );
    assert_ne!(mesh_ids_of(&view, id), ids1, "the meshes were rebuilt");
    assert!(scene.instance_count() > 0, "the rebuilt paint draws");
    assert!(first.instance_count() > 0);
}

/// A same-length entity spec change (fatter box, same byte count) still rebuilds:
/// byte equality catches it where a (id, len) key could not.
#[test]
fn a_same_length_entity_spec_change_rebuilds_the_paint() {
    let _guard = HASH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut view, id) = entity_view();
    let mut arena = MeshArena::default();
    let _ = emit_entity_frame(&mut view, &mut arena);
    let before = view
        .session
        .connection
        .kinds
        .get(&id)
        .and_then(|k| match k {
            Kind::Solid(sol) => Some(sol.spec.clone()),
            _ => None,
        })
        .expect("the spec");
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.2000001, 0.1, 0.1),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "spruce_green",
        450.0,
        Some(DVec3::X),
    );
    let second = enc(&solid);
    assert_eq!(second.len(), before.len(), "same byte length");
    assert_ne!(second, before, "but the bytes differ");
    swap_entity_spec(&mut view, id, second.clone());
    reset_fnv64_calls();
    let scene = emit_entity_frame(&mut view, &mut arena);
    assert_eq!(fnv64_calls(), 1, "one hash for the one rebuild");
    assert_eq!(
        view.solids.entities.get(&(id, id.0)).expect("cached").hash,
        fnv64(&second),
        "the cache names the new spec"
    );
    assert!(scene.instance_count() > 0, "the rebuilt paint draws");
}

/// A second change to an already modified object: cut, draw, cut again — each
/// frame rebuilds exactly once, the meshes replaced both times.
#[test]
fn a_second_change_to_an_already_modified_entity_rebuilds_again() {
    let _guard = HASH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut view, id) = entity_view();
    let mut arena = MeshArena::default();
    let _ = emit_entity_frame(&mut view, &mut arena);
    let wedge = |point: DVec3, into: DVec3| creeer_sim::solid::SolidCut::Wedge {
        point,
        into,
        edge: DVec3::Y,
        depth: 0.1,
        half_angle: 0.4,
        half_width: 0.1,
        surface: creeer_sim::solid::FaceSurface::CutWood,
    };
    let mut cut = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.2, 0.1, 0.1),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "spruce_green",
        450.0,
        Some(DVec3::X),
    );
    assert!(
        cut.apply(wedge(DVec3::new(0.2, 0.0, 0.0), DVec3::NEG_X))
            .changed
    );
    swap_entity_spec(&mut view, id, enc(&cut));
    reset_fnv64_calls();
    let _ = emit_entity_frame(&mut view, &mut arena);
    assert_eq!(fnv64_calls(), 1, "the first cut rebuilds once");
    assert_eq!(
        view.solids.entities.get(&(id, id.0)).expect("cached").hash,
        fnv64(
            view.session
                .connection
                .kinds
                .get(&id)
                .and_then(|k| match k {
                    Kind::Solid(sol) => Some(sol.spec.clone()),
                    _ => None,
                })
                .expect("spec")
                .as_slice()
        ),
        "the cache names the cut spec"
    );
    // The second change to the already-modified object: a second wedge past the first.
    assert!(
        cut.apply(wedge(DVec3::new(-0.2, 0.0, 0.0), DVec3::X))
            .changed
    );
    swap_entity_spec(&mut view, id, enc(&cut));
    reset_fnv64_calls();
    let scene = emit_entity_frame(&mut view, &mut arena);
    assert_eq!(fnv64_calls(), 1, "the second cut rebuilds once");
    assert_eq!(
        view.solids.entities.get(&(id, id.0)).expect("cached").hash,
        fnv64(
            view.session
                .connection
                .kinds
                .get(&id)
                .and_then(|k| match k {
                    Kind::Solid(sol) => Some(sol.spec.clone()),
                    _ => None,
                })
                .expect("spec")
                .as_slice()
        ),
        "the cache names the twice-cut spec"
    );
    assert!(scene.instance_count() > 0, "the twice-cut solid draws");
}

/// A compound root with one branch piece: the piece draws at its local pose, and
/// leaving the compound (the server re-tells the root without it) frees its meshes.
#[test]
fn a_piece_leaving_the_compound_frees_its_meshes() {
    let _guard = HASH_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut view = joined_view();
    let welcome = view.session.connection.welcome.as_ref();
    let avatar = welcome.expect("welcome").avatar;
    let root = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.2, 0.1, 0.1),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "spruce_green",
        450.0,
        Some(DVec3::X),
    );
    let branch = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.05, 0.05, 0.3),
            surface: creeer_sim::solid::FaceSurface::CutWood,
        },
        "spruce_green",
        450.0,
        Some(DVec3::Z),
    );
    view.session.connection.kinds.insert(
        avatar,
        Kind::Solid(creeer_net::entity::SolidEntity {
            spec: enc(&root),
            revision: root.revision,
            matter: matter(),
            foliage_seed: None,
            local_pos: DVec3::new(-0.1, 0.0, 0.0),
            pieces: vec![creeer_net::entity::SolidPiece {
                id: 77,
                spec: enc(&branch),
                revision: branch.revision,
                foliage_seed: None,
                local_pos: DVec3::new(0.3, 0.0, 0.0),
                local_turn: creeer_math::glam::DQuat::IDENTITY,
            }],
        }),
    );
    let mut arena = MeshArena::default();
    let scene = emit_entity_frame(&mut view, &mut arena);
    assert!(scene.instance_count() >= 2, "root and piece draw");
    assert!(
        view.solids.entities.contains_key(&(avatar, 77)),
        "the piece is cached"
    );
    // Each drawn where it sits about the centre of mass of both (the trunk of a felled tree was
    // drawn half a metre up itself from where it was: ADR-0170).
    let at = |id: u32| {
        let cached = &view.solids.entities[&(avatar, id)];
        let mesh = cached.natural.or(cached.cut).expect("a mesh");
        scene.instances_of(mesh)[0].frame.position
    };
    assert!((at(77).distance(at(avatar.0)) - 0.4).abs() < 1e-9);
    let live_with = arena.len();
    let kinds = &mut view.session.connection.kinds;
    let kind = kinds.get_mut(&avatar).expect("told");
    let Kind::Solid(sol) = kind else {
        panic!("a solid");
    };
    sol.pieces.clear();
    let scene = emit_entity_frame(&mut view, &mut arena);
    assert!(
        !view.solids.entities.contains_key(&(avatar, 77)),
        "the gone piece's cache is freed"
    );
    assert!(
        !view.solids.entities_specs.contains_key(&(avatar, 77)),
        "its spec cache goes with it"
    );
    assert!(arena.len() < live_with, "its meshes were freed");
    assert_eq!(scene.instance_count(), 1, "only the root draws");
}
