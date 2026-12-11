//! The crown of the one skeleton (`skeleton.rs`, ARCHITECTURE.md §3): primary curved boughs
//! along the live crown and forked secondary branches, ported from the renderer's old
//! `tree_boughs` in `f64` tree frame (its formulas unchanged). Each bough also records the
//! straight branch the mass law carries (`BranchRecord`: node height, base, tip, base radius).

use super::Species;
use super::skeleton::{
    AnchorData, BranchData, BranchRecord, TubeNodeData, radius_at, range, signed,
};
use crate::scatter::Rng;
use creeer_math::det;
use creeer_math::glam::DVec3;
use std::f64::consts::{PI, TAU};

/// Adds primary boughs, their forks, anchors and mass records to the skeleton.
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_crown(
    branches: &mut Vec<BranchData>,
    anchors: &mut Vec<AnchorData>,
    records: &mut Vec<BranchRecord>,
    species: &Species,
    leaders: &[(Vec<DVec3>, f64)],
    (dbh, height, crown_base, widest, trunk_top_z): (f64, f64, f64, f64, f64),
    spine_at: &impl Fn(f64) -> DVec3,
    rng: &mut Rng,
) {
    let form = &species.form;
    let spacing = species.branching.spacing.max(0.35);
    let mut z = crown_base + spacing * range(rng, 0.15, 0.55);
    let mut turn = rng.unit() * TAU;
    const GOLDEN: f64 = 2.399_963_229_728_653;
    while z < height - 0.35 * spacing {
        let u = ((height - z) / (height - crown_base).max(1.0)).clamp(0.0, 1.0);
        let reach = widest * species.crown.outline.reach(u).max(0.16);
        let n_lo = species.branching.per_node.0.max(1);
        let n_hi = species.branching.per_node.1.max(n_lo);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = n_lo + ((rng.unit() * f64::from(n_hi - n_lo + 1)) as u8).min(n_hi - n_lo);
        // Leonardo's rule (the old sim law, now the skeleton's): the branches at a node share
        // the section the stem loses across it, weighted per branch.
        let (rb, ra) = (
            radius_at(species, dbh, height, z - 0.5 * spacing),
            radius_at(species, dbh, height, (z + 0.5 * spacing).min(height)),
        );
        let lost = (rb * rb - ra * ra).max(0.0);
        let weights: Vec<f64> = (0..n).map(|_| 0.7 + 0.6 * rng.unit()).collect();
        let wsum: f64 = weights.iter().sum();
        for k in 0..n {
            let az = if n == 1 {
                turn
            } else {
                #[allow(clippy::cast_precision_loss)]
                let kf = f64::from(k);
                turn + TAU * (kf + signed(rng) * 0.25) / f64::from(n)
            };
            let polar = range(
                rng,
                species.branching.angle.0.to_radians(),
                species.branching.angle.1.to_radians(),
            );
            let (sz, cz) = det::sin_cos(az);
            let horiz = DVec3::new(cz, sz, 0.0);
            let side = DVec3::new(-sz, cz, 0.0);
            let (sp, cp) = det::sin_cos(polar);
            let start_dir = (horiz * sp + DVec3::Z * cp).normalize();
            let base = bough_base(z, az, trunk_top_z, height, leaders, spine_at);
            let b_len = (reach * range(rng, 0.76, 1.16) / sp.max(0.35)).clamp(0.45, 7.5);
            let b_r0 = (lost * weights[usize::from(k)] / wsum.max(f64::MIN_POSITIVE)).sqrt();
            let lat_curve = signed(rng) * (0.14 + 0.22 * form.gnarl);

            let mut bnodes = Vec::with_capacity(5);
            let mut bpts = Vec::with_capacity(5);
            for s in 0..5 {
                #[allow(clippy::cast_precision_loss)]
                let t = s as f64 / 4.0;
                let droop = -form.branch_droop * (t * (1.15 - 0.55 * t)) * b_len;
                let lift = form.tip_lift * (t * t * t) * b_len;
                let p = base
                    + start_dir * (b_len * t)
                    + DVec3::Z * (droop + lift)
                    + side * (det::sin(t * PI) * lat_curve * b_len);
                let collar = if s == 0 { 1.32 } else { 1.0 };
                let r = (b_r0 * collar * (1.0 - 0.80 * t)).max(0.005);
                bnodes.push(TubeNodeData {
                    pos: p,
                    radius: r,
                    flare: 0.0,
                    mean_radius: r,
                    ao: 0.62 + 0.28 * t,
                    along: t * b_len,
                });
                bpts.push(p);
            }
            records.push(BranchRecord {
                node_z: z,
                base: bpts[0],
                tip: bpts[4],
                radius: b_r0,
            });
            branches.push(BranchData {
                nodes: bnodes,
                order: 2,
                tone: range(rng, 0.44, 0.58),
            });

            let bdir_tip = (bpts[4] - bpts[2]).normalize_or(start_dir);
            let mid_size = form.leaf_card_size * (0.72 + 0.38 * (b_len / 3.2).clamp(0.4, 1.3));
            anchors.push(AnchorData {
                pos: bpts[2].lerp(bpts[3], 0.5),
                dir: bdir_tip,
                size: mid_size * 0.92,
                seed: rng.unit(),
            });
            anchors.push(AnchorData {
                pos: bpts[4],
                dir: bdir_tip,
                size: mid_size,
                seed: rng.unit(),
            });
            add_forks(
                branches,
                anchors,
                species,
                &bpts,
                (bdir_tip, side),
                (b_len, b_r0, mid_size, k),
                rng,
            );
        }
        turn += if n == 1 { GOLDEN } else { range(rng, 0.6, 2.5) };
        z += spacing * range(rng, 0.82, 1.22);
    }
}

fn bough_base(
    z: f64,
    az: f64,
    trunk_top_z: f64,
    height: f64,
    leaders: &[(Vec<DVec3>, f64)],
    spine_at: &impl Fn(f64) -> DVec3,
) -> DVec3 {
    if z <= trunk_top_z || leaders.is_empty() {
        return spine_at(z);
    }
    // The azimuth-nearest leader by signed difference (wrapped to [-π, π]): |sin Δ|
    // would tie at Δ=0 and Δ=π, basing half the above-split boughs on the opposite
    // leader (leaders sit π apart ± jitter).
    let wrap = |x: f64| -> f64 {
        let (s, c) = det::sin_cos(x);
        det::atan2(s, c)
    };
    let li = leaders
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| wrap(a.1 - az).abs().total_cmp(&wrap(b.1 - az).abs()))
        .map_or(0, |(i, _)| i);
    let lt = ((z - trunk_top_z) / (height - trunk_top_z).max(0.5)).clamp(0.0, 0.88);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // lt in 0..=0.88
    let idx = (lt * 5.0) as usize;
    let frac = lt * 5.0 - idx as f64;
    let pts = &leaders[li].0;
    pts[idx.min(4)].lerp(pts[(idx + 1).min(5)], frac)
}

#[allow(clippy::too_many_arguments)]
fn add_forks(
    branches: &mut Vec<BranchData>,
    anchors: &mut Vec<AnchorData>,
    species: &Species,
    bpts: &[DVec3],
    (bdir_tip, side): (DVec3, DVec3),
    (b_len, b_r0, mid_size, k): (f64, f64, f64, u8),
    rng: &mut Rng,
) {
    let form = &species.form;
    if form.fork_spread <= 0.08 || b_len <= 0.95 {
        return;
    }
    let forks = if b_len > 2.2 { 2 } else { 1 };
    for fi in 0..forks {
        let sgn = if (fi + usize::from(k)).is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let f_base = bpts[if fi == 0 { 2 } else { 3 }];
        let f_dir = (bdir_tip * 0.72
            + side * (sgn * form.fork_spread * range(rng, 0.75, 1.25))
            + DVec3::Z * (0.14 + 0.22 * form.tip_lift))
            .normalize();
        let f_len = b_len * range(rng, 0.38, 0.58);
        let f_r0 = (b_r0 * 0.52).max(0.008);
        let f_mid = f_base + f_dir * (f_len * 0.52) - DVec3::Z * (form.branch_droop * 0.16 * f_len);
        let f_tip = f_base + f_dir * f_len + DVec3::Z * (form.tip_lift * 0.20 * f_len);
        branches.push(BranchData {
            nodes: vec![
                TubeNodeData {
                    pos: f_base,
                    radius: f_r0 * 1.15,
                    flare: 0.0,
                    mean_radius: f_r0 * 1.15,
                    ao: 0.70,
                    along: 0.0,
                },
                TubeNodeData {
                    pos: f_mid,
                    radius: f_r0 * 0.62,
                    flare: 0.0,
                    mean_radius: f_r0 * 0.62,
                    ao: 0.78,
                    along: f_len * 0.5,
                },
                TubeNodeData {
                    pos: f_tip,
                    radius: (f_r0 * 0.22).max(0.004),
                    flare: 0.0,
                    mean_radius: (f_r0 * 0.22).max(0.004),
                    ao: 0.85,
                    along: f_len,
                },
            ],
            order: 3,
            tone: range(rng, 0.46, 0.60),
        });
        anchors.push(AnchorData {
            pos: f_mid.lerp(f_tip, 0.65),
            dir: (f_tip - f_base).normalize_or(f_dir),
            size: mid_size * 0.88,
            seed: rng.unit(),
        });
    }
}
