//! Cutting a built part at its spent station and showing the notch in
//! its hulls (W3-10): the chain walk, the solid partition at a sever and
//! the half-hull rebuild, split from `unbuilding.rs` for the line limit.

use super::*;
use creeer_physics::structure::{ImplicitSolver, NodeId, Scheme, Structure};
use creeer_sim::solid::{ConvexCell, SolidBody};
use std::collections::BTreeMap;
use std::sync::Arc;

/// One link of a part's element chain: element `e` from node `a` to `b`,
/// stations `s0`..`s1` (m along the part from its chain's start node).
pub(super) struct Link {
    pub(super) e: usize,
    pub(super) a: NodeId,
    pub(super) b: NodeId,
    pub(super) s0: f64,
    pub(super) s1: f64,
}

/// `elements` of `s` walked as the chain they form (each element's end is
/// the next's start), stations by arc length along it. Split halves the
/// structure appended sit in chain order here even though their indices
/// are the structure's last.
pub(super) fn part_chain(s: &Structure, elements: &[usize]) -> Vec<Link> {
    let mut by_a: BTreeMap<NodeId, usize> = BTreeMap::new();
    let mut ends: std::collections::BTreeSet<NodeId> = std::collections::BTreeSet::new();
    for &e in elements {
        if let Some((a, b, _)) = s.member(e) {
            by_a.insert(a, e);
            ends.insert(b);
        }
    }
    let mut starts: Vec<NodeId> = by_a.keys().copied().filter(|a| !ends.contains(a)).collect();
    starts.sort_unstable();
    if starts.is_empty() {
        starts = by_a.keys().copied().take(1).collect();
    }
    let mut out = Vec::new();
    let mut station = 0.0;
    for start in starts {
        let mut cur = start;
        while let Some(&e) = by_a.get(&cur) {
            let Some((a, b, _)) = s.member(e) else { break };
            let len = (s.position[b] - s.position[a]).length();
            out.push(Link {
                e,
                a,
                b,
                s0: station,
                s1: station + len,
            });
            station += len;
            cur = b;
            if out.len() > elements.len() {
                return out;
            }
        }
    }
    out
}

/// Two solids whose cells are `solid`'s split at local station `gap` (m):
/// each cell goes whole to the side its centroid stands on, so mass is
/// conserved exactly. `None` where a side has no cells.
fn split_solid_at(solid: &SolidBody, gap: f64) -> Option<(SolidBody, SolidBody)> {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for cell in solid.cells().iter() {
        if cell.centroid.z < gap {
            left.push(cell.clone());
        } else {
            right.push(cell.clone());
        }
    }
    if left.is_empty() || right.is_empty() {
        return None;
    }
    let one = |cells: Vec<ConvexCell>| {
        let mut frag =
            SolidBody::from_cells(cells, solid.material.clone(), solid.density, solid.grain);
        frag.pith = solid.pith.clone();
        frag
    };
    Some((one(left), one(right)))
}

impl ServerWorld {
    /// Severs the part at local station `gap_z`: its solid goes to two
    /// sub-parts by their cells, its elements by their stations, and the
    /// structure by a broken element (the solid already came apart: no
    /// `cut_at` on top of it) or by `cut_at` at the spent station with its
    /// hulls clipped there, as before. True where the sever was made.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sever_part_at(
        &mut self,
        id: EntityId,
        i: usize,
        p: usize,
        chain: &[Link],
        gap_z: f64,
        origin_z: f64,
        solid_severed: bool,
        cells_after: &[ConvexCell],
    ) -> bool {
        let rel_gap = gap_z - origin_z;
        let Some(link) = chain
            .iter()
            .find(|l| rel_gap >= l.s0 && rel_gap <= l.s1)
            .or_else(|| {
                chain.iter().min_by(|x, y| {
                    (0.5 * (x.s0 + x.s1) - rel_gap)
                        .abs()
                        .total_cmp(&(0.5 * (y.s0 + y.s1) - rel_gap).abs())
                })
            })
        else {
            return false;
        };
        let (e_sev, a_sev, b_sev) = (link.e, link.a, link.b);
        let t_sev = ((rel_gap - link.s0) / (link.s1 - link.s0)).clamp(0.05, 0.95);
        let solid = self.building.part_solids[&id][p].solid.clone();
        let Some((left_solid, right_solid)) = split_solid_at(&solid, gap_z) else {
            return false;
        };
        let old_elements = self.building.part_solids[&id][p].elements.clone();
        let mid_of = |el: usize| {
            chain
                .iter()
                .find(|l| l.e == el)
                .map_or(f64::INFINITY, |l| 0.5 * (l.s0 + l.s1))
        };
        let structure = &self.world.bodies[i].structure;
        let frame = structure.member_frame(e_sev).map(|f| (f.y, f.z));
        let (pa, pb) = (structure.position[a_sev], structure.position[b_sev]);
        // Elements by station; the severed element's own halves are made
        // below in the `cut_at` path.
        let mut left_el: Vec<usize> = old_elements
            .iter()
            .copied()
            .filter(|&el| el == e_sev || mid_of(el) < rel_gap)
            .collect();
        let mut right_el: Vec<usize> = old_elements
            .iter()
            .copied()
            .filter(|&el| el != e_sev && mid_of(el) >= rel_gap)
            .collect();
        // Breaking the element (the solid-severed path) drops it from both
        // pieces: only where each side still has elements of its own does
        // that leave both pieces whole. At a node (or a part end) the cut
        // is made inside the neighbouring element instead (`cut_at`).
        let break_it = solid_severed
            && old_elements
                .iter()
                .any(|&el| el != e_sev && mid_of(el) < rel_gap)
            && old_elements
                .iter()
                .any(|&el| el != e_sev && mid_of(el) >= rel_gap);
        if left_el.is_empty() {
            return false;
        }
        // The right sub-part's chain starts at its first element's start
        // node, whose station on the old chain is that element's `s0`.
        let right_origin = origin_z
            + chain
                .iter()
                .filter(|l| right_el.contains(&l.e))
                .map(|l| l.s0)
                .fold(rel_gap, f64::min);
        let make = |solid: SolidBody, elements: Vec<usize>, origin_z: f64| {
            let mut part = self.building.part_solids[&id][p].clone();
            part.solid = solid;
            part.elements = elements;
            part.origin_z = origin_z;
            part
        };
        let body = &mut self.world.bodies[i];
        if break_it {
            // The solid came apart itself: break the element (no `cut_at`
            // on top of it, D1); pieces come apart next step.
            body.structure.sever(e_sev);
            body.solver.refactor(&body.structure);
            body.wake();
            if let Some((y_frame, z_frame)) = frame {
                refresh_hull_halves(body, cells_after, origin_z, link, y_frame, z_frame, pa, pb);
            }
            let left = make(left_solid, std::mem::take(&mut left_el), origin_z);
            let right = make(right_solid, std::mem::take(&mut right_el), right_origin);
            self.building
                .part_solids
                .get_mut(&id)
                .expect("parts")
                .splice(p..p + 1, [left, right]);
            return true;
        }
        let (m, n) = body.structure.cut_at(e_sev, t_sev);
        // The cut member's hulls clipped at the cut, though the structure
        // may hold together by other members (`Body::recut_shapes`).
        body.recut_shapes(a_sev, m, n, b_sev);
        // (Two nodes more: its solver made anew.)
        body.solver = ImplicitSolver::new(&body.structure, Scheme::Newmark, DT, 1);
        body.wake();
        let appended = body.structure.element_count() - 1;
        right_el.push(appended);
        let wood = self
            .building
            .built
            .get(&id)
            .and_then(|r| r.woods.get(e_sev).cloned().flatten());
        if let Some(r) = self.building.built.get_mut(&id) {
            r.woods.push(wood);
        }
        let cut_station = origin_z + link.s0 + t_sev * (link.s1 - link.s0);
        let left = make(left_solid, std::mem::take(&mut left_el), origin_z);
        let right = make(right_solid, right_el, cut_station);
        self.building
            .part_solids
            .get_mut(&id)
            .expect("parts")
            .splice(p..p + 1, [left, right]);
        true
    }

    /// The struck element's two hulls rebuilt from the edited solid's
    /// cells in its halves, so the notch is seen deepening (LAWS 4).
    pub(super) fn refresh_notch_hulls(
        &mut self,
        id: EntityId,
        i: usize,
        e: usize,
        chain: &[Link],
        origin_z: f64,
        cells: &[ConvexCell],
    ) {
        let _ = id;
        let Some(link) = chain.iter().find(|l| l.e == e) else {
            return;
        };
        let body = &mut self.world.bodies[i];
        let frame = body.structure.member_frame(e);
        let Some(frame) = frame else { return };
        let (pa, pb) = (
            body.structure.position[link.a],
            body.structure.position[link.b],
        );
        refresh_hull_halves(body, cells, origin_z, link, frame.y, frame.z, pa, pb);
    }
}

/// Replaces element `e`'s half hulls at its two ends with hulls of
/// `cells` in each half (by their centroids' stations), in node frames.
#[allow(clippy::too_many_arguments)]
fn refresh_hull_halves(
    body: &mut creeer_physics::world::Body,
    cells: &[ConvexCell],
    origin_z: f64,
    link: &Link,
    y_frame: DVec3,
    z_frame: DVec3,
    pa: DVec3,
    pb: DVec3,
) {
    let s = &body.structure;
    let axis = (pb - pa).normalize_or(DVec3::Z);
    let half_shape =
        |lo: f64, hi: f64, node: NodeId| -> Option<creeer_physics::world::shape::Shape> {
            let qs = s.orientation[node].conjugate();
            let here = s.position[node];
            let mut verts = Vec::new();
            for cell in cells {
                let z = cell.centroid.z - origin_z;
                if z < lo || z > hi {
                    continue;
                }
                for v in &cell.vertices {
                    let f = if link.s1 > link.s0 {
                        ((v.z - origin_z - link.s0) / (link.s1 - link.s0)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let world = pa + (pb - pa) * f + y_frame * v.x + z_frame * v.y;
                    verts.push(qs * (world - here));
                }
            }
            if verts.len() < 4 {
                return None;
            }
            let (hull, centroid) = creeer_physics::world::hull::Hull::new(&verts).ok()?;
            Some(creeer_physics::world::shape::Shape::Hull(Arc::new(
                hull.about(-centroid),
            )))
        };
    let mid = 0.5 * (link.s0 + link.s1);
    let replace = |body: &mut creeer_physics::world::Body,
                   node: NodeId,
                   shape: creeer_physics::world::shape::Shape,
                   target: f64| {
        let s = &body.structure;
        let len = (link.s1 - link.s0).max(1e-9);
        let mut best: Option<(usize, f64)> = None;
        for (idx, (nd, sh)) in body.shapes.iter().enumerate() {
            if *nd != node {
                continue;
            }
            let creeer_physics::world::shape::Shape::Hull(h) = sh else {
                continue;
            };
            if h.vertices().is_empty() {
                continue;
            }
            let centre = h
                .vertices()
                .iter()
                .map(|v| s.position[node] + s.orientation[node] * *v)
                .sum::<DVec3>()
                / h.vertices().len() as f64;
            let along = (centre - pa).dot(axis) / len;
            let perp = (centre - (pa + axis * ((centre - pa).dot(axis)))).length();
            if (0.02..0.98).contains(&along) && perp < 0.25 {
                let score = (along - target).abs();
                if best.as_ref().is_none_or(|(_, sc)| score < *sc) {
                    best = Some((idx, score));
                }
            }
        }
        if let Some((idx, _)) = best {
            body.shapes[idx].1 = shape;
        }
    };
    let shapes = (
        half_shape(link.s0, mid, link.a),
        half_shape(mid, link.s1, link.b),
    );
    if let Some(shape) = shapes.0 {
        replace(body, link.a, shape, 0.25);
    }
    if let Some(shape) = shapes.1 {
        replace(body, link.b, shape, 0.75);
    }
}
