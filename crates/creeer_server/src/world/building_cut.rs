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

/// The station (m, local grain axis) at which `comps` of `solid` part
/// across the grain, if they do: a sever plane where the left-hand
/// components end and the right-hand ones begin, with no material
/// crossing it. A split along the grain (a turned blade's cleave, a
/// rip saw) leaves components side by side whose station ranges
/// overlap along the whole member: no such plane exists, and the
/// member is not severed across, however many pieces the contact made.
/// Candidates are the blow's own station and the midpoints of gaps
/// between disjoint component ranges (the latter for an end-grain
/// strike, whose apex stands past the hit along the grain); a
/// candidate holds where no component straddles it (touching at the
/// plane is the wedge apex) or where the slice there is already below
/// `sever_area` (a fragment astride a kerf). Closest to the blow wins.
pub(super) fn crosswise_gap(
    solid: &SolidBody,
    comps: &[SolidBody],
    hit_z: f64,
    sever_area: f64,
) -> Option<f64> {
    if comps.len() < 2 {
        return None;
    }
    let mut spans: Vec<(f64, f64, f64)> = Vec::with_capacity(comps.len());
    for c in comps {
        let (lo, hi) = c.bounds()?;
        spans.push((lo.z, hi.z, c.volume()));
    }
    let mut candidates: Vec<f64> = vec![hit_z];
    for (hi, _, _) in &spans {
        for (lo, _, _) in &spans {
            if hi <= lo {
                candidates.push(0.5 * (hi + lo));
            }
        }
    }
    candidates.sort_by(|a, b| {
        (a - hit_z)
            .abs()
            .total_cmp(&(b - hit_z).abs())
            .then(a.total_cmp(b))
    });
    let touch = 1e-9;
    for gap in candidates.into_iter().take(16) {
        let (mut left, mut right, mut straddles) = (0.0, 0.0, false);
        for (lo, hi, vol) in &spans {
            if *hi <= gap + touch {
                left += vol;
            } else if *lo >= gap - touch {
                right += vol;
            } else {
                straddles = true;
            }
        }
        if left <= 0.0 || right <= 0.0 {
            continue;
        }
        if !straddles {
            return Some(gap);
        }
        let area = solid
            .slice_section(DVec3::new(0.0, 0.0, gap), DVec3::Z)
            .map_or(0.0, |cs| cs.area);
        if area < sever_area {
            return Some(gap);
        }
    }
    None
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
        solid_after: &SolidBody,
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
                refresh_hull_halves(body, solid_after, origin_z, link, y_frame, z_frame, pa, pb);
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
        solid: &SolidBody,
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
        refresh_hull_halves(body, solid, origin_z, link, frame.y, frame.z, pa, pb);
    }
}

/// Replaces element `e`'s half hulls at its two ends with hulls of
/// `solid`'s cells in each half (by their centroids' stations), in node
/// frames: per-cell physics hulls (a single hull over all the points
/// panics the hull builder on a cracked, disconnected half), capped at
/// the physics hull budget per half.
#[allow(clippy::too_many_arguments)]
fn refresh_hull_halves(
    body: &mut creeer_physics::world::Body,
    solid: &SolidBody,
    origin_z: f64,
    link: &Link,
    y_frame: DVec3,
    z_frame: DVec3,
    pa: DVec3,
    pb: DVec3,
) {
    let axis = (pb - pa).normalize_or(DVec3::Z);
    let cells = solid.cells();
    let mid = 0.5 * (link.s0 + link.s1);
    let halves = [(link.s0, mid, link.a, 0.25), (mid, link.s1, link.b, 0.75)];
    for (lo, hi, node, target) in halves {
        let half_cells: Vec<ConvexCell> = cells
            .iter()
            .filter(|c| {
                let z = c.centroid.z - origin_z;
                z >= lo && z <= hi
            })
            .cloned()
            .collect();
        if half_cells.is_empty() {
            continue;
        }
        let sub = SolidBody::from_cells(
            half_cells,
            solid.material.clone(),
            solid.density,
            solid.grain,
        );
        let about_local = DVec3::new(0.0, 0.0, origin_z + 0.5 * (lo + hi));
        let f_about = if link.s1 > link.s0 {
            ((about_local.z - origin_z - link.s0) / (link.s1 - link.s0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let world_about = pa + (pb - pa) * f_about;
        let s = &body.structure;
        let qs = s.orientation[node].conjugate();
        let here = s.position[node];
        let mut shapes_new: Vec<creeer_physics::world::shape::Shape> = Vec::new();
        for comp in sub.components_with_law(None) {
            for hull in comp.physics_hulls(about_local) {
                if shapes_new.len() >= creeer_sim::solid::MAX_PHYSICS_HULLS {
                    break;
                }
                let verts: Vec<DVec3> = hull
                    .vertices()
                    .iter()
                    .map(|v| {
                        let world = world_about + y_frame * v.x + z_frame * v.y + axis * v.z;
                        qs * (world - here)
                    })
                    .collect();
                if let Ok((h, centroid)) = creeer_physics::world::hull::Hull::new(&verts) {
                    shapes_new.push(creeer_physics::world::shape::Shape::Hull(Arc::new(
                        h.about(-centroid),
                    )));
                }
            }
        }
        if shapes_new.is_empty() {
            continue;
        }
        // The old half hull at this node: the one whose centre stands
        // nearest the half's quarter station along the element.
        let len = (link.s1 - link.s0).max(1e-9);
        let mut best: Option<usize> = None;
        let mut best_score = f64::INFINITY;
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
            let perp = (centre - (pa + axis * (centre - pa).dot(axis))).length();
            if (0.02..0.98).contains(&along) && perp < 0.25 {
                let score = (along - target).abs();
                if score < best_score {
                    best_score = score;
                    best = Some(idx);
                }
            }
        }
        let mut iter = shapes_new.into_iter();
        if let (Some(idx), Some(first)) = (best, iter.next()) {
            body.shapes[idx].1 = first;
            for (k, extra) in iter.enumerate() {
                body.shapes.insert(idx + 1 + k, (node, extra));
            }
        }
    }
}
