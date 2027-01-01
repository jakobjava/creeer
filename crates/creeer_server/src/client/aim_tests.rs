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
            glow: None,
        },
        foliage_seed: None,
        pieces: Vec::new(),
        local_pos: creeer_math::glam::DVec3::ZERO,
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
                glow: None,
            },
            foliage_seed: None,
            pieces: Vec::new(),
            local_pos: creeer_math::glam::DVec3::ZERO,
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

/// A solid of the given half extents (m) as a `Kind::Solid` and its body.
fn box_solid(half: DVec3) -> (Kind, SolidBody) {
    let body = SolidBody::from_base(
        SolidBase::Box {
            half,
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        500.0,
        Some(DVec3::X),
    );
    let mut w = Writer::new();
    w.put(&body.spec());
    (
        Kind::Solid(SolidEntity {
            spec: w.finish(),
            revision: body.revision,
            matter: Matter {
                mass: 10.0,
                friction: 0.5,
                restitution: 0.0,
                surface: [1e9, 0.3, 0.002],
                predicted: false,
                colour: None,
                glow: None,
            },
            foliage_seed: None,
            pieces: Vec::new(),
            local_pos: creeer_math::glam::DVec3::ZERO,
        }),
        body,
    )
}

/// Aim accuracy at the bench (ADR 00XX, step 4's gate): pitched-down rays
/// from the bench camera (the measured top's own view pose, ~0.6 m off) onto
/// a workpiece solid on the bench top: the point the client's aim reports
/// against the point the solid's world-pose raycast finds. Median over the
/// grid must be within 5 mm, or a scribe line lands where the eye did not
/// put it.
#[test]
fn bench_camera_rays_land_on_the_workpiece_where_the_solid_is() {
    let (end, _server) = creeer_net::link::memory();
    let mut conn = Connection::memory(end, "bench", 0);
    let (bench_id, piece_id) = (EntityId(1), EntityId(2));
    let bench_pos = DVec3::new(0.0, 0.85, 0.0);
    let piece_pos = DVec3::new(0.0, 0.926, 0.0);
    let (bench_kind, bench_body) = box_solid(DVec3::new(0.4, 0.05, 0.25));
    let (piece_kind, piece_body) = box_solid(DVec3::new(0.15, 0.026, 0.15));
    let at = |pos: DVec3| BodyState::new(pos, DQuat::IDENTITY, (DVec3::ZERO, DVec3::ZERO), false);
    let mut sender = Sender::default();
    let view = [
        (bench_id, at(bench_pos), 1.0),
        (piece_id, at(piece_pos), 1.0),
    ];
    for tick in [2, 4] {
        let bytes = sender.write(tick, 0, &view, (usize::MAX, &[]));
        let _ = conn.receiver.read(&bytes);
    }
    conn.kinds.insert(bench_id, bench_kind);
    conn.kinds.insert(piece_id, piece_kind);
    // The bench camera pose from the measured top, as the client computes it.
    let top = creeer_sim::bench_top::bench_top(
        &bench_body,
        bench_pos,
        DQuat::IDENTITY,
        DVec3::new(0.0, 0.9, 0.0),
        DVec3::ZERO,
        DVec3::new(0.0, 1.45, -0.4),
    )
    .expect("the slab measures as a bench top");
    let avatar = DVec3::new(0.0, 1.0, -0.55);
    let (cam_pos, cam_fwd) = top.view_from(0.0, avatar);
    assert!(
        ((cam_pos - top.point).length() - 0.6).abs() < 0.01,
        "the bench camera stands ~0.6 m off: {}",
        (cam_pos - top.point).length()
    );
    assert!(
        cam_fwd.dot(top.up) < -0.8,
        "pitched down at the top: {cam_fwd}"
    );
    let depth = top.up.cross(top.tangent).normalize();
    let mut errors: Vec<f64> = Vec::new();
    for a in [-0.12, -0.06, 0.0, 0.06, 0.12] {
        for b in [-0.1, -0.05, 0.0, 0.05, 0.1] {
            let aim_at = piece_pos + DVec3::Y * 0.026 + depth * a + top.tangent * b;
            let dir = (aim_at - cam_pos).normalize();
            let aimed = conn
                .aim(cam_pos, dir, 2.0)
                .unwrap_or_else(|| panic!("ray at {aim_at} met nothing"));
            assert_eq!(aimed.body, Some(piece_id), "the workpiece, not the bench");
            let direct = piece_body
                .raycast(cam_pos - piece_pos, dir, 2.0)
                .map(|h| piece_pos + h.point)
                .expect("the direct raycast meets the workpiece");
            errors.push((aimed.point - direct).length());
        }
    }
    errors.sort_by(|a, b| a.total_cmp(b));
    let median = errors[errors.len() / 2];
    let max = *errors.last().expect("a grid");
    println!(
        "bench aim accuracy: {} rays, median {median:.6} m, max {max:.6} m",
        errors.len()
    );
    assert!(median <= 0.005, "median {median} m over the 5 mm gate");
    assert!(max <= 0.005, "max {max} m");
}
