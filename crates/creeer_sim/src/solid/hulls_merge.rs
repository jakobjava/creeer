//! The collision-hull grouping of a carved solid (ADR-0119): neighbouring
//! cells merge into one convex hull only while the hull covers no more
//! emptiness than a ball of the data tolerance `tau`
//! (`hull volume - member cell volumes <= 4/3 pi tau^3`). No hull cap: the
//! count follows the shape.
//!
//! Pure function of the cell list (rule d, determinism): candidates are
//! ordered by (excess `total_cmp`, lower slot, higher slot), a merged group
//! keeps the lower slot and appends members in slot order, nothing iterates
//! a hash map and nothing reads the world. Pair results are memoised by the
//! exact point sequences of the two groups (a 64-bit hash of the bit
//! patterns each, as the hull reuse is keyed), so a cut re-derives only
//! pairs that touch a changed cell, yet the merge reruns from singletons
//! over the cached values: warm equals fresh bit for bit.

use super::ConvexCell;
use creeer_math::glam::DVec3;
use creeer_physics::world::hull::Hull;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hasher};
use std::sync::OnceLock;

/// The tolerance file (`data/solid/hulls.ron`), compiled in like the other reference tables.
const REFERENCE: &str = include_str!("../../../../data/solid/hulls.ron");

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct HullsDef {
    hull_tolerance: f64,
}

/// The hull tolerance `tau` (m) from `data/solid/hulls.ron`.
///
/// # Panics
/// If the compiled-in data file is malformed or the value is not positive and finite.
pub fn hull_tolerance() -> f64 {
    static TAU: OnceLock<f64> = OnceLock::new();
    *TAU.get_or_init(|| {
        let def: HullsDef = ron::from_str(REFERENCE).expect("data/solid/hulls.ron");
        assert!(
            def.hull_tolerance.is_finite() && def.hull_tolerance > 0.0,
            "hull_tolerance must be positive"
        );
        def.hull_tolerance
    })
}

/// A vertex this close to a plane lies in it (m): clipped cells are coplanar to ~1e-12.
const ON_PLANE: f64 = 1e-6;

/// One live merge group.
pub(super) struct Group {
    /// Member cells' vertices in member order: the exact input `Hull::new` sees.
    pub pts: Vec<DVec3>,
    /// Hash of `pts`' bit patterns.
    pub key: u64,
    /// The hull of a merged group, as `Hull::new(&pts)` made it.
    pub hull: Option<(Hull, DVec3)>,
    /// Corners and supporting planes `(normal, offset)`, absolute.
    verts: Vec<DVec3>,
    planes: Vec<(DVec3, f64)>,
    vol: f64,
    lo: DVec3,
    hi: DVec3,
}

/// What a pair of groups can become.
pub(super) enum Pair {
    Apart,
    Merge {
        hull: Hull,
        centroid: DVec3,
        excess: f64,
    },
}

/// Pair results by the two groups' point-sequence hashes.
pub(super) type Memo = HashMap<(u64, u64), Pair>;

fn hash_points(pts: &[DVec3]) -> u64 {
    let mut h = DefaultHasher::new();
    for p in pts {
        h.write_u64(p.x.to_bits());
        h.write_u64(p.y.to_bits());
        h.write_u64(p.z.to_bits());
    }
    h.finish()
}

fn bounds(pts: &[DVec3]) -> (DVec3, DVec3) {
    pts.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    )
}

fn single(cell: &ConvexCell) -> Group {
    let (lo, hi) = bounds(&cell.vertices);
    Group {
        key: hash_points(&cell.vertices),
        pts: cell.vertices.clone(),
        hull: None,
        verts: cell.vertices.clone(),
        planes: cell.faces.iter().map(|f| (f.normal, f.offset)).collect(),
        vol: cell.volume,
        lo,
        hi,
    }
}

/// `b` lies inside every supporting plane of `a` except those `b` lies against
/// from outside (the shared faces): the necessary condition of a convex union.
fn inside_planes(a: &Group, b: &Group, tau: f64) -> bool {
    a.planes.iter().all(|&(n, o)| {
        let (mut beyond, mut on) = (false, 0);
        for &v in &b.verts {
            let d = n.dot(v) - o;
            if d > tau {
                beyond = true;
            } else if d.abs() <= ON_PLANE {
                on += 1;
            }
        }
        !beyond || on >= 3
    })
}

/// Screens the pair by planes, then asks its hull for the excess.
fn evaluate(a: &Group, b: &Group, tau: f64, v_tol: f64) -> Pair {
    if !inside_planes(a, b, tau) || !inside_planes(b, a, tau) {
        return Pair::Apart;
    }
    let mut pts = Vec::with_capacity(a.pts.len() + b.pts.len());
    pts.extend_from_slice(&a.pts);
    pts.extend_from_slice(&b.pts);
    match Hull::new(&pts) {
        Ok((hull, centroid)) => {
            let excess = hull.volume() - a.vol - b.vol;
            if excess <= v_tol {
                Pair::Merge {
                    hull,
                    centroid,
                    excess,
                }
            } else {
                Pair::Apart
            }
        }
        Err(_) => Pair::Apart,
    }
}

fn near(a: &Group, b: &Group, tau: f64) -> bool {
    a.lo.x <= b.hi.x + tau
        && b.lo.x <= a.hi.x + tau
        && a.lo.y <= b.hi.y + tau
        && b.lo.y <= a.hi.y + tau
        && a.lo.z <= b.hi.z + tau
        && b.lo.z <= a.hi.z + tau
}

#[derive(Clone, Copy)]
struct Cand {
    excess: f64,
    a: usize,
    b: usize,
    va: u32,
    vb: u32,
}

fn cand_less(x: &Cand, y: &Cand) -> bool {
    x.excess
        .total_cmp(&y.excess)
        .then((x.a, x.b).cmp(&(y.a, y.b)))
        .is_lt()
}

struct Merger {
    tau: f64,
    v_tol: f64,
    old: Memo,
    used: Memo,
    groups: Vec<Option<Group>>,
    ver: Vec<u32>,
    cands: Vec<Cand>,
}

impl Merger {
    /// The excess of merging slots `a < b` if they may merge, via the memo.
    fn pair(&mut self, a: usize, b: usize) -> Option<f64> {
        let (ga, gb) = (
            self.groups[a].as_ref().expect("live"),
            self.groups[b].as_ref().expect("live"),
        );
        if !near(ga, gb, self.tau) {
            return None;
        }
        let key = (ga.key, gb.key);
        if !self.used.contains_key(&key) {
            let p = self
                .old
                .remove(&key)
                .unwrap_or_else(|| evaluate(ga, gb, self.tau, self.v_tol));
            self.used.insert(key, p);
        }
        match self.used.get(&key) {
            Some(Pair::Merge { excess, .. }) => Some(*excess),
            _ => None,
        }
    }

    fn add_cand(&mut self, a: usize, b: usize) {
        if let Some(excess) = self.pair(a, b) {
            self.cands.push(Cand {
                excess,
                a,
                b,
                va: self.ver[a],
                vb: self.ver[b],
            });
        }
    }

    fn merge_pair(&mut self, a: usize, b: usize) {
        let gb = self.groups[b].take().expect("live");
        let ga = self.groups[a].as_mut().expect("live");
        let Some(Pair::Merge { hull, centroid, .. }) = self.used.get(&(ga.key, gb.key)) else {
            unreachable!("a candidate pair is memoised mergeable");
        };
        let (hull, centroid) = (hull.clone(), *centroid);
        let mut h = DefaultHasher::new();
        h.write_u64(ga.key);
        h.write_u64(gb.key);
        ga.key = h.finish();
        ga.pts.extend_from_slice(&gb.pts);
        ga.vol += gb.vol;
        ga.verts = hull.vertices().iter().map(|&v| v + centroid).collect();
        ga.planes = hull
            .faces()
            .iter()
            .map(|f| (f.normal, f.offset + f.normal.dot(centroid)))
            .collect();
        let (lo, hi) = bounds(&ga.verts);
        ga.lo = lo;
        ga.hi = hi;
        ga.hull = Some((hull, centroid));
        self.ver[a] = self.ver[a].wrapping_add(1);
    }
}

/// Groups `cells` by the excess-bounded merge, in slot order, reusing `old`
/// pair results; returns the groups and the memo of what this run used.
pub(super) fn merge_cells(cells: &[ConvexCell], old: Memo, tau: f64) -> (Vec<Group>, Memo) {
    let n = cells.len();
    let mut m = Merger {
        tau,
        v_tol: 4.0 / 3.0 * std::f64::consts::PI * tau * tau * tau,
        old,
        used: HashMap::new(),
        groups: cells.iter().map(|c| Some(single(c))).collect(),
        ver: vec![0; n],
        cands: Vec::new(),
    };
    // Candidate pairs by a sweep over x: deterministic, O(n log n + pairs).
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| {
        let (gi, gj) = (m.groups[i].as_ref(), m.groups[j].as_ref());
        let (xi, xj) = (gi.map_or(0.0, |g| g.lo.x), gj.map_or(0.0, |g| g.lo.x));
        xi.total_cmp(&xj).then(i.cmp(&j))
    });
    for (k, &i) in order.iter().enumerate() {
        let reach = m.groups[i].as_ref().map_or(0.0, |g| g.hi.x) + tau;
        for &j in &order[k + 1..] {
            if m.groups[j].as_ref().is_some_and(|g| g.lo.x > reach) {
                break;
            }
            m.add_cand(i.min(j), i.max(j));
        }
    }
    loop {
        let (ver, groups) = (&m.ver, &m.groups);
        m.cands.retain(|c| {
            ver[c.a] == c.va && ver[c.b] == c.vb && groups[c.a].is_some() && groups[c.b].is_some()
        });
        let Some(best) = m
            .cands
            .iter()
            .copied()
            .reduce(|x, y| if cand_less(&y, &x) { y } else { x })
        else {
            break;
        };
        m.merge_pair(best.a, best.b);
        for c in 0..n {
            if c != best.a && m.groups[c].is_some() {
                m.add_cand(best.a.min(c), best.a.max(c));
            }
        }
    }
    let groups = m.groups.into_iter().flatten().collect();
    (groups, m.used)
}
