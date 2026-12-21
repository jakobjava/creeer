//! GS-6 staged-compound proofs (ADR-0071 addendum): ordinary stick solids
//! bonded in the server registry — no tree anywhere — move/collide/sleep
//! as one body with exact summed mass/inertia and rebuild in place when a
//! piece is worked. Staging mirrors the fall's registry writes
//! (`felling.rs`): bodies, `piece_pose`, one bond per non-root piece, one
//! physics body from `body_for_compound`. Split/aim proofs live in
//! `compound_commit_tests`.

use super::solids::{NodeBond, PIECE_HULLS, body_for_compound};
use super::tests::world;
use super::trees_tests::{put, wait};
use super::*;
use creeer_math::glam::DQuat;
use creeer_sim::solid::{FaceSurface, STEM_GEN, SolidBase, SolidBody, SolidCut, StemRing};

/// One non-root piece as staged: its solid (axis +Z, centred on its own
/// origin), its origin and turn in the root piece's frame, the bond's
/// anchor in each piece's frame (m), the mass riding the bond (kg) and
/// the piece's base radius (m) the junction section is sized on.
pub(super) struct Extra {
    pub(super) solid: SolidBody,
    pub(super) pos: DVec3,
    pub(super) turn: DQuat,
    pub(super) anchor_root: DVec3,
    pub(super) anchor_piece: DVec3,
    pub(super) carried_kg: f64,
    pub(super) base_radius: f64,
}

/// A stick solid: a 12-sided stem along +Z from -length/2 to +length/2 (m),
/// radius (m), grain along its axis — the same shape `ensure_solid` promotes
/// a rod to, authored directly so no tree or loose piece is involved.
pub(super) fn stick(length: f64, radius: f64) -> SolidBody {
    let ring = |z: f64| StemRing {
        center: DVec3::new(0.0, 0.0, z),
        radius,
    };
    SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![ring(-length / 2.0), ring(0.0), ring(length / 2.0)],
            sides: 12,
            bark: true,
            r#gen: STEM_GEN,
        },
        "spruce_green",
        500.0,
        Some(DVec3::Z),
    )
}

/// The flattest ground near spawn (deterministic ± grid, as the log tests
/// stage on): `(feet (m), east, north, up)` orthonormal tangents at `feet`.
pub(super) fn flat_spot(w: &ServerWorld) -> (DVec3, DVec3, DVec3, DVec3) {
    let spawn = w.spawn();
    let up = spawn.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let mut spot = w.ground_under(spawn);
    let mut best = f64::INFINITY;
    for i in -4..=4 {
        for j in -4..=4 {
            #[allow(clippy::cast_precision_loss)]
            let c = spawn + east * (0.5 * i as f64) + north * (0.5 * j as f64);
            let h = |q: DVec3| w.ground_under(q).dot(up);
            let score = (h(c + east * 0.5) - h(c - east * 0.5)).abs()
                + (h(c + north * 0.5) - h(c - north * 0.5)).abs();
            if score < best {
                best = score;
                spot = w.ground_under(c);
            }
        }
    }
    (spot, east, north, up)
}

/// The turn putting a piece's +Z axis along `east` with its +X along `up`
/// (a proper rotation: X×Y=Z with Y = east×up).
pub(super) fn turn_z_to_east(east: DVec3, up: DVec3) -> DQuat {
    DQuat::from_mat3(&creeer_math::glam::DMat3::from_cols(
        up,
        east.cross(up),
        east,
    ))
    .normalize()
}

/// Stages a compound: `root_solid` (its origin at its own centroid) as the
/// root piece at world (`root_origin` (m), `root_turn`), `extras` bonded to
/// it in its frame. Returns `(root id, piece ids root-first)`. One physics
/// body, built by the registry's own builder — the generic seam GS-8's
/// tree birth will also stand its pieces on.
pub(super) fn stage_compound(
    w: &mut ServerWorld,
    root_solid: SolidBody,
    root_origin: DVec3,
    root_turn: DQuat,
    extras: Vec<Extra>,
) -> (EntityId, Vec<EntityId>) {
    let root = w.alloc_id();
    w.solids.bodies.insert(root, root_solid);
    let mut ids = vec![root];
    for extra in extras {
        let pid = w.alloc_id();
        w.solids.bodies.insert(pid, extra.solid);
        w.solids
            .piece_pose
            .insert(pid, (root, extra.pos, extra.turn));
        w.solids.bonds.push(NodeBond {
            stem: root,
            branch: pid,
            foliage_kg: extra.carried_kg,
            stem_local: extra.anchor_root,
            branch_local: extra.anchor_piece,
            break_stress: f64::INFINITY,
            over_ticks: 0,
            base_radius: extra.base_radius,
            drag_area: 0.0,
        });
        ids.push(pid);
    }
    w.solids.bonds.sort_by_key(|b| (b.stem, b.branch));
    let (body, _centre) = body_for_compound(
        &mut w.solids,
        root,
        root_origin,
        root_turn,
        w.items.densities.as_ref(),
    )
    .expect("the staged compound is heavy enough for a body");
    w.add_unlifted_with_id(body, root);
    w.refresh_compound_cache(root);
    (root, ids)
}

/// A two-piece staged compound lying along `east`: a 2 m root stick and a
/// 1.2 m side stick bonded 0.35 m from the root's centre along its axis,
/// centred 0.6 m out sideways in the root frame, carrying `carried_kg`.
pub(super) fn two_piece(
    w: &mut ServerWorld,
    carried_kg: f64,
    drop: f64,
) -> (EntityId, Vec<EntityId>, DVec3) {
    let (feet, east, _north, up) = flat_spot(w);
    let turn = turn_z_to_east(east, up);
    // The side stick's axis (+Z local) along the root frame's +Y.
    let side_turn = DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let origin = feet + up * (0.15 + drop);
    let (root, ids) = stage_compound(
        w,
        stick(2.0, 0.15),
        origin,
        turn,
        vec![Extra {
            solid: stick(1.2, 0.07),
            pos: DVec3::new(0.0, 0.6, 0.35),
            turn: side_turn,
            anchor_root: DVec3::new(0.0, 0.1, 0.35),
            anchor_piece: DVec3::new(0.0, 0.0, -0.5),
            carried_kg,
            base_radius: 0.07,
        }],
    );
    (root, ids, feet)
}

/// Everything laid loose in the world (kg) — the ledger's laid term.
pub(super) fn laid_kg(w: &ServerWorld) -> f64 {
    w.items.laid.values().map(|(item, ..)| item.mass()).sum()
}

#[test]
fn a_compound_moves_collides_and_sleeps_as_one_body() {
    let mut w = world();
    let ada = w.avatar_of("ada");
    let carried = 2.5;
    let (root, ids, feet) = two_piece(&mut w, carried, 0.4);
    let branch = ids[1];
    // Ada stands well clear of the drop.
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let away = w.ground_under(feet + east * -12.0);
    put(&mut w, ada, away);
    // Exact summed mass/inertia (first principles: each piece's own
    // mass/inertia about its centre, turned into the root frame and shifted
    // to the common centre by the parallel-axis term, plus the carried load
    // as a point mass at the branch centre) against the built body's.
    let idx = w.index(root).expect("the compound body");
    let root_solid = w.solids.bodies[&root].clone();
    let branch_solid = w.solids.bodies[&branch].clone();
    let mut terms: Vec<(f64, DVec3, creeer_math::glam::DMat3)> = Vec::new();
    for (solid, pos, turn) in [
        (root_solid.clone(), DVec3::ZERO, DQuat::IDENTITY),
        (
            branch_solid.clone(),
            DVec3::new(0.0, 0.6, 0.35),
            DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2),
        ),
    ] {
        let (m, c, inertia) = solid.mass_properties();
        let rot = creeer_math::glam::DMat3::from_quat(turn);
        terms.push((m, pos + turn * c, rot * inertia * rot.transpose()));
    }
    let (_, branch_centre, _) = terms[1];
    terms.push((carried, branch_centre, creeer_math::glam::DMat3::ZERO));
    let total: f64 = terms.iter().map(|(m, _, _)| *m).sum();
    let centre = terms.iter().map(|(m, c, _)| *c * *m).sum::<DVec3>() / total;
    let inertia = terms
        .iter()
        .fold(creeer_math::glam::DMat3::ZERO, |acc, (m, c, own)| {
            let u = *c - centre;
            acc + *own
                + (creeer_math::glam::DMat3::IDENTITY * u.length_squared()
                    - creeer_math::glam::DMat3::from_cols(u * u.x, u * u.y, u * u.z))
                    * *m
        });
    let s = &w.world.bodies[idx].structure;
    let (body_mass, body_inertia) = (s.total_mass(), s.inertia_of(0));
    assert!(
        (body_mass - total).abs() <= 1e-9 * total,
        "compound mass {body_mass} kg vs summed {total} kg"
    );
    let scale = inertia
        .to_cols_array()
        .iter()
        .map(|v| v.abs())
        .fold(0.0f64, f64::max)
        .max(1.0);
    for (got, want) in body_inertia
        .to_cols_array()
        .iter()
        .zip(inertia.to_cols_array().iter())
    {
        assert!(
            (got - want).abs() <= 1e-9 * scale,
            "compound inertia {got} vs summed {want} (scale {scale})"
        );
    }
    // Dropped 0.4 m: it lands, chocks on the side stick and sleeps as one
    // body — one body, one sleep island — within 2 s of ticks.
    let mut asleep_at: Option<u64> = None;
    for tick in 1..=480u64 {
        wait(&mut w, ada, 1);
        let idx = w.index(root).expect("the compound body");
        if w.world.bodies[idx].sleep.asleep {
            asleep_at = Some(tick);
            break;
        }
    }
    let asleep_at = asleep_at.expect("the compound sleeps");
    assert!(
        asleep_at <= 120,
        "asleep at tick {asleep_at} (> 2 s): compound sleep is a budget (LAWS 11)"
    );
    // At rest with nothing sunk through the ground beyond hull tolerance:
    // every cell vertex of every piece stands on or above the surface.
    let idx = w.index(root).unwrap();
    let s = &w.world.bodies[idx].structure;
    assert!(
        s.velocity[0].length() < 1e-3,
        "still moving: {}",
        s.velocity[0]
    );
    for pid in &ids {
        let (pos, turn) = w.piece_world_pose(*pid).expect("a piece posed");
        for vertex in w.solids.bodies[pid]
            .cells()
            .iter()
            .flat_map(|c| c.vertices.iter())
        {
            let p = pos + turn * *vertex;
            let below = w.ground_under(p).dot(up) - p.dot(up);
            assert!(below < 0.02, "piece vertex {below} m under the surface");
        }
    }
}

/// Cutting into one piece (below: a wedge taken out of the side stick)
/// rebuilds the compound's one body in place: neither piece's world pose
/// moves, the rigid motion (velocity field and spin) rides the rebuilt
/// centre of mass exactly, and the wood ledger closes on the removed
/// wedge alone.
#[test]
fn cutting_one_piece_rebuilds_the_compound_without_moving_it() {
    let mut w = world();
    let carried = 1.75;
    let (root, ids, _feet) = two_piece(&mut w, carried, 1.0);
    let branch = ids[1];
    let idx = w.index(root).unwrap();
    // Give the compound a rigid motion to preserve.
    {
        let s = &mut w.world.bodies[idx].structure;
        s.velocity[0] = DVec3::new(0.4, -0.3, 0.2);
        s.angular_velocity[0] = DVec3::new(0.3, 0.7, -0.2);
    }
    let (root_pose, branch_pose) = (
        w.piece_world_pose(root).expect("root posed"),
        w.piece_world_pose(branch).expect("branch posed"),
    );
    let (old_node, old_vel, old_spin) = {
        let s = &w.world.bodies[idx].structure;
        (s.position[0], s.velocity[0], s.angular_velocity[0])
    };
    let branch_before = w.solids.bodies[&branch].clone();
    let wood_before: f64 = ids.iter().map(|id| w.solids.bodies[id].mass()).sum();
    let mut worked = branch_before.clone();
    let applied = worked.apply(SolidCut::Wedge {
        point: DVec3::new(0.07, 0.0, 0.25),
        into: DVec3::NEG_X,
        edge: DVec3::Y,
        depth: 0.06,
        half_angle: std::f64::consts::FRAC_PI_6,
        half_width: 0.25,
        surface: FaceSurface::CutWood,
    });
    assert!(
        applied.changed && applied.removed_volume > 0.0,
        "the wedge bites"
    );
    let removed_kg = applied.removed_volume * worked.density;
    // The worked piece's material up to the cut: its remaining wood's
    // centroid in the old piece frame. A commit recentres the piece
    // (frame origin rides to the new centroid) — the frame may move, the
    // material may not: this centroid's world point is the invariant.
    let (_, worked_cen, _) = worked.mass_properties();
    let material_before = branch_pose.0 + branch_pose.1 * worked_cen;
    assert_eq!(
        w.commit_solid(branch, worked, None),
        1,
        "one compound, rebuilt"
    );
    // Poses: planet-frame coordinates are ~1e5..1e6 m, so f64 spacing
    // there is ~1e-10..1e-9 m; 1e-6 m is still a thousandth of a
    // millimetre of drift.
    let root_now = w.piece_world_pose(root).expect("root posed");
    assert!(
        (root_now.0 - root_pose.0).length() < 1e-6,
        "root piece origin moved {} m",
        (root_now.0 - root_pose.0).length()
    );
    assert!(
        (root_now.1.conjugate() * root_pose.1).angle_between(DQuat::IDENTITY) < 1e-9,
        "root piece turn moved"
    );
    let branch_now = w.piece_world_pose(branch).expect("branch posed");
    assert!(
        (branch_now.1.conjugate() * branch_pose.1).angle_between(DQuat::IDENTITY) < 1e-9,
        "worked piece turn moved"
    );
    let (_, stored_cen, _) = w.solids.bodies[&branch].mass_properties();
    let material_after = branch_now.0 + branch_now.1 * stored_cen;
    assert!(
        (material_after - material_before).length() < 1e-6,
        "worked piece material moved {} m (frame recentred, matter must not)",
        (material_after - material_before).length()
    );
    // Rigid motion rides the new centre: spin identical, and the velocity
    // at the (unmoved) root origin identical.
    let idx = w.index(root).unwrap();
    let s = &w.world.bodies[idx].structure;
    let (new_node, new_vel, new_spin) = (s.position[0], s.velocity[0], s.angular_velocity[0]);
    assert_eq!(new_spin, old_spin, "spin preserved exactly");
    let at_root_origin = |node: DVec3, vel: DVec3| vel + old_spin.cross(root_pose.0 - node);
    assert!(
        (at_root_origin(new_node, new_vel) - at_root_origin(old_node, old_vel)).length() < 1e-6,
        "rigid velocity field moved"
    );
    // Ledger: wood after + wedge removed = wood before (to 1e-9 relative);
    // the carried load still rides, and the severance cache is fresh.
    let wood_after: f64 = ids.iter().map(|id| w.solids.bodies[id].mass()).sum();
    assert!(
        (wood_before - wood_after - removed_kg).abs() <= 1e-9 * wood_before,
        "wood ledger: before {wood_before}, after {wood_after}, wedge {removed_kg}"
    );
    assert_eq!(
        w.solids
            .bonds
            .iter()
            .find(|b| b.branch == branch)
            .unwrap()
            .foliage_kg,
        carried,
        "the carried load still rides untouched"
    );
    assert!(
        w.compound_cache_fresh(root),
        "cache fresh after the rebuild"
    );
    let cache = &w.solids.compound_cache[&root];
    assert!(
        (cache.total_mass - (wood_after + carried)).abs() <= 1e-9 * wood_after,
        "cached total {} vs wood + carried {}",
        cache.total_mass,
        wood_after + carried
    );
    // Hull budget: root at the single-solid cap, the worked piece at the
    // per-piece cap — never more.
    let shapes = w.world.bodies[idx].shapes.len();
    assert!(
        shapes <= creeer_sim::solid::MAX_PHYSICS_HULLS + PIECE_HULLS,
        "compound carries {shapes} hulls"
    );
}
