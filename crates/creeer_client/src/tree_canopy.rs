//! Tree branching and foliage for felled/notched trees (`tree_draw.rs`).

use crate::part_view::Made;
use crate::physics_sandbox::PhysicsSnapshot;
use crate::tree_draw::{Foliage, Mass, Placing, hash_signed, lod_for_distance, rod, up_the_stem};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::trees::species::Outline;
use creeer_sim::trees::{Part, Species, Tree};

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
        if let Some(branch) = branch2.get(flat) {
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
            let side = d.cross(DVec3::Z).try_normalize().unwrap_or(DVec3::X);
            let fork_base = base + d * (0.48 * l);
            let spread = species.form.fork_spread;
            for (fi, sgn) in [-1.0_f64, 1.0].into_iter().enumerate() {
                let fd = (d * 0.78 + side * (spread * sgn) + DVec3::Z * 0.25).normalize();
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
        let centre = (at.place)(base + d * (0.68 * l));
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
