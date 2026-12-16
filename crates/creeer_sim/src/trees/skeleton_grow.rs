//! The generation half of the one skeleton (`skeleton.rs`): growing an archetype (formulas
//! ported from the renderer's old tree_skeleton/tree_boughs, in f64 tree frame).

use super::Species;
use super::skeleton::{
    AnchorData, BranchData, LobeData, Skeleton, TubeNodeData, band_dbh, band_of, flare_at,
    mean_flute_radius, radius_at, range, signed, variant_seed,
};
use crate::scatter::Rng;
use creeer_math::det;
use creeer_math::glam::DVec3;
use std::f64::consts::{PI, TAU};

pub fn grow(species: &Species, seed: u64, dbh: f64) -> Skeleton {
    let mut rng = Rng::new(seed);
    let form = &species.form;
    let band = band_of(species, dbh);
    #[allow(clippy::cast_precision_loss)]
    let maturity = (band as f64 * 0.5).clamp(0.0, 1.0);
    let height = species.height_at(dbh) * range(&mut rng, 0.94, 1.06);
    let crown_base = height * (1.0 - species.crown.ratio).clamp(0.15, 0.72);
    let widest =
        (species.crown.radius.0 + species.crown.radius.1 * dbh) * range(&mut rng, 0.90, 1.12);
    let flare_h = (form.flare_height * (0.75 + 0.45 * maturity)).clamp(0.55, 2.6);

    let lobe_count = usize::from(form.buttress_roots.min(8)) + usize::from(band >= 2);
    let base_phase = rng.unit() * TAU;
    let mut lobes = Vec::with_capacity(lobe_count);
    for k in 0..lobe_count {
        #[allow(clippy::cast_precision_loss)]
        let a =
            base_phase + TAU * (k as f64) / (lobe_count.max(1) as f64) + signed(&mut rng) * 0.34;
        lobes.push(LobeData {
            angle: a,
            strength: range(&mut rng, 0.72, 1.25) * (0.75 + 0.35 * maturity),
            width: range(&mut rng, 0.32, 0.52),
        });
    }

    let bow_ang = rng.unit() * TAU;
    let (bow_sin, bow_cos) = det::sin_cos(bow_ang);
    let bow_dir = DVec3::new(bow_cos, bow_sin, 0.0);
    let bow_perp = DVec3::new(-bow_sin, bow_cos, 0.0);
    let bow_amp = (form.trunk_curve * height * range(&mut rng, 0.65, 1.35)).min(0.65);
    let gnarl_amp = form.gnarl * (0.10 + 0.22 * maturity) * dbh * 2.2;
    let gnarl_phase = rng.unit() * TAU;
    let trunk_top_u = if form.crown_split < 0.94 {
        (form.crown_split + signed(&mut rng) * form.trunk_top_jitter)
            .clamp(form.trunk_top_min, form.trunk_top_max)
    } else {
        1.0
    };
    let trunk_top_z = height * trunk_top_u;
    let spine_at = |z: f64| -> DVec3 {
        let u = (z / height).clamp(0.0, 1.0);
        let bow = det::sin(u * PI) * bow_amp + u * u * bow_amp * 0.28;
        let wiggle = det::sin(u * TAU * 1.4 + gnarl_phase) * gnarl_amp * (u * (1.0 - 0.3 * u));
        DVec3::new(0.0, 0.0, z) + bow_dir * bow + bow_perp * wiggle
    };

    let mut branches = Vec::new();
    let mut anchors = Vec::new();
    let base_r = radius_at(species, dbh, height, 0.0).max(0.04);
    add_trunk(
        &mut branches,
        species,
        dbh,
        (height, crown_base, flare_h, trunk_top_z),
        &lobes,
        &spine_at,
    );
    add_surface_roots(
        &mut branches,
        species,
        &lobes,
        (dbh, base_r, flare_h, maturity),
        &mut rng,
    );
    let anchors_before_leaders = anchors.len();
    let leaders = add_leaders(
        &mut branches,
        &mut anchors,
        species,
        (dbh, height, widest, trunk_top_u, trunk_top_z),
        &spine_at,
        &mut rng,
    );
    let leader_anchors = if leaders.is_empty() {
        0
    } else {
        anchors.len() - anchors_before_leaders
    };
    add_dead_stubs(
        &mut branches,
        species,
        (dbh, height, crown_base, maturity, band),
        &spine_at,
        &mut rng,
    );
    let mut records = Vec::new();
    super::skeleton_crown::add_crown(
        &mut branches,
        &mut anchors,
        &mut records,
        species,
        &leaders,
        (dbh, height, crown_base, widest, trunk_top_z),
        &spine_at,
        &mut rng,
    );

    Skeleton {
        dbh,
        height,
        crown_base,
        flare_height: flare_h,
        crown_center: spine_at(crown_base + 0.52 * (height - crown_base)),
        crown_radius: widest,
        lobes,
        branches,
        anchors,
        records,
        leader_azimuths: leaders.iter().map(|(_, az)| *az).collect(),
        leader_anchors,
        spine: (0..=16usize)
            .map(|k| {
                #[allow(clippy::cast_precision_loss)]
                let z = height * (k as f64 / 16.0);
                spine_at(z)
            })
            .collect(),
    }
}

/// The archetype of `variant` (0..6): grown at the variant's seed and band diameter.
#[must_use]
pub fn variant(species: &Species, variant: u8) -> Skeleton {
    grow(
        species,
        variant_seed(&species.name, variant),
        band_dbh(species, usize::from(variant / 2)),
    )
}

#[allow(clippy::too_many_arguments)]
fn add_trunk(
    branches: &mut Vec<BranchData>,
    species: &Species,
    dbh: f64,
    (height, crown_base, flare_h, trunk_top_z): (f64, f64, f64, f64),
    lobes: &[LobeData],
    spine_at: &impl Fn(f64) -> DVec3,
) {
    let mut ys = vec![-0.45, -0.12, 0.04, 0.22 * flare_h, 0.52 * flare_h, flare_h];
    for k in 1..=9usize {
        #[allow(clippy::cast_precision_loss)]
        let y = flare_h + (trunk_top_z - flare_h).max(0.4) * (k as f64 / 9.0);
        if y > *ys.last().unwrap_or(&0.0) + 0.05 {
            ys.push(y);
        }
    }
    let nodes = ys
        .into_iter()
        .map(|y| {
            let r_base = radius_at(species, dbh, height, y.max(0.0)).max(0.012);
            let flare = flare_at(species, flare_h, y);
            let ao = if y < 0.25 {
                0.44
            } else if y < flare_h {
                0.44 + 0.50 * ((y - 0.25) / (flare_h - 0.25).max(0.1)).clamp(0.0, 1.0)
            } else {
                0.94 - 0.16 * ((y - crown_base).max(0.0) / (height - crown_base).max(1.0))
            };
            TubeNodeData {
                pos: spine_at(y),
                radius: r_base,
                flare,
                mean_radius: mean_flute_radius(species, r_base, flare, lobes),
                ao,
                along: y,
            }
        })
        .collect();
    branches.push(BranchData {
        nodes,
        order: 0,
        tone: 0.5,
    });
}

fn add_surface_roots(
    branches: &mut Vec<BranchData>,
    species: &Species,
    lobes: &[LobeData],
    (dbh, base_r, flare_h, maturity): (f64, f64, f64, f64),
    rng: &mut Rng,
) {
    if lobes.is_empty() || dbh < 0.22 {
        return;
    }
    for lobe in lobes {
        let (sz, cz) = det::sin_cos(lobe.angle);
        let dir = DVec3::new(cz, sz, 0.0);
        let side = DVec3::new(-sz, cz, 0.0);
        let wiggle = signed(rng) * 0.28;
        let reach =
            base_r * species.form.root_flare * range(rng, 1.45, 2.25) * lobe.strength.min(1.2);
        let r0 = base_r * range(rng, 0.32, 0.44) * lobe.strength.min(1.15);
        let h0 = (0.16 + 0.14 * maturity).min(flare_h * 0.28);
        let nodes = (0..5)
            .map(|k| {
                #[allow(clippy::cast_precision_loss)]
                let t = k as f64 / 4.0;
                let out = base_r * 0.35 + reach * det::pow(t, 0.88);
                let y = h0 * det::pow(1.0 - t, 1.5) - 0.36 * t * t;
                let lat = det::sin(t * PI) * wiggle * reach * 0.35;
                TubeNodeData {
                    pos: dir * out + side * lat + DVec3::new(0.0, 0.0, y),
                    radius: r0 * (1.0 - 0.72 * t).max(0.015),
                    flare: 0.0,
                    mean_radius: r0 * (1.0 - 0.72 * t).max(0.015),
                    ao: 0.38 + 0.18 * (1.0 - t),
                    along: t * reach,
                }
            })
            .collect();
        branches.push(BranchData {
            nodes,
            order: 1,
            tone: range(rng, 0.40, 0.55),
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn add_leaders(
    branches: &mut Vec<BranchData>,
    anchors: &mut Vec<AnchorData>,
    species: &Species,
    (dbh, height, widest, trunk_top_u, trunk_top_z): (f64, f64, f64, f64, f64),
    spine_at: &impl Fn(f64) -> DVec3,
    rng: &mut Rng,
) -> Vec<(Vec<DVec3>, f64)> {
    let mut leaders = Vec::new();
    if trunk_top_u >= 0.96 {
        for k in 0..3 {
            #[allow(clippy::cast_precision_loss)]
            let kf = k as f64;
            anchors.push(AnchorData {
                pos: spine_at(height * (0.90 + 0.045 * kf)),
                dir: DVec3::Z,
                size: species.form.leaf_card_size * (0.72 - 0.16 * kf),
                seed: rng.unit(),
            });
        }
        return leaders;
    }
    let split_pos = spine_at(trunk_top_z);
    let split_r = radius_at(species, dbh, height, trunk_top_z).max(0.035);
    // The pack's leader counts by girth band (band 0, band >= 1), encoding exactly
    // the old gnarl/band rule; equal counts draw the same RNG sequence below.
    let count = if band_of(species, dbh) >= 1 {
        species.form.leader_count.1
    } else {
        species.form.leader_count.0
    };
    let l_phase = rng.unit() * TAU;
    #[allow(clippy::cast_precision_loss)]
    let area_each = (split_r * split_r) / (count as f64);
    for li in 0..count {
        #[allow(clippy::cast_precision_loss)]
        let az = l_phase + TAU * (li as f64) / (count as f64) + signed(rng) * 0.38;
        let (sz, cz) = det::sin_cos(az);
        let spread = DVec3::new(cz, sz, 0.0);
        let side = DVec3::new(-sz, cz, 0.0);
        let l_rad0 = (area_each * range(rng, 0.85, 1.18)).sqrt().max(0.025);
        let l_h = (height - trunk_top_z) * range(rng, 0.88, 1.08);
        let l_reach = widest * range(rng, 0.32, 0.56);
        let lat_w = signed(rng) * 0.45 * species.form.gnarl;
        let mut nodes = Vec::with_capacity(6);
        let mut pts = Vec::with_capacity(6);
        for k in 0..6 {
            #[allow(clippy::cast_precision_loss)]
            let t = k as f64 / 5.0;
            let p = split_pos
                + DVec3::Z * (l_h * det::pow(t, 0.86))
                + spread * (l_reach * det::pow(t, 0.82))
                + side * (det::sin(t * PI) * lat_w * l_reach);
            nodes.push(TubeNodeData {
                pos: p,
                radius: l_rad0 * (1.0 - 0.86 * t).max(0.008),
                flare: 0.0,
                mean_radius: l_rad0 * (1.0 - 0.86 * t).max(0.008),
                ao: 0.72 + 0.16 * t,
                along: trunk_top_z + t * l_h,
            });
            pts.push(p);
        }
        for k in 2..6 {
            anchors.push(AnchorData {
                pos: pts[k],
                dir: (pts[k] - pts[k - 1]).normalize_or(DVec3::Z),
                size: species.form.leaf_card_size * range(rng, 0.85, 1.20),
                seed: rng.unit(),
            });
        }
        leaders.push((pts, az));
        branches.push(BranchData {
            nodes,
            order: 0,
            tone: range(rng, 0.45, 0.56),
        });
    }
    leaders
}

fn add_dead_stubs(
    branches: &mut Vec<BranchData>,
    species: &Species,
    (dbh, height, crown_base, maturity, band): (f64, f64, f64, f64, usize),
    spine_at: &impl Fn(f64) -> DVec3,
    rng: &mut Rng,
) {
    if species.form.crown_split < 0.95 || crown_base <= 2.2 {
        return;
    }
    for _ in 0..(3 + usize::from(band >= 1)) {
        let y = crown_base - range(rng, 0.45, (crown_base - 1.4).max(0.6));
        let az = rng.unit() * TAU;
        let (sz, cz) = det::sin_cos(az);
        let dir = DVec3::new(cz, sz, -range(rng, 0.2, 0.45)).normalize();
        let base = spine_at(y);
        let len = range(rng, 0.35, 0.85) * (0.7 + 0.5 * maturity);
        let r0 = (radius_at(species, dbh, height, y) * 0.16).clamp(0.012, 0.038);
        branches.push(BranchData {
            nodes: vec![
                TubeNodeData {
                    pos: base,
                    radius: r0 * 1.25,
                    flare: 0.0,
                    mean_radius: r0 * 1.25,
                    ao: 0.60,
                    along: 0.0,
                },
                TubeNodeData {
                    pos: base + dir * (len * 0.5),
                    radius: r0 * 0.72,
                    flare: 0.0,
                    mean_radius: r0 * 0.72,
                    ao: 0.70,
                    along: len * 0.5,
                },
                TubeNodeData {
                    pos: base + dir * len,
                    radius: r0 * 0.25,
                    flare: 0.0,
                    mean_radius: r0 * 0.25,
                    ao: 0.76,
                    along: len,
                },
            ],
            order: 3,
            tone: 0.34,
        });
    }
}
