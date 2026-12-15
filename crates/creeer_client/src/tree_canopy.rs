//! Tree branching and foliage for felled/notched trees (`tree_draw.rs`).

use crate::part_view::{Made, Thing};
use crate::physics_sandbox::PhysicsSnapshot;
use crate::tree_draw::{
    Foliage, Mass, Placing, hash_signed, lod_for_distance, rod, tree_variation, up_the_stem,
};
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

/// Draws a stem span as rod segments along the tree's skeleton centreline (`Tree::centreline_at`
/// at its surface radius), so a felled or notched stem stands exactly where the standing mesh
/// puts it — bow, gnarl and flare included (`r_scale` for peeled spans). Segments between the
/// span's ends and every centreline ring height inside it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stem_things<F: Fn(DVec3) -> DVec3>(
    out: &mut Vec<Thing>,
    tree: &Tree,
    (from, to): (f64, f64),
    at: &Placing<F>,
    made: Made,
    salt: u64,
    r_scale: f64,
) {
    let mut zs: Vec<f64> = vec![from];
    for r in &tree.stem_rings {
        if r.centre.z > from && r.centre.z < to {
            zs.push(r.centre.z);
        }
    }
    zs.push(to);
    for w in zs.windows(2) {
        let (a, b) = (w[0], w[1]);
        if b - a < 0.02 {
            continue;
        }
        rod(
            out,
            at,
            (tree.centreline_at(a), tree.centreline_at(b)),
            (
                (tree.surface_radius(a) * r_scale).max(0.004),
                (tree.surface_radius(b) * r_scale).max(0.003),
            ),
            made,
            at.key * 64 + salt,
        );
    }
}

fn tiered(species: &Species) -> bool {
    species.crown.outline == Outline::Cone
}

/// Draws primary branches, optional forked sub-branches, and foliage on notched/felled trees.
/// Branch bases sit on the skeleton centreline and, when the tree carries its skeleton, each
/// branch is drawn as its skeleton branch's own curved segments (the standing tube, segment by
/// segment) — branch bases keep their standing positions at the fall.
#[allow(clippy::cast_possible_truncation)] // colour variation to the instance word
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
    // Every cluster carries the tree's own seed and species variation, so a felled
    // or notched crown is instanced in the standing tree's material (tree_draw::draw).
    let variation = tree_variation(species);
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
    // Crown-split leaders (order 0 past the trunk): the standing tree above the split is
    // these tubes, not the spine pole — draw them (clipped to this part) with their leaves,
    // or above-split boughs float beside a pole no standing tree has.
    if let Some(skel) = &tree.skeleton {
        for (li, leader) in skel
            .branches
            .iter()
            .skip(1)
            .filter(|l| l.order == 0)
            .enumerate()
        {
            let key = at.key * 4096 + 16 + li as u64;
            for w in leader.nodes.windows(2) {
                let (a, b) = (scale_pt(w[0].pos), scale_pt(w[1].pos));
                let (lo, hi) = (a.z.min(b.z), a.z.max(b.z));
                if hi < part.from || lo > part.to {
                    continue;
                }
                // Clip the segment to the part's span (lerp on z).
                let clip = |p: DVec3, q: DVec3, z: f64| -> DVec3 {
                    let span = (q.z - p.z).abs();
                    if span < 1e-12 {
                        p
                    } else {
                        p.lerp(q, ((z - p.z) / (q.z - p.z)).clamp(0.0, 1.0))
                    }
                };
                let a2 = if a.z < part.from {
                    clip(a, b, part.from)
                } else {
                    a
                };
                let b2 = if b.z > part.to {
                    clip(a, b, part.to)
                } else {
                    b
                };
                rod(
                    &mut out.things,
                    at,
                    (a2, b2),
                    (
                        (w[0].radius * r_scale).max(0.004),
                        (w[1].radius * r_scale).max(0.003),
                    ),
                    Made::Log(at.species),
                    key,
                );
            }
        }
        for anchor in &skel.anchors[..skel.leader_anchors] {
            let p = scale_pt(anchor.pos);
            if p.z < part.from || p.z > part.to {
                continue;
            }
            let centre = (at.place)(p);
            let yaw = det::atan2(anchor.dir.y, anchor.dir.x);
            out.foliage.push(Foliage {
                centre,
                turn: up_the_stem(at.turn) * DQuat::from_rotation_y(yaw),
                half: DVec3::splat(0.45 * anchor.size * r_scale).max(DVec3::splat(0.26)),
                mass: if tiers { Mass::Tier } else { Mass::Clump },
                species: at.species,
                lod: lod_for_distance((centre - eye).length()),
                seed: part.seed,
                variation,
            });
        }
    }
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
                    seed: part.seed,
                    variation,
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
            seed: part.seed,
            variation,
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
            seed: part.seed,
            variation,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree_draw::Placing;
    use creeer_math::glam::DQuat;
    use creeer_sim::trees::{Part, Tree};

    #[test]
    fn felled_split_crown_keeps_its_leaders() {
        // REVIEW-4 #3: above the crown split the standing tree is its leader tubes, not
        // the spine pole the felled stem drew — felled, those order-0 leaders (and the
        // leaves on them) must still be drawn, or boughs float beside a pole no standing
        // tree has.
        let species = creeer_sim::trees::species::load(&crate::content::data()).expect("species");
        let (idx, sp) = species
            .iter()
            .enumerate()
            .find(|(_, s)| s.form.crown_split < 0.94)
            .expect("a splitting species");
        let tree = Tree::grow(sp, 42, 0.5);
        let skel = tree.skeleton.as_ref().expect("grown skeleton");
        assert!(!skel.leader_azimuths.is_empty(), "split leaders present");
        assert!(skel.leader_anchors > 0, "leader anchors present");
        let (r_scale, h_scale) = creeer_sim::trees::skeleton::instance_scale(sp, skel, tree.dbh);
        let scale_pt = |p: DVec3| DVec3::new(p.x * r_scale, p.y * r_scale, p.z * h_scale);
        let trunk_top = skel.branches[0].nodes.last().expect("trunk").pos.z * h_scale;
        let part = Part {
            species: u16::try_from(idx).expect("few species"),
            seed: 42,
            dbh: tree.dbh,
            from: trunk_top - 0.5,
            to: tree.height,
            cut: Vec::new(),
        };
        let mut snap = PhysicsSnapshot::default();
        let at = Placing {
            place: |p: DVec3| p,
            turn: DQuat::IDENTITY,
            species: u16::try_from(idx).expect("few species"),
            key: 7,
        };
        branches(
            &mut snap,
            &tree,
            &part,
            &at,
            sp,
            true,
            DVec3::new(0.0, 0.0, 1.0),
        );

        // Leader tube segments: every leader segment inside the span is drawn (its
        // midpoint is some rod's centre).
        let leaders: Vec<_> = skel
            .branches
            .iter()
            .skip(1)
            .filter(|l| l.order == 0)
            .collect();
        assert!(!leaders.is_empty());
        let mut drawn = 0usize;
        let mut expected = 0usize;
        for leader in &leaders {
            for w in leader.nodes.windows(2) {
                let (a, b) = (scale_pt(w[0].pos), scale_pt(w[1].pos));
                if b.z < part.from || a.z > part.to {
                    continue;
                }
                expected += 1;
                let mid = 0.5 * (a + b);
                if snap
                    .things
                    .iter()
                    .any(|th| (th.centre - mid).length() < 0.08)
                {
                    drawn += 1;
                }
            }
        }
        assert_eq!(
            drawn, expected,
            "leader segments drawn {drawn} of {expected} above the split"
        );

        // Leaves on the leaders: a foliage cluster near an in-span leader anchor.
        let anchor_hit = skel.anchors[..skel.leader_anchors].iter().any(|a| {
            let p = scale_pt(a.pos);
            p.z >= part.from
                && p.z <= part.to
                && snap.foliage.iter().any(|f| (f.centre - p).length() < 0.35)
        });
        assert!(anchor_hit, "foliage hangs on a leader above the split");
    }
}
