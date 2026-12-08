//! Primary curved boughs and forked secondary limbs for procedural trees (`tree_skeleton.rs`).

use crate::tree_mesh::{FoliageAnchor, Limb, Rng, TreeSpec, TubeNode};
use creeer_math::glam::Vec3;
use std::f32::consts::{PI, TAU};

/// Adds primary curved boughs along the live crown and forked secondary sub-limbs.
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_boughs(
    limbs: &mut Vec<Limb>,
    anchors: &mut Vec<FoliageAnchor>,
    spec: &TreeSpec,
    leaders: &[(Vec<Vec3>, f32)],
    (dbh, height, crown_base, widest, trunk_top_y): (f32, f32, f32, f32, f32),
    spine_at: &impl Fn(f32) -> Vec3,
    rng: &mut Rng,
) {
    let spacing = spec.branch_spacing.max(0.35);
    let mut z = crown_base + spacing * rng.range(0.15, 0.55);
    let mut turn = rng.unit() * TAU;
    let golden = 2.399_963_2_f32;
    while z < height - 0.35 * spacing {
        let u = ((height - z) / (height - crown_base).max(1.0)).clamp(0.0, 1.0);
        let reach = widest * spec.profile.reach(u).max(0.16);
        let n_lo = spec.branches_per_node.0.max(1);
        let n_hi = spec.branches_per_node.1.max(n_lo);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = n_lo + ((rng.unit() * f32::from(n_hi - n_lo + 1)) as u8).min(n_hi - n_lo);
        let stem_r = spec.radius_at(dbh, height, z).max(0.025);
        for k in 0..n {
            let az = if n == 1 {
                turn
            } else {
                turn + TAU * (f32::from(k) + rng.signed() * 0.25) / f32::from(n)
            };
            let polar = rng.range(spec.branch_angle_rad.0, spec.branch_angle_rad.1);
            let horiz = Vec3::new(az.cos(), 0.0, -az.sin());
            let side = Vec3::new(-horiz.z, 0.0, horiz.x);
            let start_dir = (horiz * polar.sin() + Vec3::Y * polar.cos()).normalize();
            let base = bough_base(z, az, trunk_top_y, height, leaders, spine_at);
            let b_len = (reach * rng.range(0.76, 1.16) / polar.sin().max(0.35)).clamp(0.45, 7.5);
            let b_r0 = (stem_r * rng.range(0.28, 0.44) / f32::from(n).sqrt()).clamp(0.014, 0.19);
            let lat_curve = rng.signed() * (0.14 + 0.22 * spec.gnarl);

            let mut bnodes = Vec::with_capacity(5);
            let mut bpts = Vec::with_capacity(5);
            for s in 0..5 {
                #[allow(clippy::cast_precision_loss)]
                let t = s as f32 / 4.0;
                let droop = -spec.branch_droop * (t * (1.15 - 0.55 * t)) * b_len;
                let lift = spec.tip_lift * (t * t * t) * b_len;
                let p = base
                    + start_dir * (b_len * t)
                    + Vec3::Y * (droop + lift)
                    + side * ((t * PI).sin() * lat_curve * b_len);
                let collar = if s == 0 { 1.32 } else { 1.0 };
                bnodes.push(TubeNode {
                    pos: p,
                    radius: (b_r0 * collar * (1.0 - 0.80 * t)).max(0.005),
                    flare: 0.0,
                    ao: 0.62 + 0.28 * t,
                    along: t * b_len,
                });
                bpts.push(p);
            }
            limbs.push(Limb {
                nodes: bnodes,
                order: 2,
                tone: rng.range(0.44, 0.58),
            });

            let bdir_tip = (bpts[4] - bpts[2]).normalize_or(start_dir);
            let mid_size = spec.leaf_card_size * (0.72 + 0.38 * (b_len / 3.2).clamp(0.4, 1.3));
            anchors.push(FoliageAnchor {
                pos: bpts[2].lerp(bpts[3], 0.5),
                dir: bdir_tip,
                size: mid_size * 0.92,
                seed: rng.unit(),
            });
            anchors.push(FoliageAnchor {
                pos: bpts[4],
                dir: bdir_tip,
                size: mid_size,
                seed: rng.unit(),
            });
            add_forks(
                limbs,
                anchors,
                spec,
                &bpts,
                (bdir_tip, side),
                (b_len, b_r0, mid_size, k),
                rng,
            );
        }
        turn += if n == 1 { golden } else { rng.range(0.6, 2.5) };
        z += spacing * rng.range(0.82, 1.22);
    }
}

fn bough_base(
    z: f32,
    az: f32,
    trunk_top_y: f32,
    height: f32,
    leaders: &[(Vec<Vec3>, f32)],
    spine_at: &impl Fn(f32) -> Vec3,
) -> Vec3 {
    if z <= trunk_top_y || leaders.is_empty() {
        return spine_at(z);
    }
    let li = leaders
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (a.1 - az).sin().abs().total_cmp(&(b.1 - az).sin().abs()))
        .map_or(0, |(i, _)| i);
    let lt = ((z - trunk_top_y) / (height - trunk_top_y).max(0.5)).clamp(0.0, 0.88);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let idx = (lt * 5.0) as usize;
    #[allow(clippy::cast_precision_loss)]
    let frac = lt * 5.0 - idx as f32;
    let pts = &leaders[li].0;
    pts[idx.min(4)].lerp(pts[(idx + 1).min(5)], frac)
}

#[allow(clippy::too_many_arguments)]
fn add_forks(
    limbs: &mut Vec<Limb>,
    anchors: &mut Vec<FoliageAnchor>,
    spec: &TreeSpec,
    bpts: &[Vec3],
    (bdir_tip, side): (Vec3, Vec3),
    (b_len, b_r0, mid_size, k): (f32, f32, f32, u8),
    rng: &mut Rng,
) {
    if spec.fork_spread <= 0.08 || b_len <= 0.95 {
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
            + side * (sgn * spec.fork_spread * rng.range(0.75, 1.25))
            + Vec3::Y * (0.14 + 0.22 * spec.tip_lift))
            .normalize();
        let f_len = b_len * rng.range(0.38, 0.58);
        let f_r0 = (b_r0 * 0.52).max(0.008);
        let f_mid = f_base + f_dir * (f_len * 0.52) - Vec3::Y * (spec.branch_droop * 0.16 * f_len);
        let f_tip = f_base + f_dir * f_len + Vec3::Y * (spec.tip_lift * 0.20 * f_len);
        limbs.push(Limb {
            nodes: vec![
                TubeNode {
                    pos: f_base,
                    radius: f_r0 * 1.15,
                    flare: 0.0,
                    ao: 0.70,
                    along: 0.0,
                },
                TubeNode {
                    pos: f_mid,
                    radius: f_r0 * 0.62,
                    flare: 0.0,
                    ao: 0.78,
                    along: f_len * 0.5,
                },
                TubeNode {
                    pos: f_tip,
                    radius: (f_r0 * 0.22).max(0.004),
                    flare: 0.0,
                    ao: 0.85,
                    along: f_len,
                },
            ],
            order: 3,
            tone: rng.range(0.46, 0.60),
        });
        anchors.push(FoliageAnchor {
            pos: f_mid.lerp(f_tip, 0.65),
            dir: (f_tip - f_base).normalize_or(f_dir),
            size: mid_size * 0.88,
            seed: rng.unit(),
        });
    }
}
