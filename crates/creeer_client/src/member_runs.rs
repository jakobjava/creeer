//! Coalescing subdivided FEA timber elements into seamless visual planks and poles.
//!
//! Internally a fastened plank is split into beam elements (every `LONGEST` metres and at each
//! nail joint) so the solver captures bending, buckling, and fastener loads. Drawing each FEA
//! element as a separate bevelled box with its own random wood tone makes a nailed plank look
//! shattered into segments. This module groups continuous collinear chains of matching section
//! so that:
//! - every element of one physical plank shares one deterministic wood tone and grain seed, and
//! - nearly-straight runs (within [`STRAIGHT_COS`] and [`STRAIGHT_SAG`]) draw as one continuous
//!   unbroken board or pole, splitting smoothly only where the timber visibly bends or breaks.

use crate::part_view::{self, Thing};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::Frame;
use std::collections::BTreeMap;

/// Minimum cosine between consecutive element directions to belong to the same physical timber
/// (~18°: allows bent beams, rejects L-corners and T-joints).
const SAME_TIMBER_COS: f64 = 0.95;
/// Minimum cosine between element directions to merge into one straight visual piece (~0.5°).
const STRAIGHT_COS: f64 = 0.99996;
/// Maximum transverse sag of an interior node off the merged straight chord (m: 2 mm).
const STRAIGHT_SAG: f64 = 0.002;
/// Maximum cross-section size difference (m) to treat two adjacent elements as the same timber.
const SECTION_TOL: f64 = 0.001;

struct Seg {
    k: usize,
    a: u32,
    b: u32,
    pa: DVec3,
    pb: DVec3,
    dir: DVec3,
    radius: f64,
    rect: Option<([f64; 2], DVec3)>,
}

impl Seg {
    fn other_node(&self, n: u32) -> u32 {
        if self.a == n { self.b } else { self.a }
    }

    fn point(&self, n: u32) -> DVec3 {
        if self.a == n { self.pa } else { self.pb }
    }

    /// Unit direction pointing *towards* `n`.
    fn dir_into(&self, n: u32) -> DVec3 {
        if self.b == n { self.dir } else { -self.dir }
    }

    /// Unit direction pointing *away from* `n`.
    fn dir_from(&self, n: u32) -> DVec3 {
        if self.a == n { self.dir } else { -self.dir }
    }
}

fn same_section(a: &Seg, b: &Seg) -> bool {
    match (a.rect, b.rect) {
        (Some(([ha0, ha1], ya)), Some(([hb0, hb1], yb))) => {
            (ha0 - hb0).abs() < SECTION_TOL
                && (ha1 - hb1).abs() < SECTION_TOL
                && ya.dot(yb).abs() > 0.98
        }
        (None, None) => (a.radius - b.radius).abs() < SECTION_TOL,
        _ => false,
    }
}

/// Unique smooth continuation of `idx` through shared node `node`, if any.
fn next_through(
    segs: &[Seg],
    at_node: &BTreeMap<u32, Vec<usize>>,
    idx: usize,
    node: u32,
) -> Option<usize> {
    let here = &segs[idx];
    let into = here.dir_into(node);
    let mut best: Option<(f64, usize)> = None;
    let mut count = 0usize;
    for &other in at_node.get(&node)? {
        if other == idx {
            continue;
        }
        let cand = &segs[other];
        if !same_section(here, cand) {
            continue;
        }
        let cos = into.dot(cand.dir_from(node));
        if cos > SAME_TIMBER_COS {
            count += 1;
            if best.is_none_or(|(b, _)| cos > b) {
                best = Some((cos, other));
            }
        }
    }
    // Reject ambiguous branches where two same-section members continue nearly collinearly.
    (count == 1).then(|| best.expect("count == 1").1)
}

/// Mutual unique continuation: `j` continues `i` through `node` and `i` continues `j` through `node`.
fn linked(segs: &[Seg], at_node: &BTreeMap<u32, Vec<usize>>, i: usize, node: u32) -> Option<usize> {
    let j = next_through(segs, at_node, i, node)?;
    (next_through(segs, at_node, j, node) == Some(i)).then_some(j)
}

/// Emits visual `Thing`s for all unbroken timber members of built structure `frame` at `(p, q)`.
pub fn emit(
    out: &mut Vec<Thing>,
    entity_key: u32,
    frame: &Frame,
    (p, q): (DVec3, DQuat),
    is_broken: impl Fn(usize) -> bool,
) {
    let mut segs = Vec::new();
    let mut at_node: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (k, &[a, b]) in frame.members.iter().enumerate() {
        let radius = frame.radii.get(k).copied().unwrap_or(frame.radius);
        if radius <= 0.0 || is_broken(k) {
            continue;
        }
        let (Some(na), Some(nb)) = (frame.nodes.get(a as usize), frame.nodes.get(b as usize))
        else {
            continue;
        };
        let (pa, pb) = (p + q * *na, p + q * *nb);
        let Some(dir) = (pb - pa).try_normalize() else {
            continue;
        };
        let rect = frame
            .boxes
            .get(k)
            .copied()
            .flatten()
            .map(|(h, y)| (h, q * y));
        let idx = segs.len();
        segs.push(Seg {
            k,
            a,
            b,
            pa,
            pb,
            dir,
            radius,
            rect,
        });
        at_node.entry(a).or_default().push(idx);
        at_node.entry(b).or_default().push(idx);
    }

    let mut visited = vec![false; segs.len()];
    // Pass 1: start from chain endpoints (open planks); pass 2: any closed loops.
    for open_only in [true, false] {
        for start in 0..segs.len() {
            if visited[start] {
                continue;
            }
            let left = linked(&segs, &at_node, start, segs[start].a);
            let right = linked(&segs, &at_node, start, segs[start].b);
            if open_only && left.is_some() && right.is_some() {
                continue;
            }
            // Walk from the open end (or `a` for a loop) along the chain.
            let mut cur = start;
            let mut head = if left.is_none() {
                segs[start].a
            } else {
                segs[start].b
            };
            let mut chain: Vec<(usize, u32, u32)> = Vec::new();
            while !visited[cur] {
                visited[cur] = true;
                let tail = segs[cur].other_node(head);
                chain.push((cur, head, tail));
                let Some(next) = linked(&segs, &at_node, cur, tail) else {
                    break;
                };
                cur = next;
                head = tail;
            }
            emit_chain(out, entity_key, &segs, &chain);
        }
    }
}

/// Emits one continuous plank/pole chain: shared deterministic `key`, straight runs coalesced.
fn emit_chain(out: &mut Vec<Thing>, entity_key: u32, segs: &[Seg], chain: &[(usize, u32, u32)]) {
    let plank_key = chain.iter().map(|&(i, _, _)| segs[i].k).min().unwrap_or(0);
    let mut i = 0;
    while i < chain.len() {
        let (first_idx, start_node, mut end_node) = chain[i];
        let start_pos = segs[first_idx].point(start_node);
        let first_dir = segs[first_idx].dir_from(start_node);
        let mut interior: Vec<DVec3> = Vec::new();
        let mut j = i + 1;
        while j < chain.len() {
            let (next_idx, mid_node, next_end) = chain[j];
            let next_dir = segs[next_idx].dir_from(mid_node);
            if first_dir.dot(next_dir) < STRAIGHT_COS {
                break;
            }
            let cand_end = segs[next_idx].point(next_end);
            let Some(chord) = (cand_end - start_pos).try_normalize() else {
                break;
            };
            let mid_pos = segs[next_idx].point(mid_node);
            let fits = interior
                .iter()
                .copied()
                .chain(std::iter::once(mid_pos))
                .all(|pt| {
                    let d = pt - start_pos;
                    (d - chord * d.dot(chord)).length() <= STRAIGHT_SAG
                });
            if !fits {
                break;
            }
            interior.push(mid_pos);
            end_node = next_end;
            j += 1;
        }
        let end_pos = segs[chain[j - 1].0].point(end_node);
        let rep = &segs[first_idx];
        out.extend(part_view::member(
            entity_key,
            plank_key,
            (start_pos, end_pos),
            rep.radius,
            rep.rect,
        ));
        i = j;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part_view::Form;

    fn rect_member() -> Option<([f64; 2], DVec3)> {
        Some(([0.075, 0.0375], DVec3::Y))
    }

    #[test]
    fn straight_subdivided_plank_with_nail_joint_merges_into_one_board() {
        // 3 m stringer split at 0.35 m (nail), 1 m, 2 m + a nail joint (radius 0) at node 1.
        let frame = Frame {
            nodes: vec![
                DVec3::new(0.0, 0.0, 0.0),
                DVec3::new(0.35, 0.0, 0.0),
                DVec3::new(1.0, 0.0, 0.0),
                DVec3::new(2.0, 0.0, 0.0),
                DVec3::new(3.0, 0.0, 0.0),
                DVec3::new(0.35, 0.10, 0.0), // deck board node across nail
            ],
            members: vec![[0, 1], [1, 2], [2, 3], [3, 4], [1, 5]],
            radius: 0.075,
            radii: vec![0.075, 0.075, 0.075, 0.075, 0.0],
            boxes: vec![
                rect_member(),
                rect_member(),
                rect_member(),
                rect_member(),
                None,
            ],
        };
        let mut out = Vec::new();
        emit(&mut out, 42, &frame, (DVec3::ZERO, DQuat::IDENTITY), |_| {
            false
        });
        assert_eq!(out.len(), 1, "merged into one seamless 3 m plank: {out:?}");
        assert_eq!(out[0].form, Form::Block(DVec3::new(1.5, 0.075, 0.0375)));
        assert!((out[0].centre - DVec3::new(1.5, 0.0, 0.0)).length() < 1e-9);
    }

    #[test]
    fn visibly_bent_plank_keeps_one_uniform_key_and_shows_bend() {
        // 3 m plank sagging 4 cm at midspan (> 2 mm sag and > 0.5° angle between elements).
        let frame = Frame {
            nodes: vec![
                DVec3::new(0.0, 0.0, 0.0),
                DVec3::new(1.0, -0.03, 0.0),
                DVec3::new(2.0, -0.03, 0.0),
                DVec3::new(3.0, 0.0, 0.0),
            ],
            members: vec![[0, 1], [1, 2], [2, 3]],
            radius: 0.075,
            radii: vec![0.075, 0.075, 0.075],
            boxes: vec![rect_member(), rect_member(), rect_member()],
        };
        let mut out = Vec::new();
        emit(&mut out, 42, &frame, (DVec3::ZERO, DQuat::IDENTITY), |_| {
            false
        });
        assert_eq!(out.len(), 3, "shows real bend: {out:?}");
        assert!(out.iter().all(|t| t.key == out[0].key), "uniform plank key");
    }

    #[test]
    fn broken_element_and_l_corner_never_merge_across_break_or_corner() {
        // Plank A (0-1-2) with element 1 broken, plus perpendicular plank B (2-3).
        let frame = Frame {
            nodes: vec![
                DVec3::new(0.0, 0.0, 0.0),
                DVec3::new(1.0, 0.0, 0.0),
                DVec3::new(2.0, 0.0, 0.0),
                DVec3::new(3.0, 0.0, 0.0),
                DVec3::new(3.0, 0.0, 1.0),
            ],
            members: vec![[0, 1], [1, 2], [2, 3], [3, 4]],
            radius: 0.075,
            radii: vec![0.075, 0.075, 0.075, 0.075],
            boxes: vec![rect_member(); 4],
        };
        let mut out = Vec::new();
        emit(&mut out, 7, &frame, (DVec3::ZERO, DQuat::IDENTITY), |k| {
            k == 1
        });
        assert_eq!(out.len(), 3, "split at break and corner: {out:?}");
    }
}
