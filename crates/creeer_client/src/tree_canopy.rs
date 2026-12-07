//! Tree branching, forked sub-limbs, and layered natural foliage canopies (`tree_draw.rs`).

use crate::part_view::Made;
use crate::physics_sandbox::PhysicsSnapshot;
use crate::tree_draw::{Foliage, Mass, Placing, hash_signed, rod, stem_bow, up_the_stem};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::trees::species::Outline;
use creeer_sim::trees::{Part, Species, Tree};
use std::f64::consts::TAU;

fn tiered(species: &Species) -> bool {
    species.crown.outline == Outline::Cone
}

/// Draws primary branches, optional forked sub-branches (close-up), and rich layered foliage.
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

/// Mid/far-distance LOD crown (`masses` layers), adding 3 structural boughs at mid-range so
/// broadleaf/pine foliage never floats disconnected around a bare stick.
pub(crate) fn crown<F: Fn(DVec3) -> DVec3>(
    out: &mut PhysicsSnapshot,
    stem: &Tree,
    species: &Species,
    at: &Placing<F>,
    masses: usize,
) {
    let length = stem.height - stem.crown_base;
    let widest = species.crown.radius.0 + species.crown.radius.1 * stem.dbh;
    let up = up_the_stem(at.turn);
    let mut push = |z: f64, out_by: DVec3, half: DVec3, mass: Mass, twist: f64| {
        let bow = stem_bow(at.key, z, stem.height, species.form.trunk_curve);
        out.foliage.push(Foliage {
            centre: (at.place)(bow + DVec3::new(0.0, 0.0, z) + out_by),
            turn: up * DQuat::from_rotation_y(twist),
            half,
            mass,
            species: at.species,
        });
    };
    if masses <= 1 {
        let mid = stem.crown_base + 0.5 * length;
        let reach = if tiered(species) {
            widest * 1.08
        } else {
            0.88 * widest
        };
        let mass = if tiered(species) {
            Mass::Spire
        } else {
            Mass::Clump
        };
        push(
            mid,
            DVec3::ZERO,
            DVec3::new(reach, 0.52 * length, reach),
            mass,
            0.0,
        );
        return;
    }
    let tiers = tiered(species);
    let count = if tiers { masses } else { 2 * masses };
    #[allow(clippy::cast_precision_loss)]
    let n = count as f64;
    if !tiers {
        let mid = stem.crown_base + 0.5 * length;
        let size = 0.68 * widest;
        push(
            mid,
            DVec3::ZERO,
            DVec3::new(size, 0.45 * length, size),
            Mass::Clump,
            0.0,
        );
        let r_bough = (stem.radius(stem.crown_base) * 0.45).max(0.025);
        for k in 0..3 {
            #[allow(clippy::cast_precision_loss)]
            let a = (k as f64) * (TAU / 3.0) + hash_signed(at.key + k as u64);
            let (s, c) = det::sin_cos(a);
            let z0 = stem.crown_base + 0.15 * length + 0.12 * (k as f64) * length;
            let p0 = stem_bow(at.key, z0, stem.height, species.form.trunk_curve)
                + DVec3::new(0.0, 0.0, z0);
            let p1 = p0 + DVec3::new(c * widest * 0.62, s * widest * 0.62, 0.25 * length);
            rod(
                &mut out.things,
                at,
                (p0, p1),
                (r_bough, r_bough * 0.28),
                Made::Log(at.species),
                at.key * 512 + k as u64,
            );
        }
    }
    for k in 0..count {
        #[allow(clippy::cast_precision_loss)]
        let u = (k as f64 + 0.5) / n;
        let z = stem.crown_base + length * u;
        let reach = widest * species.crown.outline.reach((stem.height - z) / length);
        #[allow(clippy::cast_precision_loss)]
        let twist = (k as f64) * 2.4 + (at.key % 7) as f64;
        if tiers {
            let thick = 1.85 * length / n;
            let half = DVec3::new(
                (reach * 1.1).max(0.28),
                0.54 * thick,
                (reach * 1.1).max(0.28),
            );
            push(z - 0.18 * thick, DVec3::ZERO, half, Mass::Tier, twist);
        } else {
            let (s, c) = det::sin_cos(twist);
            let off = DVec3::new(c, s, 0.0) * (0.46 * reach);
            let size = (0.64 * reach).max(0.32);
            let half = DVec3::new(size, 0.82 * size.min(0.5 * length), size);
            push(z, off, half, Mass::Clump, twist);
        }
    }
}
