//! Axis-aligned bounding boxes and deterministic flat binary BVH for
//! multi-shape bodies (`shape_cull.rs`).

use super::detect::Item;
use creeer_math::glam::DVec3;

/// Axis-aligned bounding box `(lo, hi)`.
#[derive(Clone, Copy, Debug)]
pub(super) struct BoxBounds {
    pub lo: DVec3,
    pub hi: DVec3,
}

impl BoxBounds {
    pub const EMPTY: Self = Self {
        lo: DVec3::splat(f64::INFINITY),
        hi: DVec3::splat(f64::NEG_INFINITY),
    };

    #[inline]
    pub fn union(self, other: Self) -> Self {
        Self {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }

    #[inline]
    pub fn overlaps_raw(self, other: Self) -> bool {
        self.lo.x <= other.hi.x
            && other.lo.x <= self.hi.x
            && self.lo.y <= other.hi.y
            && other.lo.y <= self.hi.y
            && self.lo.z <= other.hi.z
            && other.lo.z <= self.hi.z
    }

    /// Expands `bounds` by `margin` plus a planet-scale ULP pad so that
    /// `(a.lo - pad_a) <= (b.hi + pad_b)` never misses a pair accepted by
    /// `overlaps(a, b, ma + mb)` even at Earth radius (~6.4e6 m).
    #[inline]
    pub fn expanded((lo, hi): (DVec3, DVec3), margin: f64) -> Self {
        let scale = lo.abs().max(hi.abs()).max_element();
        let pad = margin + (scale + margin) * (4.0 * f64::EPSILON);
        Self {
            lo: lo - DVec3::splat(pad),
            hi: hi + DVec3::splat(pad),
        }
    }

    #[inline]
    pub fn center(self) -> DVec3 {
        0.5 * (self.lo + self.hi)
    }

    #[inline]
    pub fn half_diag(self) -> f64 {
        0.5 * (self.hi - self.lo).length()
    }
}

/// Leaf capacity of [`ShapeBvh`].
const LEAF_SIZE: usize = 4;

#[derive(Clone, Copy, Debug)]
struct BvhNode {
    bounds: BoxBounds,
    /// Leaf: start index into `order` and count (> 0). Internal: `count == 0`,
    /// `start` is left child index, `start + 1` is right child index.
    start: usize,
    count: usize,
}

/// Deterministic flat binary BVH over a subset of [`Item`] indices.
/// Every node stores the union of its leaves' margin-expanded AABBs.
pub(super) struct ShapeBvh {
    nodes: Vec<BvhNode>,
    order: Vec<usize>,
}

impl ShapeBvh {
    /// Builds a deterministic BVH over `indices` (indices into `items`).
    pub(super) fn build(items: &[Item], indices: &[usize]) -> Self {
        let mut order: Vec<usize> = indices.to_vec();
        let mut nodes = Vec::with_capacity((indices.len() / LEAF_SIZE) * 2 + 2);
        let boxes: Vec<BoxBounds> = items
            .iter()
            .map(|it| BoxBounds::expanded(it.bounds, it.margin))
            .collect();
        if !order.is_empty() {
            nodes.push(BvhNode {
                bounds: BoxBounds::EMPTY,
                start: 0,
                count: 0,
            });
            Self::build_node(&mut nodes, &mut order, &boxes, 0, 0, indices.len());
        }
        Self { nodes, order }
    }

    fn build_node(
        nodes: &mut Vec<BvhNode>,
        order: &mut [usize],
        boxes: &[BoxBounds],
        node_idx: usize,
        offset: usize,
        count: usize,
    ) {
        let mut union = BoxBounds::EMPTY;
        let mut clo = DVec3::splat(f64::INFINITY);
        let mut chi = DVec3::splat(f64::NEG_INFINITY);
        for &it in &order[offset..offset + count] {
            let b = boxes[it];
            union = union.union(b);
            let c = b.center();
            clo = clo.min(c);
            chi = chi.max(c);
        }
        if count <= LEAF_SIZE {
            nodes[node_idx] = BvhNode {
                bounds: union,
                start: offset,
                count,
            };
            return;
        }
        let extent = chi - clo;
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };
        let slice = &mut order[offset..offset + count];
        slice.sort_by(|&a, &b| {
            boxes[a].center()[axis]
                .total_cmp(&boxes[b].center()[axis])
                .then_with(|| a.cmp(&b))
        });
        let mid = count / 2;
        let left = nodes.len();
        nodes.push(BvhNode {
            bounds: BoxBounds::EMPTY,
            start: 0,
            count: 0,
        });
        nodes.push(BvhNode {
            bounds: BoxBounds::EMPTY,
            start: 0,
            count: 0,
        });
        nodes[node_idx] = BvhNode {
            bounds: union,
            start: left,
            count: 0,
        };
        Self::build_node(nodes, order, boxes, left, offset, mid);
        Self::build_node(nodes, order, boxes, left + 1, offset + mid, count - mid);
    }

    /// Appends every item index whose expanded box overlaps `query`.
    pub(super) fn query_box(&self, query: BoxBounds, out: &mut Vec<usize>) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            let n = self.nodes[ni];
            if !n.bounds.overlaps_raw(query) {
                continue;
            }
            if n.count > 0 {
                out.extend_from_slice(&self.order[n.start..n.start + n.count]);
            } else {
                stack.push(n.start);
                stack.push(n.start + 1);
            }
        }
    }

    /// Calls `f(i, j)` for every pair of items from `self` and `other` whose
    /// expanded boxes overlap.
    pub(super) fn query_bvh(&self, other: &Self, mut f: impl FnMut(usize, usize)) {
        if self.nodes.is_empty() || other.nodes.is_empty() {
            return;
        }
        let mut stack = vec![(0usize, 0usize)];
        while let Some((ia, ib)) = stack.pop() {
            let na = self.nodes[ia];
            let nb = other.nodes[ib];
            if !na.bounds.overlaps_raw(nb.bounds) {
                continue;
            }
            match (na.count > 0, nb.count > 0) {
                (true, true) => {
                    for &a in &self.order[na.start..na.start + na.count] {
                        for &b in &other.order[nb.start..nb.start + nb.count] {
                            f(a, b);
                        }
                    }
                }
                (false, false) => {
                    let va = (na.bounds.hi - na.bounds.lo).length_squared();
                    let vb = (nb.bounds.hi - nb.bounds.lo).length_squared();
                    if va >= vb {
                        stack.push((na.start, ib));
                        stack.push((na.start + 1, ib));
                    } else {
                        stack.push((ia, nb.start));
                        stack.push((ia, nb.start + 1));
                    }
                }
                (false, true) => {
                    stack.push((na.start, ib));
                    stack.push((na.start + 1, ib));
                }
                (true, false) => {
                    stack.push((ia, nb.start));
                    stack.push((ia, nb.start + 1));
                }
            }
        }
    }

    /// Calls `f(i, j)` for every unique pair `i != j` within `self` whose
    /// expanded boxes overlap (used for multi-node body self-contact).
    pub(super) fn query_self(&self, mut f: impl FnMut(usize, usize)) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![(0usize, 0usize)];
        while let Some((ia, ib)) = stack.pop() {
            let na = self.nodes[ia];
            let nb = self.nodes[ib];
            if !na.bounds.overlaps_raw(nb.bounds) {
                continue;
            }
            if ia == ib {
                if na.count > 0 {
                    let slice = &self.order[na.start..na.start + na.count];
                    for (k, &a) in slice.iter().enumerate() {
                        for &b in &slice[k + 1..] {
                            f(a.min(b), a.max(b));
                        }
                    }
                } else {
                    stack.push((na.start, na.start));
                    stack.push((na.start, na.start + 1));
                    stack.push((na.start + 1, na.start + 1));
                }
            } else if na.count > 0 && nb.count > 0 {
                for &a in &self.order[na.start..na.start + na.count] {
                    for &b in other_order(&self.order, nb) {
                        f(a.min(b), a.max(b));
                    }
                }
            } else if na.count == 0 {
                stack.push((na.start, ib));
                stack.push((na.start + 1, ib));
            } else {
                stack.push((ia, nb.start));
                stack.push((ia, nb.start + 1));
            }
        }
    }
}

#[inline]
fn other_order(order: &[usize], node: BvhNode) -> &[usize] {
    &order[node.start..node.start + node.count]
}
