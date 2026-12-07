//! Tree branching and foliage for felled/notched trees (`tree_draw.rs`).

use crate::part_view::Made;
use crate::physics_sandbox::PhysicsSnapshot;
use crate::tree_draw::{Foliage, Mass, Placing, hash_signed, rod, stem_bow, up_the_stem};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::trees::species::Outline;
use creeer_sim::trees::{Part, Species, Tree};

fn tiered(species: &Species) -> bool {
    species.crown.outline == Outline::Cone
}

/// Draws primary branches, optional forked sub-branches, and foliage on notched/felled trees.
pub(crate) fn branches<F: Fn(DVec3) -> DVec3>(
    out: &mut PhysicsSnapshot,
    tree: &Tree,
    part: &Part,
    at: &Placing<F>,
    species: &Species,
    curved: bool,
    with_forks: bool,
) {
    let kept = tree.kept(part);
    let tiers = tiered(species);
    for (j, &(k, b)) in kept.iter().enumerate() {
        let node = &tree.nodes[k];
        let branch = &node.branches[b];
        let d = branch.direction();
        let bow = if curved {
            stem_bow(at.key, node.z, tree.height, species.form.trunk_curve)
        } else {
            DVec3::ZERO
        };
        let base = bow + DVec3::new(0.0, 0.0, node.z);
        let key = at.key * 4096 + 64 + j as u64;
        let tip = base + d * branch.length;
        rod(
            &mut out.things,
            at,
            (base, tip),
            (branch.radius.max(0.012), (0.22 * branch.radius).max(0.005)),
            Made::Log(at.species),
            key,
        );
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
                out.foliage.push(Foliage {
                    centre: (at.place)(fork_base + fd * (0.72 * fl)),
                    turn: up_the_stem(at.turn) * DQuat::from_rotation_y(branch.azimuth + 0.4 * sgn),
                    half: DVec3::new(0.46 * fl, 0.36 * fl, 0.42 * fl).max(DVec3::splat(0.22)),
                    mass: Mass::Clump,
                    species: at.species,
                });
            }
        }
        let turn = up_the_stem(at.turn) * DQuat::from_rotation_y(branch.azimuth);
        out.foliage.push(Foliage {
            centre: (at.place)(base + d * (0.68 * l)),
            turn,
            half: DVec3::new(0.50 * l, 0.38 * l, 0.46 * l).max(DVec3::splat(0.26)),
            mass: Mass::Clump,
            species: at.species,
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
        let bow = if curved {
            stem_bow(at.key, node.z, tree.height, species.form.trunk_curve)
        } else {
            DVec3::ZERO
        };
        #[allow(clippy::cast_precision_loss)]
        let twist = (k as f64) * 2.399 + hash_signed(at.key + k as u64);
        out.foliage.push(Foliage {
            centre: (at.place)(bow + DVec3::new(0.0, 0.0, node.z - 0.32 * drop)),
            turn: up_the_stem(at.turn) * DQuat::from_rotation_y(twist),
            half: DVec3::new(
                (reach * 1.12).max(0.32),
                0.56 * drop,
                (reach * 1.12).max(0.32),
            ),
            mass: Mass::Tier,
            species: at.species,
        });
    }
}
