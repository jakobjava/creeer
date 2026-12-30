//! Building a solid's physics body and wire bytes (split from `solids.rs` for the 400-line rule).

use super::*;
use creeer_math::codec::Writer;
use creeer_math::glam::DMat3;
use creeer_physics::world::hull::Hull;
use creeer_physics::world::shape::Shape;
use creeer_sim::items::kit::Densities;
use creeer_sim::solid::MAX_PHYSICS_HULLS;

/// Physics hulls per non-root piece of a compound (the root piece keeps
/// [`MAX_PHYSICS_HULLS`]): each attached piece merges into two convex hulls.
/// Mass and inertia always come from the solids exactly — only the collision
/// outline is coarser (a bent tube's two hulls deviate from its drawn curve
/// by its bend's sagitta, stated here: the reach law already judges aims
/// against the solid itself, not these hulls). Kept on severed pieces too so
/// a freed piece does not quadruple its hull count at severance (LAWS 4/11).
pub(in crate::world) const PIECE_HULLS: usize = 2;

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
    body_for_solid_capped(solid, pos, turn, densities, MAX_PHYSICS_HULLS)
}

/// Builds a physics [`Body`] for `solid` at world pose `(pos, turn)` with at most
/// `cap` merged convex hulls (mass and inertia remain exact from the solid).
pub(in crate::world) fn body_for_solid_capped(
    solid: &SolidBody,
    pos: DVec3,
    turn: DQuat,
    densities: Option<&Densities>,
    cap: usize,
) -> Option<Body> {
    let (mass, centroid, inertia) = solid.mass_properties();
    if mass <= 1e-4 || !mass.is_finite() {
        return None;
    }
    let hulls = if cap >= MAX_PHYSICS_HULLS {
        solid.physics_hulls(centroid)
    } else {
        piece_hulls(solid, DVec3::ZERO, DQuat::IDENTITY, centroid, cap)
    };
    let mut iter = hulls.into_iter();
    let first = iter.next()?;
    let mut body = Body::rigid_with(Shape::Hull(Arc::new(first)), mass, inertia, pos, DT);
    for hull in iter {
        body.shapes.push((0, Shape::Hull(Arc::new(hull))));
    }
    body.structure.orientation[0] = turn;
    if let Some(d) = densities {
        d.tag_solid(&mut body, solid);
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

/// Piece `pid`'s exact local measures as `mass_properties` returns them, memoised
/// by (piece id, revision) in [`Solids::piece_measures`]: the first read derives
/// them, a revision bump misses and replaces the entry, so repeated compound
/// rebuilds (a rooted crown's per-scan restands) do not re-derive every piece.
pub(in crate::world) fn piece_measures_of(solids: &mut Solids, pid: EntityId) {
    let rev = match solids.bodies.get(&pid) {
        Some(s) => s.revision,
        None => return,
    };
    if solids
        .piece_measures
        .get(&pid)
        .is_some_and(|&(r, _)| r == rev)
    {
        return;
    }
    let m = {
        let s = solids.bodies.get(&pid).expect("just read");
        s.mass_properties()
    };
    solids.piece_measures.insert(pid, (rev, m));
}

/// The memoised measures of piece `pid` at `solid`'s revision, if some rebuild
/// already derived them ([`piece_measures_of`]); `None` before the first read.
pub(in crate::world) fn piece_measures_cached(
    solids: &Solids,
    pid: EntityId,
    solid: &SolidBody,
) -> Option<(f64, DVec3, DMat3)> {
    solids.piece_measures.get(&pid).and_then(|&(rev, m)| {
        if rev == solid.revision {
            Some(m)
        } else {
            None
        }
    })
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
    let mut terms: Vec<(f64, DVec3, DMat3)> = Vec::with_capacity(pieces.len() * 2);
    let mut piece_centres: Vec<(EntityId, DVec3)> = Vec::with_capacity(pieces.len());
    for (pid, pos, turn) in pieces {
        let solid = solids.bodies.get(pid)?;
        let (m, c, inertia) = solids
            .piece_hulls
            .get(pid)
            .filter(|h| h.revision == solid.revision)
            .map_or_else(
                || {
                    piece_measures_cached(solids, *pid, solid).unwrap_or_else(|| solid.mass_properties())
                },
                |h| (h.mass, h.centroid, h.inertia),
            );
        let rot = DMat3::from_quat(*turn);
        let c_root = *pos + *turn * c;
        piece_centres.push((*pid, c_root));
        terms.push((m, c_root, rot * inertia * rot.transpose()));
    }
    for bond in solids.bonds.iter().filter(|b| b.stem == root) {
        let (_, c_root) = piece_centres.iter().find(|(pid, _)| *pid == bond.branch)?;
        terms.push((bond.foliage_kg, *c_root, DMat3::ZERO));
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
            // High-facet curved non-root pieces (e.g. 20-sided twigs) have 40+
            // vertices per merged group and would emit ~44 ground contacts per
            // hull from thin sliver facets; build a tight 6-face OBB directly
            // without running Quickhull on the full vertex cloud.
            if cap < MAX_PHYSICS_HULLS
                && pts.len() > 24
                && let Some((obb, ocen)) = obb_hull(&pts)
            {
                return Some(obb.about(-ocen));
            }
            let (hull, cen) = Hull::new(&pts).ok()?;
            if cap < MAX_PHYSICS_HULLS
                && hull.faces().len() > 12
                && let Some((obb, ocen)) = obb_hull(&pts)
            {
                return Some(obb.about(-ocen));
            }
            Some(hull.about(-cen))
        })
        .collect()
}

/// Tight 6-face tapered frustum (`Hull`, 8 vertices) around `pts`, aligned to
/// the point cloud's true end-to-end chord and orthogonal cross axes, tapering
/// the cross-section separately at each half so slender twigs keep their real
/// thickness and aerodynamic profile instead of a fat box (LAWS 4/11).
fn obb_hull(pts: &[DVec3]) -> Option<(Hull, DVec3)> {
    if pts.len() < 4 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    let mean = pts.iter().copied().sum::<DVec3>() / pts.len() as f64;
    // Two-pass farthest-pair gives the true end-to-end chord `u` of a slender piece.
    let far_a = pts.iter().copied().max_by(|a, b| {
        (*a - mean)
            .length_squared()
            .total_cmp(&(*b - mean).length_squared())
    })?;
    let far_b = pts.iter().copied().max_by(|a, b| {
        (*a - far_a)
            .length_squared()
            .total_cmp(&(*b - far_a).length_squared())
    })?;
    let u = (far_b - far_a).normalize_or_zero();
    if u == DVec3::ZERO {
        return None;
    }
    let far2 = pts.iter().copied().max_by(|a, b| {
        let pa = (*a - far_a).reject_from(u).length_squared();
        let pb = (*b - far_a).reject_from(u).length_squared();
        pa.total_cmp(&pb)
    })?;
    let v = (far2 - far_a).reject_from(u).normalize_or_zero();
    let v = if v == DVec3::ZERO {
        u.any_orthonormal_vector()
    } else {
        v
    };
    let w = u.cross(v).normalize();
    let (mut u_lo, mut u_hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &p in pts {
        let pu = p.dot(u);
        u_lo = u_lo.min(pu);
        u_hi = u_hi.max(pu);
    }
    if u_hi - u_lo < 1e-4 {
        return None;
    }
    let u_mid = 0.5 * (u_lo + u_hi);
    let mut lo = [[f64::INFINITY; 2]; 2];
    let mut hi = [[f64::NEG_INFINITY; 2]; 2];
    for &p in pts {
        let side = usize::from(p.dot(u) > u_mid);
        let pv = p.dot(v);
        let pw = p.dot(w);
        lo[side][0] = lo[side][0].min(pv);
        hi[side][0] = hi[side][0].max(pv);
        lo[side][1] = lo[side][1].min(pw);
        hi[side][1] = hi[side][1].max(pw);
    }
    // Fall back to full cross bounds if one half had no points, and enforce
    // minimum non-degenerate thickness so Quickhull succeeds on thin shards.
    for s in 0..2 {
        let other = 1 - s;
        for ax in 0..2 {
            if !lo[s][ax].is_finite() {
                lo[s][ax] = lo[other][ax];
                hi[s][ax] = hi[other][ax];
            }
            if hi[s][ax] - lo[s][ax] < 1e-4 {
                let mid = 0.5 * (lo[s][ax] + hi[s][ax]);
                lo[s][ax] = mid - 5e-5;
                hi[s][ax] = mid + 5e-5;
            }
        }
    }
    let mut corners = Vec::with_capacity(8);
    for (s, &x) in [u_lo, u_hi].iter().enumerate() {
        for &y in &[lo[s][0], hi[s][0]] {
            for &z in &[lo[s][1], hi[s][1]] {
                corners.push(u * x + v * y + w * z);
            }
        }
    }
    Hull::new(&corners).ok()
}

/// Puts each of `pieces` (the root first) into [`Solids::piece_hulls`], those unchanged since
/// they were last put there left as they are: what a compound's body is built of, and what the
/// ground under it is judged by (`winkler.rs`). `None` where a piece has no solid.
pub(in crate::world) fn keep_piece_hulls(
    solids: &mut Solids,
    pieces: &[(EntityId, DVec3, DQuat)],
) -> Option<()> {
    for (i, &(pid, pos, turn)) in pieces.iter().enumerate() {
        let cap = if i == 0 {
            MAX_PHYSICS_HULLS
        } else {
            PIECE_HULLS
        };
        let solid = solids.bodies.get(&pid)?;
        let revision = solid.revision;
        let hit = solids.piece_hulls.get(&pid).is_some_and(|c| {
            c.revision == revision && c.cap == cap && c.pos == pos && c.turn == turn
        });
        if hit {
            continue;
        }
        let (mass, centroid, inertia) = solid.mass_properties();
        let hulls = piece_hulls(solid, pos, turn, DVec3::ZERO, cap);
        let kept = CachedPieceHulls {
            revision,
            pos,
            turn,
            cap,
            mass,
            centroid,
            inertia,
            hulls,
        };
        solids.piece_hulls.insert(pid, kept);
    }
    Some(())
}

/// Builds the one physics body of compound `root` standing at its root
/// piece's world pose (`root_origin`, `root_turn`): mass, centre and inertia
/// summed from the pieces, hulls from all of them. Unchanged pieces reuse
/// their cached root-frame hulls shifted by `centre` (`Hull::about`), so
/// rebuilding after a cut or severance is microseconds rather than hundreds
/// of milliseconds. Returns the body and the centre of mass in the root frame.
pub(in crate::world) fn body_for_compound(
    solids: &mut Solids,
    root: EntityId,
    root_origin: DVec3,
    root_turn: DQuat,
    densities: Option<&Densities>,
) -> Option<(Body, DVec3)> {
    let pieces = compound_pieces(solids, root);
    let (mass, centre, inertia) = compound_mass(solids, root, &pieces)?;
    keep_piece_hulls(solids, &pieces)?;
    let mut hulls: Vec<Hull> = Vec::with_capacity(pieces.len() * PIECE_HULLS + MAX_PHYSICS_HULLS);
    for (pid, _, _) in &pieces {
        for h in &solids.piece_hulls[pid].hulls {
            hulls.push(h.clone().about(centre));
        }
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
        d.tag_solid(&mut body, solid);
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
