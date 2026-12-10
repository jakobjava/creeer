//! Tree branching and foliage for felled/notched trees (`tree_draw.rs`).

use crate::part_view::Made;
use crate::physics_sandbox::PhysicsSnapshot;
use crate::tree_draw::{Foliage, Mass, Placing, hash_signed, lod_for_distance, rod, up_the_stem};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::trees::species::Outline;
use creeer_sim::trees::{Part, Species, Tree};

/// A point on a skeleton branch at fraction `frac` of its node-along length (scaled tree
/// frame), with the branch tangent there: where forks leave and foliage hangs, on the
/// curved branch as drawn — not on its straight base→tip chord.
fn branch_at(
    branch: &creeer_sim::trees::skeleton::BranchData,
    scale_pt: impl Fn(DVec3) -> DVec3,
    frac: f64,
) -> (DVec3, DVec3) {
    let total = branch.nodes.last().map_or(1.0, |n| n.along).max(1e-9);
    let target = frac * total;
    for w in branch.nodes.windows(2) {
        if target >= w[0].along && target <= w[1].along {
            let span = (w[1].along - w[0].along).max(1e-12);
            let t = (target - w[0].along) / span;
            let a = scale_pt(w[0].pos);
            let b = scale_pt(w[1].pos);
            return (a.lerp(b, t), (b - a).normalize_or(DVec3::Z));
        }
    }
    let last = scale_pt(branch.nodes.last().expect("nodes").pos);
    (last, DVec3::Z)
}

fn tiered(species: &Species) -> bool {
    species.crown.outline == Outline::Cone
}

/// Draws primary branches, optional forked sub-branches, and foliage on notched/felled trees.
/// Branch bases sit on the skeleton centreline and, when the tree carries its skeleton, each
/// branch is drawn as its skeleton branch's own curved segments (the standing tube, segment by
/// segment) — branch bases keep their standing positions at the fall.
pub(crate) fn branches<F: Fn(DVec3) -> DVec3>(
    out: &mut PhysicsSnapshot,
    tree: &Tree,
    part: &Part,
    at: &Placing<F>,
    species: &Species,
    with_forks: bool,
    eye: DVec3,
) {
    let kept = tree.kept(part);
    let tiers = tiered(species);
    // The skeleton's bough branches (order 2), in branch-record order, scaled as the tree is.
    let branch2: Vec<&creeer_sim::trees::skeleton::BranchData> = tree
        .skeleton
        .as_ref()
        .map(|skel| skel.branches.iter().filter(|l| l.order == 2).collect())
        .unwrap_or_default();
    let (r_scale, h_scale) = tree.skeleton.as_ref().map_or((1.0, 1.0), |skel| {
        creeer_sim::trees::skeleton::instance_scale(species, skel, tree.dbh)
    });
    let scale_pt = |p: DVec3| DVec3::new(p.x * r_scale, p.y * r_scale, p.z * h_scale);
    // Flat branch index of each node's first branch (records order).
    let mut starts: Vec<usize> = Vec::with_capacity(tree.nodes.len());
    let mut acc = 0usize;
    for node in &tree.nodes {
        starts.push(acc);
        acc += node.branches.len();
    }
    for (j, &(k, b)) in kept.iter().enumerate() {
        let node = &tree.nodes[k];
        let branch = &node.branches[b];
        let d = branch.direction();
        let base = tree.centreline_at(node.z);
        let key = at.key * 4096 + 64 + j as u64;
        let tip = base + d * branch.length;
        let flat = starts[k] + b;
        let tube = branch2.get(flat).copied();
        if let Some(branch) = tube {
            for w in branch.nodes.windows(2) {
                rod(
                    &mut out.things,
                    at,
                    (scale_pt(w[0].pos), scale_pt(w[1].pos)),
                    (
                        (w[0].radius * r_scale).max(0.004),
                        (w[1].radius * r_scale).max(0.003),
                    ),
                    Made::Log(at.species),
                    key,
                );
            }
        } else {
            rod(
                &mut out.things,
                at,
                (base, tip),
                (branch.radius.max(0.012), (0.22 * branch.radius).max(0.005)),
                Made::Log(at.species),
                key,
            );
        }
        if tiers {
            continue;
        }
        let l = branch.length;
        if with_forks && species.form.fork_spread > 0.05 && branch.radius >= 0.022 && l > 0.8 {
            // Forks leave the curved branch where the standing skeleton forks them (its
            // tangent there), not off the straight chord.
            let (fork_base, tangent) = tube.map_or((base + d * (0.48 * l), d), |tb| {
                branch_at(tb, scale_pt, 0.48)
            });
            let side = tangent.cross(DVec3::Z).try_normalize().unwrap_or(DVec3::X);
            let spread = species.form.fork_spread;
            for (fi, sgn) in [-1.0_f64, 1.0].into_iter().enumerate() {
                let fd = (tangent * 0.78 + side * (spread * sgn) + DVec3::Z * 0.25).normalize();
                let fl = 0.56 * l;
                let ftip = fork_base + fd * fl;
                rod(
                    &mut out.things,
                    at,
                    (fork_base, ftip),
                    (branch.radius * 0.58, branch.radius * 0.16),
                    Made::Log(at.species),
                    key * 5 + fi as u64 + 1,
                );
                let centre = (at.place)(fork_base + fd * (0.72 * fl));
                out.foliage.push(Foliage {
                    centre,
                    turn: up_the_stem(at.turn) * DQuat::from_rotation_y(branch.azimuth + 0.4 * sgn),
                    half: DVec3::new(0.46 * fl, 0.36 * fl, 0.42 * fl).max(DVec3::splat(0.22)),
                    mass: Mass::Clump,
                    species: at.species,
                    lod: lod_for_distance((centre - eye).length()),
                });
            }
        }
        let turn = up_the_stem(at.turn) * DQuat::from_rotation_y(branch.azimuth);
        let hang = tube.map_or(base + d * (0.68 * l), |tb| branch_at(tb, scale_pt, 0.68).0);
        let centre = (at.place)(hang);
        out.foliage.push(Foliage {
            centre,
            turn,
            half: DVec3::new(0.50 * l, 0.38 * l, 0.46 * l).max(DVec3::splat(0.26)),
            mass: Mass::Clump,
            species: at.species,
            lod: lod_for_distance((centre - eye).length()),
        });
    }
    if !tiers {
        return;
    }
    let mut whorls: Vec<usize> = kept.iter().map(|kb| kb.0).collect();
    whorls.dedup();
    for k in whorls {
        let node = &tree.nodes[k];
        let reach = (kept.iter().filter(|kb| kb.0 == k))
            .map(|kb| {
                let b = &node.branches[kb.1];
                det::sin(b.angle) * b.length
            })
            .fold(0.0, f64::max);
        let drop = 1.05 * species.branching.spacing + 0.28 * reach;
        #[allow(clippy::cast_precision_loss)]
        let twist = (k as f64) * 2.399 + hash_signed(at.key + k as u64);
        let centre = (at.place)(tree.centreline_at(node.z - 0.32 * drop));
        out.foliage.push(Foliage {
            centre,
            turn: up_the_stem(at.turn) * DQuat::from_rotation_y(twist),
            half: DVec3::new(
                (reach * 1.12).max(0.32),
                0.56 * drop,
                (reach * 1.12).max(0.32),
            ),
            mass: Mass::Tier,
            species: at.species,
            lod: lod_for_distance((centre - eye).length()),
        });
    }
}
