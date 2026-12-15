//! A model held to the style and to its manifest entry (`docs/art-style.md` §7, §11.3).
//!
//! - its triangles within its class's budget; a skinned model's each piece at each level (the
//!   body as a character, the others as wearables);
//! - a skinned model's weights: none negative, each vertex's summing to one;
//! - its bounding box as the manifest says, within a centimetre (size, scale and origin);
//! - unit normals and no degenerate triangles; vertex data finite, with every baked mask
//!   (occlusion, wear, tone, height) inside 0–1 and skin weights finite;
//! - manifest level errors finite, non-negative and in order, and every piece present at
//!   every level a sibling piece has; no edge shared by three or more triangles;
//! - smooth curves: across every smoothly shaded edge, the facets stray from the curve they
//!   stand for by at most 1 % of its radius or 1 mm, whichever is more (at the close-up level:
//!   the others are drawn only where their facets are under half a pixel).

use crate::model::Class;

use crate::model::{Entry, Model};
use creeer_math::det;
use creeer_math::glam::Vec3;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// How far the bounding box may differ from the manifest's (m).
pub const BOUNDS_TOLERANCE: f64 = 0.01;
/// The largest share of a curve's radius its facets may stray from it.
pub const SAGITTA_SHARE: f64 = 0.01;
/// The facets may always stray this far (m): below it no one sees a facet.
pub const SAGITTA_FLOOR: f64 = 0.001;
/// The smallest triangle (m²).
pub const SMALLEST_AREA: f64 = 1e-10;

/// `x` within `tol` of zero. False when the values are incomparable (a NaN `x`): written with
/// `partial_cmp` so a NaN fails the test instead of evading a negated comparison.
fn near(x: f64, tol: f64) -> bool {
    matches!(
        x.abs().partial_cmp(&tol),
        Some(Ordering::Less | Ordering::Equal)
    )
}

/// What is wrong with `model` as `entry` describes it; empty when nothing is.
pub fn check(model: &Model, entry: &Entry) -> Vec<String> {
    let mut problems = Vec::new();
    if model.parts.is_empty() {
        let budget = entry.class.budget();
        if model.triangles() > budget {
            problems.push(format!(
                "{} triangles, over a {:?}'s {budget}",
                model.triangles(),
                entry.class
            ));
        }
    } else {
        problems.extend(levels(model));
        problems.extend(missing_levels(model));
    }
    problems.extend(manifest_levels(entry));
    problems.extend(finite_vertices(model));
    problems.extend(weights(model));
    let (lo, hi) = model.bounds();
    let (want_lo, want_hi) = entry.bounds;
    for axis in 0..3 {
        for (got, want, side) in [
            (lo[axis], want_lo[axis], "least"),
            (hi[axis], want_hi[axis], "most"),
        ] {
            if !near(f64::from(got) - want, BOUNDS_TOLERANCE) {
                problems.push(format!(
                    "its {side} {} is {got:.3} m, the manifest says {want:.3} m",
                    ["x", "y", "z"][axis]
                ));
            }
        }
    }
    if let Some(v) = model
        .vertices
        .iter()
        .find(|v| !near(f64::from(Vec3::from(v.normal).length()) - 1.0, 1e-3))
    {
        problems.push(format!(
            "a normal that is not a unit vector at {:?}",
            v.position
        ));
    }
    let degenerate = (model.indices.as_chunks::<3>().0.iter())
        .filter(|t| {
            !matches!(
                f64::from(area(model, t.as_slice())).partial_cmp(&SMALLEST_AREA),
                Some(Ordering::Greater | Ordering::Equal)
            )
        })
        .count();
    if degenerate > 0 {
        problems.push(format!("{degenerate} degenerate triangles"));
    }
    let close = close_up(model);
    let edges = shared_edges(&close);
    if let Some((stray, limit, at)) = worst_facet(&close, &edges) {
        problems.push(format!(
            "a smoothly shaded edge at {at:?} strays {:.1} mm from its curve, more than {:.1} mm: \
             it needs more segments (art-style.md §7)",
            stray * 1e3,
            limit * 1e3
        ));
    }
    problems.extend(non_manifold(&close));
    problems
}

/// Each piece's triangles at each level within its budget: the body's a character's, the
/// rest a wearable's.
fn levels(model: &Model) -> Vec<String> {
    let mut drawn: BTreeMap<(&str, u8), usize> = BTreeMap::new();
    for part in &model.parts {
        *drawn.entry((part.piece.as_str(), part.level)).or_default() += part.triangles();
    }
    let mut out = Vec::new();
    for ((piece, level), triangles) in drawn {
        let class = if piece == "body" {
            Class::Character
        } else {
            Class::Wearable
        };
        let budget = class.level_budget(level);
        if triangles > budget {
            out.push(format!(
                "{piece} at level {level}: {triangles} triangles, over a {class:?}'s {budget}"
            ));
        }
    }
    out
}

/// The manifest's level errors, when it keeps any: each finite, non-negative, and no less
/// than the finer level's (a coarser level is never closer to the close-up one).
fn manifest_levels(entry: &Entry) -> Vec<String> {
    let Some(levels) = entry.levels else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if levels.iter().any(|l| !l.is_finite()) {
        out.push(format!("its manifest levels {levels:?} are not finite"));
    }
    if levels.iter().any(|&l| l < 0.0) {
        out.push(format!(
            "its manifest levels {levels:?} include a negative error"
        ));
    }
    if !(levels[0] <= levels[1] && levels[1] <= levels[2]) {
        out.push(format!(
            "its manifest levels {levels:?} fall as the level coarsens"
        ));
    }
    out
}

/// A piece missing a level its siblings have: at that distance the runtime draws nothing of
/// it (no close-up piece) or measures no error for it, so it vanishes mid-range.
fn missing_levels(model: &Model) -> Vec<String> {
    let mut by_piece: BTreeMap<&str, BTreeSet<u8>> = BTreeMap::new();
    for part in &model.parts {
        by_piece
            .entry(part.piece.as_str())
            .or_default()
            .insert(part.level);
    }
    let all: BTreeSet<u8> = by_piece.values().flatten().copied().collect();
    let mut out = Vec::new();
    for (piece, have) in by_piece {
        for level in &all {
            if !have.contains(level) {
                out.push(format!(
                    "{piece} has no level {level}: its siblings have one, \
                     so it is dropped at that distance"
                ));
            }
        }
    }
    out
}

/// Vertex data a crafted file could make non-finite or out of range, checked with predicates
/// a NaN fails (every `>` comparison is false for NaN, so none of these uses one): positions
/// and grain finite, weights finite, and each baked mask inside its 0–1 range.
fn finite_vertices(model: &Model) -> Vec<String> {
    let bad_position = model
        .vertices
        .iter()
        .filter(|v| v.position.iter().any(|x| !x.is_finite()))
        .count();
    let bad_grain = model
        .vertices
        .iter()
        .filter(|v| v.grain.iter().any(|x| !x.is_finite()))
        .count();
    let bad_weight = model
        .vertices
        .iter()
        .filter(|v| v.weights.iter().any(|w| !w.is_finite()))
        .count();
    let bad_mask = model
        .vertices
        .iter()
        .filter(|v| {
            [v.occlusion, v.wear, v.tone, v.height]
                .iter()
                .any(|x| !(0.0..=1.0).contains(x))
        })
        .count();
    let mut out = Vec::new();
    for (bad, what) in [
        (bad_position, "a non-finite position"),
        (bad_grain, "a non-finite grain coordinate"),
        (bad_weight, "a non-finite weight"),
        (
            bad_mask,
            "a baked mask outside 0-1 (occlusion, wear, tone or height)",
        ),
    ] {
        if bad > 0 {
            out.push(format!("{bad} vertices with {what}"));
        }
    }
    out
}

/// A skinned model's weights: none negative, each vertex's summing to one.
fn weights(model: &Model) -> Vec<String> {
    if model.bones.is_empty() {
        return Vec::new();
    }
    let bad = (model.vertices.iter())
        .filter(|v| {
            // Negated range tests: a NaN weight fails here instead of evading both tests.
            v.weights.iter().any(|&w| !(0.0..=1.0).contains(&w))
                || !near(f64::from(v.weights.iter().sum::<f32>() - 1.0), 1e-3)
        })
        .count();
    if bad == 0 {
        Vec::new()
    } else {
        vec![format!("{bad} vertices whose weights do not sum to one")]
    }
}

/// The model at its close-up level only (all of it, without levels).
fn close_up(model: &Model) -> Model {
    if model.parts.is_empty() {
        return model.clone();
    }
    let mut out = Model {
        vertices: model.vertices.clone(),
        ..Model::default()
    };
    for part in model.parts.iter().filter(|p| p.level == 0) {
        out.indices
            .extend_from_slice(&model.indices[part.first..part.first + part.count]);
    }
    out
}

fn corner(model: &Model, i: u32) -> Vec3 {
    Vec3::from(model.vertices[i as usize].position)
}

fn area(model: &Model, t: &[u32]) -> f32 {
    let [a, b, c] = [t[0], t[1], t[2]].map(|i| corner(model, i));
    (b - a).cross(c - a).length() / 2.0
}

/// A vertex as shading sees it: where it is and which way it faces, to 0.1 mm and 0.001.
fn key(model: &Model, i: u32) -> [i32; 6] {
    let v = &model.vertices[i as usize];
    let q = |x: f32, step: f32| {
        #[allow(clippy::cast_possible_truncation)] // models are metres across
        let k = (x / step).round() as i32;
        k
    };
    [
        q(v.position[0], 1e-4),
        q(v.position[1], 1e-4),
        q(v.position[2], 1e-4),
        q(v.normal[0], 1e-3),
        q(v.normal[1], 1e-3),
        q(v.normal[2], 1e-3),
    ]
}

/// Triangles sharing an edge, each with the triangle and the edge's two vertices.
type Shared = Vec<(usize, u32, u32)>;

/// Edges by their two ends' shading keys: two triangles that share both keys share a smooth
/// edge. A sorted map, so every pass over the edges visits them in the same order.
fn shared_edges(model: &Model) -> BTreeMap<([i32; 6], [i32; 6]), Shared> {
    let mut edges: BTreeMap<([i32; 6], [i32; 6]), Shared> = BTreeMap::new();
    for (k, t) in model.indices.as_chunks::<3>().0.iter().enumerate() {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (ka, kb) = (key(model, a), key(model, b));
            let id = if ka < kb { (ka, kb) } else { (kb, ka) };
            edges.entry(id).or_default().push((k, a, b));
        }
    }
    edges
}

/// Edges shared by three or more triangles, by their exact vertex pair: not a surface two
/// facets can be smooth across. (By shading key instead, the shipped engineer's sliver
/// triangles put distinct vertices in one 0.1 mm key and read as shared edges; that quantised
/// key is the facet check's known residue, recorded in ADR-00XX.)
fn non_manifold(model: &Model) -> Vec<String> {
    let mut counts: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for t in model.indices.as_chunks::<3>().0 {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let pair = if a < b { (a, b) } else { (b, a) };
            *counts.entry(pair).or_default() += 1;
        }
    }
    let bad = counts.values().filter(|&&n| n >= 3).count();
    if bad == 0 {
        Vec::new()
    } else {
        vec![format!(
            "{bad} non-manifold edges, each shared by three or more triangles"
        )]
    }
}

/// The smoothly shaded edge whose facets stray furthest beyond their limit: (stray, limit,
/// where), if any does. Ties (exactly equal excess) report the lexicographically smallest
/// reported point, so the answer is the same on every run.
fn worst_facet(
    model: &Model,
    edges: &BTreeMap<([i32; 6], [i32; 6]), Shared>,
) -> Option<(f64, f64, [f32; 3])> {
    let tri = |k: usize| &model.indices[3 * k..3 * k + 3];
    let normal = |k: usize| {
        let [a, b, c] = [tri(k)[0], tri(k)[1], tri(k)[2]].map(|i| corner(model, i));
        (b - a).cross(c - a).normalize_or_zero()
    };
    let mut worst: Option<(f64, f64, [f32; 3])> = None;
    for shared in edges.values() {
        let [(t1, a, b), (t2, _, _)] = shared.as_slice() else {
            continue;
        };
        let theta = det::acos(f64::from(normal(*t1).dot(normal(*t2)).clamp(-1.0, 1.0)));
        let (e0, e1) = (corner(model, *a), corner(model, *b));
        let length = f64::from((e1 - e0).length());
        if theta < 1e-6 || length <= 0.0 {
            continue;
        }
        // Each triangle's width across the edge: its height on it.
        let width = |k: usize| 2.0 * f64::from(area(model, tri(k))) / length;
        let chord = width(*t1).min(width(*t2));
        // A polygon of chords `chord` turning by θ at each edge stands for a circle of radius
        // r = chord / (2 sin(θ/2)); each chord strays (chord/2)·tan(θ/4) from it.
        let radius = chord / (2.0 * det::sin(theta / 2.0));
        let stray = chord / 2.0 * det::tan(theta / 4.0);
        let limit = (SAGITTA_SHARE * radius).max(SAGITTA_FLOOR);
        let at = e0.to_array();
        let wins = match worst {
            None => true,
            Some((s, l, best_at)) => {
                let best = s - l;
                let excess = stray - limit;
                excess > best || (excess.to_bits() == best.to_bits() && at < best_at)
            }
        };
        if stray > limit && wins {
            worst = Some((stray, limit, at));
        }
    }
    worst
}
