//! Building a solid's physics body and wire bytes (split from `solids.rs` for the 400-line rule).

use super::*;
use creeer_math::codec::Writer;
use creeer_math::glam::DMat3;
use creeer_physics::world::hull::Hull;
use creeer_physics::world::shape::Shape;
use creeer_sim::items::kit::Densities;
use creeer_sim::solid::MAX_PHYSICS_HULLS;

/// Physics hulls per branch piece of a compound (the stem piece keeps
/// [`MAX_PHYSICS_HULLS`]): a branch tube merges into two convex hulls. Mass
/// and inertia always come from the solids exactly — only the collision
/// outline is coarser (a bent tube's two hulls deviate from its drawn curve
/// by its bend's sagitta, stated here: the reach law already judges aims
/// against the solid itself, not these hulls). Two hulls per branch keeps a
/// whole crown at a few hundred shapes on its one body instead of ~1000,
/// which detect must test against the ground every awake tick.
const BRANCH_HULLS: usize = 2;

/// Builds a physics [`Body`] for `solid` at world pose `(pos, turn)` with compound hulls capped
/// strictly to [`creeer_sim::solid::MAX_PHYSICS_HULLS`]. Its surface friction and
/// restitution are its material's self pair and law values from pack data
/// (`densities`), falling back to the kernel's untagged values only without data.
pub(in crate::world) fn body_for_solid(
    solid: &SolidBody,
    pos: DVec3,
    turn: DQuat,
    densities: Option<&Densities>,
) -> Option<Body> {
    let (mass, centroid, inertia) = solid.mass_properties();
    if mass <= 1e-4 || !mass.is_finite() {
        return None;
    }
    let hulls = solid.physics_hulls(centroid);
    let mut iter = hulls.into_iter();
    let first = iter.next()?;
    let mut body = Body::rigid_with(Shape::Hull(Arc::new(first)), mass, inertia, pos, DT);
    for hull in iter {
        body.shapes.push((0, Shape::Hull(Arc::new(hull))));
    }
    body.structure.orientation[0] = turn;
    if let Some(d) = densities {
        d.tag(&mut body, &solid.material);
    }
    body.solver.reset_history(&body.structure);
    Some(body)
}

/// A compound's pieces in build order: the root (stem) piece first at the
/// identity pose, then its branch pieces by solid id, each at its pose in the
/// root piece's frame (see `Solids::piece_pose`).
pub(in crate::world) fn compound_pieces(
    solids: &Solids,
    root: EntityId,
) -> Vec<(EntityId, DVec3, DQuat)> {
    let mut out = vec![(root, DVec3::ZERO, DQuat::IDENTITY)];
    for (pid, (r, pos, turn)) in &solids.piece_pose {
        if *r == root {
            out.push((*pid, *pos, *turn));
        }
    }
    out
}

/// A compound's exact `(total mass (kg, wood + bonded foliage), centre of mass
/// in the root piece's frame (m), inertia about that centre in root axes
/// (kg·m²))`, summed from its pieces' solids: each piece's inertia tensor
/// turned into the root frame and shifted to the common centre (parallel
/// axis), its bonded foliage a point mass at the branch's centre. `None` for
/// a compound too light to be a body (≤ 0.1 g of wood).
pub(in crate::world) fn compound_mass(
    solids: &Solids,
    root: EntityId,
    pieces: &[(EntityId, DVec3, DQuat)],
) -> Option<(f64, DVec3, DMat3)> {
    let mut terms: Vec<(f64, DVec3, DMat3)> = Vec::with_capacity(pieces.len());
    for (pid, pos, turn) in pieces {
        let solid = solids.bodies.get(pid)?;
        let (m, c, inertia) = solid.mass_properties();
        let rot = DMat3::from_quat(*turn);
        terms.push((m, *pos + *turn * c, rot * inertia * rot.transpose()));
    }
    for bond in solids.bonds.iter().filter(|b| b.stem == root) {
        let (_, pos, turn) = pieces.iter().find(|(pid, _, _)| *pid == bond.branch)?;
        let solid = solids.bodies.get(&bond.branch)?;
        let (_, c, _) = solid.mass_properties();
        terms.push((bond.foliage_kg, *pos + *turn * c, DMat3::ZERO));
    }
    let total: f64 = terms.iter().map(|(m, _, _)| *m).sum();
    if total <= 1e-4 || !total.is_finite() {
        return None;
    }
    let centre = terms.iter().map(|(m, c, _)| *c * *m).sum::<DVec3>() / total;
    let inertia = terms.iter().fold(DMat3::ZERO, |acc, (m, c, own)| {
        let u = *c - centre;
        acc + *own
            + (DMat3::IDENTITY * u.length_squared() - DMat3::from_cols(u * u.x, u * u.y, u * u.z))
                * *m
    });
    Some((total, centre, inertia))
}

/// One piece's collision hulls in the compound body frame (origin at the
/// compound's centre of mass): its cells turned by its root-frame pose, merged
/// least-bloat to `cap` hulls as single solids merge theirs.
fn piece_hulls(solid: &SolidBody, pos: DVec3, turn: DQuat, centre: DVec3, cap: usize) -> Vec<Hull> {
    let mut groups: Vec<(Vec<DVec3>, f64)> = solid
        .cells()
        .iter()
        .map(|c| {
            (
                c.vertices
                    .iter()
                    .map(|v| turn * *v + pos - centre)
                    .collect(),
                c.volume,
            )
        })
        .collect();
    while groups.len() > cap {
        let mut best_pair = (0usize, 1usize);
        let mut best_bloat = f64::INFINITY;
        for i in 0..groups.len() {
            for j in (i + 1)..groups.len() {
                let (lo, hi) = groups[i].0.iter().chain(&groups[j].0).fold(
                    (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
                    |(lo, hi), p| (lo.min(*p), hi.max(*p)),
                );
                let s = (hi - lo).max(DVec3::ZERO);
                let bloat = s.x * s.y * s.z - (groups[i].1 + groups[j].1);
                if bloat < best_bloat {
                    best_bloat = bloat;
                    best_pair = (i, j);
                }
            }
        }
        let (a, b) = best_pair;
        let (mut verts_b, vol_b) = groups.remove(b);
        groups[a].0.append(&mut verts_b);
        groups[a].1 += vol_b;
    }
    groups
        .into_iter()
        .filter_map(|(pts, _)| {
            let (hull, cen) = Hull::new(&pts).ok()?;
            Some(hull.about(-cen))
        })
        .collect()
}

/// Builds the one physics body of compound `root` standing at its root
/// piece's world pose (`root_origin`, `root_turn`): mass, centre and inertia
/// summed from the pieces, hulls from all of them. Returns the body and the
/// centre of mass in the root frame (the body's node sits there).
pub(in crate::world) fn body_for_compound(
    solids: &Solids,
    root: EntityId,
    root_origin: DVec3,
    root_turn: DQuat,
    densities: Option<&Densities>,
) -> Option<(Body, DVec3)> {
    let pieces = compound_pieces(solids, root);
    let (mass, centre, inertia) = compound_mass(solids, root, &pieces)?;
    let mut hulls: Vec<Hull> = Vec::new();
    for (i, (pid, pos, turn)) in pieces.iter().enumerate() {
        let solid = solids.bodies.get(pid)?;
        let cap = if i == 0 {
            MAX_PHYSICS_HULLS
        } else {
            BRANCH_HULLS
        };
        hulls.extend(piece_hulls(solid, *pos, *turn, centre, cap));
    }
    let mut iter = hulls.into_iter();
    let first = iter.next()?;
    let at = root_origin + root_turn * centre;
    let mut body = Body::rigid_with(Shape::Hull(Arc::new(first)), mass, inertia, at, DT);
    for hull in iter {
        body.shapes.push((0, Shape::Hull(Arc::new(hull))));
    }
    body.structure.orientation[0] = root_turn;
    if let Some(d) = densities
        && let Some(solid) = solids.bodies.get(&root)
    {
        d.tag(&mut body, &solid.material);
    }
    body.solver.reset_history(&body.structure);
    Some((body, centre))
}

/// Encodes `solid.spec()` into compact deterministic bytes for network replication.
pub(in crate::world) fn encode_solid(solid: &SolidBody) -> Vec<u8> {
    let mut w = Writer::new();
    w.put(&solid.spec());
    w.finish()
}

/// Encodes one `SolidCut` change message (rule e).
pub(in crate::world) fn encode_cut(cut: &SolidCut) -> Vec<u8> {
    let mut w = Writer::new();
    w.put(cut);
    w.finish()
}
