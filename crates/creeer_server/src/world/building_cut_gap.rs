//! Where a split part solid parts across its grain (W3-10 review
//! blocker 2): a contact that leaves a part solid in pieces severs
//! its member only where the pieces separate along the grain axis,
//! never where they merely separate side by side along it.

use super::building_cut::Link;
use super::building_part_solid::PartSolid;
use creeer_math::glam::DVec3;
use creeer_physics::structure::{NodeId, Structure};
use creeer_sim::solid::clip::{SplitHalf, split_cell};
use creeer_sim::solid::{ConvexCell, FaceSurface, SolidBody};
use std::collections::{BTreeMap, BTreeSet};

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

/// Walks `elements` of `s` as a chain using `member_ends` (so broken
/// elements keep their rest-length span along the part).
pub(super) fn part_chain_all(s: &Structure, elements: &[usize]) -> Vec<Link> {
    let mut by_a: BTreeMap<NodeId, usize> = BTreeMap::new();
    let mut ends: BTreeSet<NodeId> = BTreeSet::new();
    for &e in elements {
        if let Some((a, b, _)) = s.member_ends(e) {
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
            let Some((a, b, len)) = s.member_ends(e) else {
                break;
            };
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

/// Exact integrated mass (kg) of `solid` over each link's `[s0, s1]`
/// station interval (local `z = origin_z + s`). Cells straddling an
/// interior element boundary are plane-split with `split_cell`; slivers
/// below `MIN_CELL_VOL` stay whole on the surviving side, so the sum of
/// returned masses equals `solid.mass()` exactly.
pub(super) fn element_masses_from_solid(
    solid: &SolidBody,
    origin_z: f64,
    chain: &[Link],
) -> Vec<(usize, f64)> {
    if chain.is_empty() {
        return Vec::new();
    }
    if chain.len() == 1 {
        return vec![(chain[0].e, solid.mass())];
    }
    let mut order: Vec<usize> = (0..chain.len()).collect();
    order.sort_by(|&a, &b| chain[a].s0.total_cmp(&chain[b].s0));
    let mut vols = vec![0.0_f64; chain.len()];
    let cells = solid.cells();
    for cell in cells.iter() {
        let mut cur = cell.clone();
        let mut assigned = false;
        for pos in 0..order.len() - 1 {
            let split_z = origin_z + chain[order[pos]].s1;
            if cur.bounds.1.z <= split_z {
                vols[order[pos]] += cur.volume;
                assigned = true;
                break;
            }
            if cur.bounds.0.z >= split_z {
                continue;
            }
            match split_cell(&cur, DVec3::Z, split_z, FaceSurface::CutWood) {
                (SplitHalf::Cell(l), SplitHalf::Cell(r)) => {
                    vols[order[pos]] += l.volume;
                    cur = r;
                }
                (SplitHalf::Cell(_), SplitHalf::Empty | SplitHalf::Culled) => {
                    vols[order[pos]] += cur.volume;
                    assigned = true;
                    break;
                }
                (SplitHalf::Empty | SplitHalf::Culled, SplitHalf::Cell(_)) => {}
                _ => {
                    if cur.centroid.z < split_z {
                        vols[order[pos]] += cur.volume;
                        assigned = true;
                        break;
                    }
                }
            }
        }
        if !assigned {
            vols[*order.last().expect("len >= 2")] += cur.volume;
        }
    }
    chain
        .iter()
        .enumerate()
        .map(|(k, l)| (l.e, vols[k] * solid.density))
        .collect()
}

/// Geometrically partitions `solid` at local grain plane `z = gap_z` using
/// `split_cell`. Slivers below `MIN_CELL_VOL` keep the original cell on
/// the surviving side, conserving mass exactly. `None` if a side is empty.
pub(super) fn partition_solid_at_plane(
    solid: &SolidBody,
    gap_z: f64,
) -> Option<(SolidBody, SolidBody)> {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for cell in solid.cells().iter() {
        match split_cell(cell, DVec3::Z, gap_z, FaceSurface::CutWood) {
            (SplitHalf::Cell(l), SplitHalf::Cell(r)) => {
                left.push(l);
                right.push(r);
            }
            (SplitHalf::Cell(_), SplitHalf::Empty | SplitHalf::Culled) => {
                left.push(cell.clone());
            }
            (SplitHalf::Empty | SplitHalf::Culled, SplitHalf::Cell(_)) => {
                right.push(cell.clone());
            }
            _ => {
                if cell.centroid.z < gap_z {
                    left.push(cell.clone());
                } else {
                    right.push(cell.clone());
                }
            }
        }
    }
    if left.is_empty() || right.is_empty() {
        return None;
    }
    let one = |cells: Vec<ConvexCell>| {
        let mut frag =
            SolidBody::from_cells(cells, solid.material.clone(), solid.density, solid.grain);
        frag.pith = solid.pith.clone();
        frag.heat = solid.heat;
        frag.alloy = solid.alloy.clone();
        frag.cooling_rate_k_s = solid.cooling_rate_k_s;
        frag
    };
    Some((one(left), one(right)))
}

/// Distributes `parts` across the pieces produced by `World::fall_apart`.
/// When a single `PartSolid` spans two or more pieces (a structural overload
/// break with no prior cut sever), it is partitioned at the midpoint plane
/// between consecutive pieces' station spans from `pre_chains`, setting each
/// piece's `origin_z` to `old_origin_z + span.s_lo`.
pub(super) fn split_parts_for_pieces(
    parts: &[PartSolid],
    pre_chains: Option<&[Vec<Link>]>,
    pieces: &[(usize, Vec<usize>)],
) -> Vec<Vec<PartSolid>> {
    let mut out: Vec<Vec<PartSolid>> = vec![Vec::new(); pieces.len()];
    for (p, part) in parts.iter().enumerate() {
        let mut holders: Vec<(usize, Vec<usize>, f64, f64)> = Vec::new();
        let chain = pre_chains.and_then(|cs| cs.get(p));
        for (pi, (_, kept)) in pieces.iter().enumerate() {
            let mut local_el = Vec::new();
            let (mut s_lo, mut s_hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for (k, e) in kept.iter().enumerate() {
                if part.elements.contains(e) {
                    local_el.push(k);
                    if let Some(l) = chain.and_then(|c| c.iter().find(|l| l.e == *e)) {
                        s_lo = s_lo.min(l.s0);
                        s_hi = s_hi.max(l.s1);
                    }
                }
            }
            if !local_el.is_empty() {
                holders.push((pi, local_el, s_lo, s_hi));
            }
        }
        if holders.is_empty() {
            continue;
        }
        if holders.len() == 1 {
            let (pi, local_el, _, _) = holders.pop().expect("len == 1");
            let mut mine = part.clone();
            mine.elements = local_el;
            out[pi].push(mine);
            continue;
        }
        let all_finite = holders
            .iter()
            .all(|h| h.2.is_finite() && h.3.is_finite() && h.3 >= h.2);
        if !all_finite {
            for (pi, local_el, _, _) in holders {
                let mut mine = part.clone();
                mine.elements = local_el;
                out[pi].push(mine);
            }
            continue;
        }
        holders.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.3.total_cmp(&b.3)));
        let disjoint = holders.windows(2).all(|w| w[0].3 <= w[1].2 + 1e-6);
        let mut remaining = part.solid.clone();
        let last_idx = holders.len() - 1;
        for (idx, (pi, local_el, s_lo, _s_hi)) in holders.iter().enumerate() {
            let (solid_here, next_rem) = if idx < last_idx && disjoint {
                let gap_z = part.origin_z + 0.5 * (holders[idx].3 + holders[idx + 1].2);
                match partition_solid_at_plane(&remaining, gap_z) {
                    Some((l, r)) => (l, Some(r)),
                    None => (remaining.clone(), None),
                }
            } else {
                (remaining.clone(), None)
            };
            let mut mine = part.clone();
            mine.solid = solid_here;
            mine.elements = local_el.clone();
            mine.origin_z = part.origin_z + *s_lo;
            out[*pi].push(mine);
            if let Some(r) = next_rem {
                remaining = r;
            }
        }
    }
    out
}
