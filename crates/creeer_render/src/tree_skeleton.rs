//! Procedural whole-tree skeleton builder (`tree_mesh.rs`):
//! organic trunk sweep & gnarl, fluted root-lobe layout, crawling surface roots, decurrent
//! multi-leader crown splitting, dead conifer stubs, and 3-level curved branching.

use crate::tree_mesh::{FoliageAnchor, Limb, Rng, RootLobe, TreeSkeleton, TreeSpec, TubeNode};
use creeer_math::glam::Vec3;
use std::f32::consts::{PI, TAU};

/// Builds the shared 3D skeleton from purely data-driven `spec` and deterministic `seed`.
pub(crate) fn build_skeleton(spec: &TreeSpec, dbh: f32, seed: u64, band: usize) -> TreeSkeleton {
    let mut rng = Rng::new(seed);
    let height = spec.height_at(dbh) * rng.range(0.94, 1.06);
    let crown_base = height * (1.0 - spec.crown_ratio).clamp(0.15, 0.72);
    let widest = (spec.crown_radius.0 + spec.crown_radius.1 * dbh) * rng.range(0.90, 1.12);
    #[allow(clippy::cast_precision_loss)]
    let maturity = (band as f32 * 0.5).clamp(0.0, 1.0);

    let lobe_count = usize::from(spec.buttress_roots.min(8)) + usize::from(band >= 2);
    let base_phase = rng.unit() * TAU;
    let mut lobes = Vec::with_capacity(lobe_count);
    for k in 0..lobe_count {
        #[allow(clippy::cast_precision_loss)]
        let a = base_phase + TAU * (k as f32) / (lobe_count.max(1) as f32) + rng.signed() * 0.34;
        lobes.push(RootLobe {
            angle: a,
            strength: rng.range(0.72, 1.25) * (0.75 + 0.35 * maturity),
            width: rng.range(0.32, 0.52),
        });
    }

    let bow_ang = rng.unit() * TAU;
    let bow_dir = Vec3::new(bow_ang.cos(), 0.0, -bow_ang.sin());
    let bow_perp = Vec3::new(-bow_dir.z, 0.0, bow_dir.x);
    let bow_amp = (spec.trunk_curve * height * rng.range(0.65, 1.35)).min(0.65);
    let gnarl_amp = spec.gnarl * (0.10 + 0.22 * maturity) * dbh * 2.2;
    let gnarl_phase = rng.unit() * TAU;
    let trunk_top_u = if spec.crown_split < 0.94 {
        (spec.crown_split + rng.signed() * 0.05).clamp(0.45, 0.88)
    } else {
        1.0
    };
    let trunk_top_y = height * trunk_top_u;

    let spine_at = |y: f32| -> Vec3 {
        let u = (y / height).clamp(0.0, 1.0);
        let bow = (u * PI).sin() * bow_amp + u * u * bow_amp * 0.28;
        let wiggle = (u * TAU * 1.4 + gnarl_phase).sin() * gnarl_amp * (u * (1.0 - 0.3 * u));
        Vec3::new(0.0, y, 0.0) + bow_dir * bow + bow_perp * wiggle
    };

    let mut limbs = Vec::new();
    let mut anchors = Vec::new();
    let base_r = spec.radius_at(dbh, height, 0.0).max(0.04);
    let flare_h = (spec.flare_height * (0.75 + 0.45 * maturity)).clamp(0.55, 2.6);

    add_trunk(
        &mut limbs,
        spec,
        (dbh, height, crown_base, flare_h, trunk_top_y),
        &spine_at,
    );
    add_surface_roots(
        &mut limbs,
        spec,
        &lobes,
        (dbh, base_r, flare_h, maturity),
        &mut rng,
    );
    let leaders = add_leaders(
        &mut limbs,
        &mut anchors,
        spec,
        (dbh, height, widest, trunk_top_u, trunk_top_y, band),
        &spine_at,
        &mut rng,
    );
    add_dead_stubs(
        &mut limbs,
        spec,
        (dbh, height, crown_base, maturity, band),
        &spine_at,
        &mut rng,
    );
    crate::tree_boughs::add_boughs(
        &mut limbs,
        &mut anchors,
        spec,
        &leaders,
        (dbh, height, crown_base, widest, trunk_top_y),
        &spine_at,
        &mut rng,
    );

    TreeSkeleton {
        ref_dbh: dbh,
        ref_height: height,
        crown_base,
        crown_center: spine_at(crown_base + 0.52 * (height - crown_base)),
        crown_radius: widest,
        lobes,
        limbs,
        anchors,
    }
}

fn add_trunk(
    limbs: &mut Vec<Limb>,
    spec: &TreeSpec,
    (dbh, height, crown_base, flare_h, trunk_top_y): (f32, f32, f32, f32, f32),
    spine_at: &impl Fn(f32) -> Vec3,
) {
    let mut ys = vec![-0.45, -0.12, 0.04, 0.22 * flare_h, 0.52 * flare_h, flare_h];
    for k in 1..=9usize {
        #[allow(clippy::cast_precision_loss)]
        let y = flare_h + (trunk_top_y - flare_h).max(0.4) * (k as f32 / 9.0);
        if y > *ys.last().unwrap_or(&0.0) + 0.05 {
            ys.push(y);
        }
    }
    let nodes = ys
        .into_iter()
        .map(|y| {
            let r_base = spec.radius_at(dbh, height, y.max(0.0)).max(0.012);
            let ft = (1.0 - (y.max(-0.1) / flare_h).clamp(0.0, 1.0)).powf(2.2);
            let flare = ft * (spec.root_flare - 1.0).max(0.0);
            let ao = if y < 0.25 {
                0.44
            } else if y < flare_h {
                0.44 + 0.50 * ((y - 0.25) / (flare_h - 0.25).max(0.1)).clamp(0.0, 1.0)
            } else {
                0.94 - 0.16 * ((y - crown_base).max(0.0) / (height - crown_base).max(1.0))
            };
            TubeNode {
                pos: spine_at(y),
                radius: r_base,
                flare,
                ao,
                along: y,
            }
        })
        .collect();
    limbs.push(Limb {
        nodes,
        order: 0,
        tone: 0.5,
    });
}

fn add_surface_roots(
    limbs: &mut Vec<Limb>,
    spec: &TreeSpec,
    lobes: &[RootLobe],
    (dbh, base_r, flare_h, maturity): (f32, f32, f32, f32),
    rng: &mut Rng,
) {
    if lobes.is_empty() || dbh < 0.22 {
        return;
    }
    for lobe in lobes {
        let dir = Vec3::new(lobe.angle.cos(), 0.0, -lobe.angle.sin());
        let side = Vec3::new(-dir.z, 0.0, dir.x);
        let wiggle = rng.signed() * 0.28;
        let reach = base_r * spec.root_flare * rng.range(1.45, 2.25) * lobe.strength.min(1.2);
        let r0 = base_r * rng.range(0.32, 0.44) * lobe.strength.min(1.15);
        let h0 = (0.16 + 0.14 * maturity).min(flare_h * 0.28);
        let nodes = (0..5)
            .map(|k| {
                #[allow(clippy::cast_precision_loss)]
                let t = k as f32 / 4.0;
                let out = base_r * 0.35 + reach * t.powf(0.88);
                let y = h0 * (1.0 - t).powf(1.5) - 0.36 * t * t;
                let lat = (t * PI).sin() * wiggle * reach * 0.35;
                TubeNode {
                    pos: dir * out + side * lat + Vec3::new(0.0, y, 0.0),
                    radius: r0 * (1.0 - 0.72 * t).max(0.015),
                    flare: 0.0,
                    ao: 0.38 + 0.18 * (1.0 - t),
                    along: t * reach,
                }
            })
            .collect();
        limbs.push(Limb {
            nodes,
            order: 1,
            tone: rng.range(0.40, 0.55),
        });
    }
}

fn add_leaders(
    limbs: &mut Vec<Limb>,
    anchors: &mut Vec<FoliageAnchor>,
    spec: &TreeSpec,
    (dbh, height, widest, trunk_top_u, trunk_top_y, band): (f32, f32, f32, f32, f32, usize),
    spine_at: &impl Fn(f32) -> Vec3,
    rng: &mut Rng,
) -> Vec<(Vec<Vec3>, f32)> {
    let mut leaders = Vec::new();
    if trunk_top_u >= 0.96 {
        for k in 0..3 {
            #[allow(clippy::cast_precision_loss)]
            let kf = k as f32;
            anchors.push(FoliageAnchor {
                pos: spine_at(height * (0.90 + 0.045 * kf)),
                dir: Vec3::Y,
                size: spec.leaf_card_size * (0.72 - 0.16 * kf),
                seed: rng.unit(),
            });
        }
        return leaders;
    }
    let split_pos = spine_at(trunk_top_y);
    let split_r = spec.radius_at(dbh, height, trunk_top_y).max(0.035);
    let count = if spec.gnarl > 0.5 || band >= 1 { 3 } else { 2 };
    let l_phase = rng.unit() * TAU;
    #[allow(clippy::cast_precision_loss)]
    let area_each = (split_r * split_r) / (count as f32);
    for li in 0..count {
        #[allow(clippy::cast_precision_loss)]
        let az = l_phase + TAU * (li as f32) / (count as f32) + rng.signed() * 0.38;
        let spread = Vec3::new(az.cos(), 0.0, -az.sin());
        let side = Vec3::new(-spread.z, 0.0, spread.x);
        let l_rad0 = (area_each * rng.range(0.85, 1.18)).sqrt().max(0.025);
        let l_h = (height - trunk_top_y) * rng.range(0.88, 1.08);
        let l_reach = widest * rng.range(0.32, 0.56);
        let lat_w = rng.signed() * 0.45 * spec.gnarl;
        let mut nodes = Vec::with_capacity(6);
        let mut pts = Vec::with_capacity(6);
        for k in 0..6 {
            #[allow(clippy::cast_precision_loss)]
            let t = k as f32 / 5.0;
            let p = split_pos
                + Vec3::new(0.0, l_h * t.powf(0.86), 0.0)
                + spread * (l_reach * t.powf(0.82))
                + side * ((t * PI).sin() * lat_w * l_reach);
            nodes.push(TubeNode {
                pos: p,
                radius: l_rad0 * (1.0 - 0.86 * t).max(0.008),
                flare: 0.0,
                ao: 0.72 + 0.16 * t,
                along: trunk_top_y + t * l_h,
            });
            pts.push(p);
        }
        for k in 2..6 {
            anchors.push(FoliageAnchor {
                pos: pts[k],
                dir: (pts[k] - pts[k - 1]).normalize_or(Vec3::Y),
                size: spec.leaf_card_size * rng.range(0.85, 1.20),
                seed: rng.unit(),
            });
        }
        leaders.push((pts, az));
        limbs.push(Limb {
            nodes,
            order: 0,
            tone: rng.range(0.45, 0.56),
        });
    }
    leaders
}

fn add_dead_stubs(
    limbs: &mut Vec<Limb>,
    spec: &TreeSpec,
    (dbh, height, crown_base, maturity, band): (f32, f32, f32, f32, usize),
    spine_at: &impl Fn(f32) -> Vec3,
    rng: &mut Rng,
) {
    if spec.crown_split < 0.95 || crown_base <= 2.2 {
        return;
    }
    for _ in 0..(3 + usize::from(band >= 1)) {
        let y = crown_base - rng.range(0.45, (crown_base - 1.4).max(0.6));
        let az = rng.unit() * TAU;
        let dir = Vec3::new(az.cos(), -rng.range(0.2, 0.45), -az.sin()).normalize();
        let base = spine_at(y);
        let len = rng.range(0.35, 0.85) * (0.7 + 0.5 * maturity);
        let r0 = (spec.radius_at(dbh, height, y) * 0.16).clamp(0.012, 0.038);
        limbs.push(Limb {
            nodes: vec![
                TubeNode {
                    pos: base,
                    radius: r0 * 1.25,
                    flare: 0.0,
                    ao: 0.60,
                    along: 0.0,
                },
                TubeNode {
                    pos: base + dir * (len * 0.5),
                    radius: r0 * 0.72,
                    flare: 0.0,
                    ao: 0.70,
                    along: len * 0.5,
                },
                TubeNode {
                    pos: base + dir * len,
                    radius: r0 * 0.25,
                    flare: 0.0,
                    ao: 0.76,
                    along: len,
                },
            ],
            order: 3,
            tone: 0.34,
        });
    }
}
