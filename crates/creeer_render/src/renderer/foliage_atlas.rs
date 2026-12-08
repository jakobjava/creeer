//! Pre-baked mipmapped botanical foliage card texture array (`256×256×4`, RGBA8, ADR-0046).
//!
//! Bakes the four procedural botanical spray patterns (`LeafNeedleSpray`, `LeafNeedleTuft`,
//! `LeafBroad`, `LeafLobed`) once at renderer startup with 2×2 supersampling and alpha-coverage-
//! preserving mipmaps (Castano 2013), replacing per-fragment transcendental leaf SDF loops in
//! all four sun shadow cascades, the depth prepass, and main shading with a single texture fetch.

use std::f32::consts::{PI, TAU};

const SIZE: u32 = 256;
const LAYERS: u32 = 4;
const MIPS: u32 = 9; // 256 -> 128 -> 64 -> 32 -> 16 -> 8 -> 4 -> 2 -> 1

/// Uploads the 4-layer mipmapped botanical foliage texture array and its linear sampler.
pub(crate) fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (wgpu::TextureView, wgpu::Sampler) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("foliage atlas"),
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: LAYERS,
        },
        mip_level_count: MIPS,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    for layer in 0..LAYERS {
        let mut mip = bake_layer(layer);
        let base_cov = coverage(&mip);
        write_mip(queue, &texture, layer, 0, SIZE, &mip);
        let mut dim = SIZE;
        for level in 1..MIPS {
            dim = (dim / 2).max(1);
            mip = downsample_preserving_coverage(&mip, dim, base_cov);
            write_mip(queue, &texture, layer, level, dim, &mip);
        }
    }

    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        label: Some("foliage atlas"),
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("foliage atlas"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    (view, sampler)
}

fn write_mip(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    layer: u32,
    level: u32,
    dim: u32,
    data: &[[f32; 4]],
) {
    let mut bytes = Vec::with_capacity(data.len() * 4);
    for px in data {
        for &c in px {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let b = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
            bytes.push(b);
        }
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: level,
            origin: wgpu::Origin3d {
                x: 0,
                y: 0,
                z: layer,
            },
            aspect: wgpu::TextureAspect::All,
        },
        &bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(dim * 4),
            rows_per_image: Some(dim),
        },
        wgpu::Extent3d {
            width: dim,
            height: dim,
            depth_or_array_layers: 1,
        },
    );
}

fn coverage(px: &[[f32; 4]]) -> f32 {
    let hit = px.iter().filter(|c| c[0] >= 0.5).count();
    #[allow(clippy::cast_precision_loss)]
    let cov = hit as f32 / px.len().max(1) as f32;
    cov
}

/// 2×2 box downsample with Castano (2013) binary-search alpha rescaling so canopy silhouette
/// density stays identical at every mip level instead of thinning out in the distance.
fn downsample_preserving_coverage(
    src: &[[f32; 4]],
    dst_dim: u32,
    target_cov: f32,
) -> Vec<[f32; 4]> {
    let src_dim = (dst_dim * 2) as usize;
    let d = dst_dim as usize;
    let mut out = vec![[0.0f32; 4]; d * d];
    for y in 0..d {
        for x in 0..d {
            let mut alpha = 0.0f32;
            let mut w_sum = 0.0f32;
            let mut attrs = [0.0f32; 3];
            for oy in 0..2 {
                for ox in 0..2 {
                    let s = src[(y * 2 + oy) * src_dim + (x * 2 + ox)];
                    alpha += s[0] * 0.25;
                    let w = s[0].max(1e-4);
                    w_sum += w;
                    attrs[0] += s[1] * w;
                    attrs[1] += s[2] * w;
                    attrs[2] += s[3] * w;
                }
            }
            out[y * d + x] = [alpha, attrs[0] / w_sum, attrs[1] / w_sum, attrs[2] / w_sum];
        }
    }
    if target_cov > 0.01 && d >= 4 {
        let (mut lo, mut hi) = (0.5f32, 3.0f32);
        for _ in 0..10 {
            let mid = 0.5 * (lo + hi);
            let hit = out.iter().filter(|c| c[0] * mid >= 0.5).count();
            #[allow(clippy::cast_precision_loss)]
            let cov = hit as f32 / out.len() as f32;
            if cov < target_cov {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let scale = 0.5 * (lo + hi);
        for c in &mut out {
            c[0] = (c[0] * scale).clamp(0.0, 1.0);
        }
    }
    out
}

/// Evaluates layer `layer` (`0 = NeedleSpray`, `1 = NeedleTuft`, `2 = Broad`, `3 = Lobed`) with
/// 2×2 supersampling; channels store `(alpha, leaf_tone, is_twig, vein)`.
fn bake_layer(layer: u32) -> Vec<[f32; 4]> {
    let n = SIZE as usize;
    let mut out = vec![[0.0f32; 4]; n * n];
    #[allow(clippy::cast_precision_loss)]
    let inv = 1.0 / SIZE as f32;
    let seed = 0.37f32;
    for y in 0..n {
        for x in 0..n {
            let mut acc_a = 0.0f32;
            let mut w_sum = 0.0f32;
            let mut acc = [0.0f32; 3];
            for sy in 0..2 {
                for sx in 0..2 {
                    #[allow(clippy::cast_precision_loss)]
                    let u = ((x as f32 + 0.25 + 0.5 * sx as f32) * inv) * 2.0 - 1.0;
                    #[allow(clippy::cast_precision_loss)]
                    let v = (y as f32 + 0.25 + 0.5 * sy as f32) * inv;
                    let res = eval_card(layer, [u, v], seed);
                    let a = smoothstep(0.014, -0.008, res[0]);
                    acc_a += a * 0.25;
                    let w = a.max(1e-4);
                    w_sum += w;
                    acc[0] += res[1] * w;
                    acc[1] += res[2] * w;
                    acc[2] += res[3] * w;
                }
            }
            out[y * n + x] = [acc_a, acc[0] / w_sum, acc[1] / w_sum, acc[2] / w_sum];
        }
    }
    out
}

fn leaf_hash(x: f32) -> f32 {
    ((x * 127.1 + 311.7).sin() * 43_758.547).fract().abs()
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn one_leaf(
    uv: [f32; 2],
    origin: [f32; 2],
    angle: f32,
    len: f32,
    half_w: f32,
    lobed: bool,
) -> [f32; 2] {
    let (dx, dy) = (uv[0] - origin[0], uv[1] - origin[1]);
    let (s, c) = angle.sin_cos();
    let along = dx * s + dy * c;
    let across = dx * c - dy * s;
    let t = along / len.max(1e-4);
    if !(-0.15..=1.15).contains(&t) {
        return [1.0, 0.0];
    }
    let tc = t.clamp(0.0, 1.0);
    let mut profile = (tc * PI).sin().max(0.0).powf(0.72) * (1.08 - 0.28 * tc);
    profile *= if lobed {
        0.68 + 0.36 * (tc * 15.2 - 0.55).sin()
    } else {
        0.94 + 0.07 * (tc * 22.0).sin()
    };
    let w = half_w * profile.max(0.0);
    let sdf = (-along).max(along - len).max(across.abs() - w);
    let vein = 1.0 - smoothstep(0.0, (half_w * 0.18).max(0.012), across.abs());
    [sdf, vein * (1.0 - tc * 0.5)]
}

fn conifer_shoot(
    uv: [f32; 2],
    origin: [f32; 2],
    angle: f32,
    len: f32,
    width: f32,
    seed: f32,
) -> [f32; 3] {
    let (dx, dy) = (uv[0] - origin[0], uv[1] - origin[1]);
    let (s, c) = angle.sin_cos();
    let along = dx * s + dy * c;
    let across = dx * c - dy * s;
    let t = along / len.max(1e-4);
    if !(-0.08..=1.12).contains(&t) {
        return [1.0, 0.5, 0.0];
    }
    let tc = t.clamp(0.0, 1.0);
    let twig_w = 0.022 * (1.0 - 0.55 * tc);
    let twig_d = (-along).max(along - len).max(across.abs() - twig_w);
    let needle_env = width * (0.28 + 0.78 * (tc * PI).sin()) * (1.05 - 0.35 * tc);
    let comb_pos = (along - across.abs() * 0.85) * 26.0 + seed * 17.0;
    let cell = comb_pos.floor();
    let f = ((comb_pos - cell) - 0.5).abs() * 2.0;
    let side = if across < 0.0 { 37.0 } else { 0.0 };
    let n_len = needle_env * (0.74 + 0.34 * leaf_hash(cell + seed * 91.0 + side));
    let tip_t = (across.abs() / n_len.max(1e-4)).clamp(0.0, 1.0);
    let needle_w = 0.68 + (0.24 - 0.68) * tip_t;
    let needle_d = (-along)
        .max(along - len * 1.04)
        .max((across.abs() - n_len).max((f - needle_w) * 0.032));
    [
        twig_d.min(needle_d),
        leaf_hash(cell * 1.37 + seed * 53.0),
        if twig_d < needle_d + 0.004 { 1.0 } else { 0.0 },
    ]
}

fn pine_tuft(uv: [f32; 2], center: [f32; 2], radius: f32, seed: f32) -> [f32; 2] {
    let (dx, dy) = (uv[0] - center[0], uv[1] - center[1]);
    let r = (dx * dx + dy * dy).sqrt();
    if r > radius * 1.25 {
        return [1.0, 0.5];
    }
    let ang = dy.atan2(dx) + seed * TAU;
    let sector = ang * 15.0 / TAU;
    let id = sector.floor();
    let f = ((sector - id) - 0.5).abs() * 2.0;
    let n_len = radius * (0.68 + 0.38 * leaf_hash(id * 2.3 + seed * 71.0));
    let rt = (r / n_len.max(1e-4)).clamp(0.0, 1.0);
    let needle_w = 0.76 + (0.22 - 0.76) * rt;
    let sdf = (r - radius * 0.22).min((r - n_len).max((f - needle_w) * (0.04 + 0.07 * rt)));
    [sdf, leaf_hash(id * 5.1 + seed * 19.0)]
}

fn eval_card(layer: u32, uv: [f32; 2], seed: f32) -> [f32; 4] {
    let (mut best_d, mut tone, mut is_twig, mut vein) = (1.0f32, 0.5f32, 0.0f32, 0.0f32);
    match layer {
        0 => {
            for s in [
                conifer_shoot(uv, [0.0, 0.04], 0.04 * (seed * TAU).sin(), 0.90, 0.44, seed),
                conifer_shoot(uv, [0.0, 0.22], 0.62 + 0.08 * seed, 0.68, 0.34, seed + 0.31),
                conifer_shoot(
                    uv,
                    [0.0, 0.30],
                    -0.60 - 0.08 * seed,
                    0.64,
                    0.33,
                    seed + 0.67,
                ),
            ] {
                if s[0] < best_d {
                    (best_d, tone, is_twig) = (s[0], s[1], s[2]);
                }
            }
        }
        1 => {
            let bend = 0.07 * (uv[1] * 5.0 + seed * TAU).sin();
            best_d = (-uv[1] + 0.02)
                .max(uv[1] - 0.72)
                .max((uv[0] - bend).abs() - 0.024);
            is_twig = 1.0;
            let centers = [
                [0.04, 0.74, 0.42],
                [-0.36, 0.52, 0.38],
                [0.38, 0.48, 0.37],
                [-0.10, 0.28, 0.33],
            ];
            for (k, c) in centers.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let fk = k as f32;
                let jx = (leaf_hash(fk * 3.1 + seed * 13.0) - 0.5) * 0.14;
                let jy = (leaf_hash(fk * 7.3 + seed * 29.0) - 0.5) * 0.10;
                let res = pine_tuft(uv, [c[0] + jx, c[1] + jy], c[2], seed + fk * 0.23);
                if res[0] < best_d {
                    (best_d, tone, is_twig) = (res[0], res[1], 0.0);
                }
            }
        }
        _ => {
            let lobed = layer == 3;
            let bend = 0.06 * (uv[1] * 5.2 + seed * TAU).sin();
            best_d = (-uv[1] + 0.02)
                .max(uv[1] - 0.90)
                .max((uv[0] - bend).abs() - 0.014 * (1.0 - 0.5 * uv[1]));
            is_twig = 1.0;
            let count = if lobed { 12usize } else { 16 };
            for k in 0..count {
                #[allow(clippy::cast_precision_loss)]
                let (fk, fc) = (k as f32, count as f32);
                let u = (fk + 0.5) / fc;
                let side = if k & 1 == 0 { 1.0f32 } else { -1.0 };
                let is_tip = k + 1 == count;
                let oy = if is_tip { 0.82 } else { 0.08 + 0.80 * u };
                let ox = if is_tip {
                    bend
                } else {
                    bend + side * (0.04 + 0.22 * (u * PI).sin())
                };
                let jitter = leaf_hash(fk * 4.7 + seed * 41.0) - 0.5;
                let ang = if is_tip {
                    0.18 * jitter
                } else {
                    side * (0.68 + 0.48 * (1.0 - u) + 0.34 * jitter)
                };
                let base_len = (if lobed { 0.31 } else { 0.24 }) * (0.76 + 0.34 * (u * PI).sin());
                let base_w = base_len * if lobed { 0.54 } else { 0.45 };
                let res = one_leaf(uv, [ox, oy], ang, base_len, base_w, lobed);
                if res[0] < best_d {
                    best_d = res[0];
                    tone = leaf_hash(fk * 9.3 + seed * 67.0);
                    is_twig = 0.0;
                    vein = res[1];
                }
            }
        }
    }
    [best_d, tone, is_twig, vein]
}
