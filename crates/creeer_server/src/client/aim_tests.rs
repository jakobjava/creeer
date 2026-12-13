use super::member_ray;
use crate::client::Connection;
use creeer_math::codec::Writer;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::{EntityId, Kind, Matter, SolidEntity};
use creeer_net::quant::BodyState;
use creeer_net::snapshot::Sender;
use creeer_physics::world::ray::capsule_ray;
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};

#[test]
fn a_ray_hits_a_flat_rectangular_board_at_its_exact_face_not_its_capsule() {
    // 150 × 50 mm flat deck board (hy = 0.075 horizontal along Z, hz = 0.025 vertical along Y).
    let member = (DVec3::new(-0.5, 0.0, 0.0), DVec3::new(0.5, 0.0, 0.0));
    let hit = member_ray(
        DVec3::new(0.0, 2.0, 0.0),
        DVec3::NEG_Y,
        member,
        0.075,
        Some(([0.075, 0.025], DVec3::Z)),
    )
    .expect("hits top face");
    assert!((hit - 1.975).abs() < 1e-9, "expected 1.975 m, got {hit}");
}

/// One editable solid's spec bytes (a wooden box of half extent `half` m, at `revision`:
/// the protocol bumps the revision with every changed spec, and the aim cache keys on it).
fn solid_kind(half: f64, revision: u32) -> Kind {
    let body = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::splat(half),
            surface: FaceSurface::CutWood,
        },
        "spruce_green",
        450.0,
        Some(DVec3::X),
    );
    let mut w = Writer::new();
    w.put(&body.spec());
    Kind::Solid(SolidEntity {
        spec: w.finish(),
        revision,
        matter: Matter {
            mass: 1.0,
            friction: 0.5,
            restitution: 0.0,
            surface: [1e9, 0.3, 0.002],
            predicted: false,
            colour: None,
        },
        foliage_seed: None,
        pieces: Vec::new(),
    })
}

/// A connection seeing three solids: one squarely on the +X ray (2 m), two far off it.
/// Aiming 120 times must decode each solid exactly once (an undecoded solid is not culled
/// by a blind reach — see the long-trunk test below — so the distant two decode on the first
/// aim and are culled by their true bounds thereafter), and a changed spec (revision bumped,
/// as a cut does) must decode exactly once more. Before the cache this decoded every solid
/// on every aim (and counted none of them).
#[test]
fn aim_decodes_each_solid_once() {
    let (end, _server) = creeer_net::link::memory();
    let mut conn = Connection::memory(end, "aim", 0);
    let (near, far_a, far_b) = (EntityId(1), EntityId(2), EntityId(3));
    let at = |pos: DVec3| BodyState::new(pos, DQuat::IDENTITY, (DVec3::ZERO, DVec3::ZERO), false);
    let mut sender = Sender::default();
    let view = [
        (near, at(DVec3::new(2.0, 0.0, 0.0)), 1.0),
        (far_a, at(DVec3::new(30.0, 20.0, 0.0)), 1.0),
        (far_b, at(DVec3::new(50.0, 0.0, 30.0)), 1.0),
    ];
    for tick in [2, 4] {
        let bytes = sender.write(tick, 0, &view, (usize::MAX, &[]));
        let _ = conn.receiver.read(&bytes);
    }
    conn.kinds.insert(near, solid_kind(0.2, 0));
    conn.kinds.insert(far_a, solid_kind(0.2, 0));
    conn.kinds.insert(far_b, solid_kind(0.3, 0));
    for _ in 0..120 {
        let hit = conn
            .aim(DVec3::ZERO, DVec3::X, 40.0)
            .expect("the near solid is squarely on the ray");
        assert_eq!(hit.body, Some(near));
        assert!((hit.distance - 1.8).abs() < 0.01, "face at 1.8 m: {hit:?}");
    }
    assert_eq!(
        conn.aim_shapes_built(),
        3,
        "120 aims over 3 solids decode each solid exactly once"
    );
    // A new shape for the same entity (a cut, revision bumped with it): decoded once more.
    conn.kinds.insert(near, solid_kind(0.3, 1));
    let hit = conn
        .aim(DVec3::ZERO, DVec3::X, 40.0)
        .expect("still aimed at");
    assert!(
        (hit.distance - 1.7).abs() < 0.01,
        "new face at 1.7 m: {hit:?}"
    );
    assert_eq!(
        conn.aim_shapes_built(),
        4,
        "the changed spec decoded once more"
    );
    for _ in 0..120 {
        let _ = conn.aim(DVec3::ZERO, DVec3::X, 40.0);
    }
    assert_eq!(conn.aim_shapes_built(), 4, "and then never again");
}

/// A long solid (a 12 m felled trunk is one solid from notch to top) aimed at across its
/// length, beyond the blind pre-decode reach from its centre: the FIRST aim must hit (before
/// the fix the 4 m pre-decode cull passed the ray through the visible trunk until some
/// other aim happened to decode the solid — striking depended on aim history).
#[test]
fn a_first_aim_at_a_long_solid_hits_across_its_whole_length() {
    let (end, _server) = creeer_net::link::memory();
    let mut conn = Connection::memory(end, "aim", 0);
    let trunk = EntityId(7);
    let at = BodyState::new(
        DVec3::ZERO,
        DQuat::IDENTITY,
        (DVec3::ZERO, DVec3::ZERO),
        false,
    );
    let mut sender = Sender::default();
    for tick in [2, 4] {
        let bytes = sender.write(tick, 0, &[(trunk, at, 1.0)], (usize::MAX, &[]));
        let _ = conn.receiver.read(&bytes);
    }
    // A 12 m trunk along X (half 6 m), 0.4 m thick.
    let body = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(6.0, 0.2, 0.2),
            surface: FaceSurface::CutWood,
        },
        "spruce_green",
        450.0,
        Some(DVec3::X),
    );
    let mut w = Writer::new();
    w.put(&body.spec());
    conn.kinds.insert(
        trunk,
        Kind::Solid(SolidEntity {
            spec: w.finish(),
            revision: body.revision,
            matter: Matter {
                mass: 30.0,
                friction: 0.5,
                restitution: 0.0,
                surface: [1e9, 0.3, 0.002],
                predicted: false,
                colour: None,
            },
            foliage_seed: None,
            pieces: Vec::new(),
        }),
    );
    // From 5 m along the trunk off its centre, looking along +Z at its far-from-centre span:
    // off-line distance 5 m > the old blind 4 m reach, yet the trunk is squarely there.
    let hit = conn
        .aim(DVec3::new(5.0, 0.0, -5.0), DVec3::Z, 40.0)
        .expect("the first aim across the long trunk hits it");
    assert_eq!(hit.body, Some(trunk));
    assert!((hit.distance - 4.8).abs() < 0.01, "face at 4.8 m: {hit:?}");
    assert_eq!(
        conn.aim_shapes_built(),
        1,
        "decoded once, on that first aim"
    );
    let again = conn
        .aim(DVec3::new(5.0, 0.0, -5.0), DVec3::Z, 40.0)
        .expect("and every aim after");
    assert_eq!(again.body, Some(trunk));
    assert_eq!(conn.aim_shapes_built(), 1, "never decoded again");
}

#[test]
fn a_ray_meets_a_members_round_side_and_misses_beside_it() {
    let member = (DVec3::new(-1.0, 0.0, 0.0), DVec3::new(1.0, 0.0, 0.0));
    // The shared capsule ray answers (distance, normal); aim needs only the distance:
    // a ray 5 m above the axis, aimed straight down at a 0.1 m radius member, meets its
    // round side 4.9 m along, and misses 0.2 m to the side or from below.
    let hit = capsule_ray(DVec3::new(0.3, 5.0, 0.0), DVec3::NEG_Y, member, 0.1).map(|(t, _)| t);
    assert!((hit.expect("meets it") - 4.9).abs() < 1e-12);
    assert!(capsule_ray(DVec3::new(0.3, 5.0, 0.2), DVec3::NEG_Y, member, 0.1).is_none());
    assert!(capsule_ray(DVec3::new(0.3, -5.0, 0.0), DVec3::NEG_Y, member, 0.1).is_none());
}
