//! ADR-0118 prototype (ignored probes only): a concavity-bounded cell grouping.
//!
//! A group's hull may cover empty space of at most `vol_tol` (m³): hull volume minus the
//! volume of the group's own cells (cells are disjoint, so that is exact). `vol_tol` is
//! the volume of a ball of the resting tolerance `tau`, so no ball larger than `tau` fits
//! in the covered emptiness. Greedy least-excess merge of touching groups. Measures
//! overlap, hull count, derivation time and the resting step.

use super::tests_hulls::bored_blank;
use super::tests_sever_hulls::{pocket, worst_overlap_of};
use super::*;
use creeer_physics::world::hull::Hull;
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::time::Instant;

/// One merge group: member cell indices, its hull corners (absolute), box, matter volume.
#[derive(Clone)]
pub(super) struct Group {
    pub members: Vec<usize>,
    pts: Vec<DVec3>,
    lo: DVec3,
    hi: DVec3,
    vol: f64,
}

pub(super) fn hull_of(pts: &[DVec3]) -> Option<(Hull, DVec3)> {
    Hull::new(pts).ok()
}

fn corners(pts: &[DVec3]) -> Option<(Vec<DVec3>, f64)> {
    let (h, c) = hull_of(pts)?;
    Some((h.vertices().iter().map(|v| *v + c).collect(), h.volume()))
}

fn boxed(pts: &[DVec3]) -> (DVec3, DVec3) {
    pts.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    )
}

pub(super) fn single(cells: &[ConvexCell], i: usize) -> Group {
    let (lo, hi) = boxed(&cells[i].vertices);
    let pts = corners(&cells[i].vertices).map_or_else(|| cells[i].vertices.clone(), |c| c.0);
    Group {
        members: vec![i],
        pts,
        lo,
        hi,
        vol: cells[i].volume,
    }
}

#[derive(Clone, Copy)]
struct Cand {
    e: f64,
    a: usize,
    b: usize,
    va: u32,
    vb: u32,
}
impl PartialEq for Cand {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Cand {}
impl PartialOrd for Cand {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Cand {
    // Reversed: BinaryHeap pops the least excess, then the least slot pair.
    fn cmp(&self, o: &Self) -> Ordering {
        o.e.total_cmp(&self.e)
            .then((o.a, o.b).cmp(&(self.a, self.b)))
    }
}

pub(super) struct Stats {
    pub evals: usize,
}

pub(super) fn touching(a: &Group, b: &Group, slack: f64) -> bool {
    (0..3).all(|k| a.lo[k] <= b.hi[k] + slack && b.lo[k] <= a.hi[k] + slack)
}

pub(super) fn excess(a: &Group, b: &Group) -> Option<(f64, Vec<DVec3>, f64)> {
    let mut pts = a.pts.clone();
    pts.extend_from_slice(&b.pts);
    let (hp, hv) = corners(&pts)?;
    Some((hv - a.vol - b.vol, hp, hv))
}

/// Greedy least-excess merge of `groups` (singletons, or kept groups) under `vol_tol`.
pub(super) fn merge_groups(
    start: Vec<Group>,
    vol_tol: f64,
    slack: f64,
    stats: &mut Stats,
) -> Vec<Group> {
    let n = start.len();
    let mut groups: Vec<Option<Group>> = start.into_iter().map(Some).collect();
    let mut ver = vec![0u32; n];
    let mut heap = BinaryHeap::new();
    let push = |heap: &mut BinaryHeap<Cand>,
                groups: &[Option<Group>],
                ver: &[u32],
                a: usize,
                b: usize,
                stats: &mut Stats| {
        let (ga, gb) = (groups[a].as_ref().unwrap(), groups[b].as_ref().unwrap());
        if !touching(ga, gb, slack) {
            return;
        }
        stats.evals += 1;
        if let Some((e, _, _)) = excess(ga, gb)
            && e <= vol_tol
        {
            heap.push(Cand {
                e,
                a: a.min(b),
                b: a.max(b),
                va: ver[a.min(b)],
                vb: ver[a.max(b)],
            });
        }
    };
    for a in 0..n {
        for b in a + 1..n {
            push(&mut heap, &groups, &ver, a, b, stats);
        }
    }
    while let Some(c) = heap.pop() {
        if groups[c.a].is_none() || groups[c.b].is_none() || ver[c.a] != c.va || ver[c.b] != c.vb {
            continue;
        }
        let (ga, gb) = (groups[c.a].take().unwrap(), groups[c.b].take().unwrap());
        let Some((_, pts, _)) = excess(&ga, &gb) else {
            groups[c.a] = Some(ga);
            groups[c.b] = Some(gb);
            continue;
        };
        let (lo, hi) = boxed(&pts);
        let mut members = ga.members;
        members.extend(gb.members);
        groups[c.a] = Some(Group {
            members,
            pts,
            lo,
            hi,
            vol: ga.vol + gb.vol,
        });
        ver[c.a] += 1;
        for y in 0..n {
            if y != c.a && groups[y].is_some() {
                push(&mut heap, &groups, &ver, c.a, y, stats);
            }
        }
    }
    groups.into_iter().flatten().collect()
}

pub(super) fn derive(cells: &[ConvexCell], vol_tol: f64, stats: &mut Stats) -> Vec<Group> {
    let start = (0..cells.len()).map(|i| single(cells, i)).collect();
    merge_groups(start, vol_tol, 1e-6, stats)
}

/// Frozen-keep re-derivation after a cut: groups whose cells all survive unchanged and
/// whose box misses the dirty region stay; everything else restarts as singletons.
pub(super) fn derive_incremental(
    prev_cells: &[ConvexCell],
    prev: &[Group],
    cells: &[ConvexCell],
    vol_tol: f64,
    stats: &mut Stats,
) -> Vec<Group> {
    let find = |c: &ConvexCell| cells.iter().position(|d| d == c);
    let mut dirty: Vec<(DVec3, DVec3)> = Vec::new();
    for c in prev_cells {
        if find(c).is_none() {
            dirty.push(c.bounds);
        }
    }
    for c in cells {
        if !prev_cells.contains(c) {
            dirty.push(c.bounds);
        }
    }
    let hit = |g: &Group| {
        dirty
            .iter()
            .any(|(lo, hi)| (0..3).all(|k| g.lo[k] <= hi[k] + 1e-6 && lo[k] <= g.hi[k] + 1e-6))
    };
    let mut start: Vec<Group> = Vec::new();
    let mut used = vec![false; cells.len()];
    for g in prev {
        let map: Option<Vec<usize>> = g.members.iter().map(|&m| find(&prev_cells[m])).collect();
        if let Some(map) = map
            && !hit(g)
        {
            for &m in &map {
                used[m] = true;
            }
            start.push(Group {
                members: map,
                ..g.clone()
            });
        }
    }
    let kept = start.len();
    for (i, taken) in used.iter().enumerate() {
        if !taken {
            start.push(single(cells, i));
        }
    }
    let _ = kept;
    merge_groups(start, vol_tol, 1e-6, stats)
}

pub(super) fn to_hulls(cells: &[ConvexCell], groups: &[Group], about: DVec3) -> Vec<Hull> {
    let _ = cells;
    groups
        .iter()
        .filter_map(|g| hull_of(&g.pts).map(|(h, c)| h.about(about - c)))
        .collect()
}

pub(super) fn ball_vol(tau: f64) -> f64 {
    4.0 / 3.0 * std::f64::consts::PI * tau * tau * tau
}

pub(super) const SCENES: [(f64, f64, f64); 4] = [
    (0.1, 0.1, 0.03),
    (0.0, 0.0, 0.05),
    (-0.12, 0.05, 0.02),
    (0.15, -0.15, 0.06),
];

#[test]
#[ignore = "ADR-0118 prototype probe"]
fn concave_overlap_probe() {
    let mut blank = bored_blank();
    let cells = blank.cells();
    eprintln!("PROBE blank cells {}", cells.len());
    for tau in [0.0005, 0.001, 0.002, 0.0035] {
        let mut st = Stats { evals: 0 };
        let t = Instant::now();
        let g = derive(&cells, ball_vol(tau), &mut st);
        eprintln!(
            "PROBE blank tau {tau}: groups {} derive {:.1} ms evals {}",
            g.len(),
            t.elapsed().as_secs_f64() * 1e3,
            st.evals
        );
    }
    let t = Instant::now();
    let base = blank.physics_hulls(DVec3::ZERO).len();
    eprintln!(
        "PROBE blank base hulls {base} derive {:.1} ms",
        t.elapsed().as_secs_f64() * 1e3
    );
    for (cx, cy, h) in SCENES {
        blank = bored_blank();
        pocket(&mut blank, cx, cy, h);
        let parts = blank.components_with_law(None);
        for tau in [0.0005, 0.001, 0.002, 0.0035] {
            let mut sets = Vec::new();
            let mut counts = Vec::new();
            let t = Instant::now();
            for p in &parts {
                let mut st = Stats { evals: 0 };
                let g = derive(&p.cells(), ball_vol(tau), &mut st);
                counts.push(g.len());
                sets.push(to_hulls(&p.cells(), &g, DVec3::ZERO));
            }
            let ms = t.elapsed().as_secs_f64() * 1e3;
            eprintln!(
                "PROBE pocket {cx},{cy},{h} tau {tau}: hulls {counts:?} derive {ms:.1} ms overlap {:.6} m",
                worst_overlap_of(&sets)
            );
        }
    }
}

#[test]
#[ignore = "ADR-0118 prototype probe"]
fn concave_incremental_probe() {
    let tau = 0.001;
    let mut blank = bored_blank();
    let mut cells = blank.cells();
    let mut st = Stats { evals: 0 };
    let mut groups = derive(&cells, ball_vol(tau), &mut st);
    let (mut fresh_ms, mut inc_ms) = (0.0, 0.0);
    for (i, (z, d)) in [(0.0, 0.01), (0.03, 0.012), (0.06, 0.014), (-0.03, 0.016)]
        .into_iter()
        .enumerate()
    {
        let _ = blank.apply(super::tests_hulls::stroke(z, d));
        let new_cells = blank.cells();
        let mut s1 = Stats { evals: 0 };
        let t = Instant::now();
        let inc = derive_incremental(&cells, &groups, &new_cells, ball_vol(tau), &mut s1);
        let a = t.elapsed().as_secs_f64() * 1e3;
        let mut s2 = Stats { evals: 0 };
        let t = Instant::now();
        let fresh = derive(&new_cells, ball_vol(tau), &mut s2);
        let b = t.elapsed().as_secs_f64() * 1e3;
        fresh_ms += b;
        inc_ms += a;
        eprintln!(
            "PROBE stroke {i}: cells {} inc groups {} {a:.2} ms evals {} | fresh groups {} {b:.2} ms evals {}",
            new_cells.len(),
            inc.len(),
            s1.evals,
            fresh.len(),
            s2.evals
        );
        groups = inc;
        cells = new_cells;
    }
    eprintln!("PROBE incremental total {inc_ms:.1} ms vs fresh {fresh_ms:.1} ms");
}
