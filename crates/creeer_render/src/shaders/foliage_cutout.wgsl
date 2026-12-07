// Shared alpha-cutout botanical leaf/needle SDF and 4×4 complementary Bayer LOD cross-fade
// (G3.1). Included in camera, depth prepass, and sun shadow shaders so depth, GTAO, shading,
// and dappled leaf shadows match bit-for-bit with zero code duplication.

const GRAIN_LEAF_NEEDLE_SPRAY: u32 = 6u;
const GRAIN_LEAF_NEEDLE_TUFT: u32 = 7u;
const GRAIN_LEAF_BROAD: u32 = 8u;
const GRAIN_LEAF_LOBED: u32 = 9u;
const GRAIN_TREE_BARK: u32 = 10u;

/// Fast deterministic hash in [0, 1) from a scalar.
fn leaf_hash(x: f32) -> f32 {
    return fract(sin(x * 127.1 + 311.7) * 43758.5453);
}

/// Interleaved Gradient Noise (Jimenez 2014) in [0, 1): high-frequency blue-noise-like
/// screen-space pattern that eliminates coarse 4×4 Bayer checkerboard dots during LOD fades.
fn lod_noise(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(pixel), vec2<f32>(0.06711056, 0.00583715))));
}

/// Complementary screen-space dither LOD cross-fade test: returns true to discard.
/// `fade >= 0.995`: solid; `0.0..0.5`: fading OUT; `0.5..0.995`: fading IN (complementary mask).
fn lod_dither_discard(pixel: vec2<f32>, fade: f32) -> bool {
    if fade >= 0.995 {
        return false;
    }
    if fade <= 0.005 {
        return true;
    }
    let thresh = lod_noise(pixel);
    if fade < 0.5 {
        return thresh >= fade * 2.0;
    }
    let alpha = (fade - 0.5) * 2.0;
    return thresh < (1.0 - alpha);
}

/// Shadow-pass LOD selector: keeps strictly ONE LOD across any cross-fade band.
fn shadow_lod_discard(fade: f32) -> bool {
    if fade >= 0.995 {
        return false;
    }
    return fade < 0.25 || (fade >= 0.5 && fade < 0.75);
}

/// Evaluates one individual botanical leaf blade (`signed_dist < 0` inside, `vein_t`).
fn one_leaf(
    uv: vec2<f32>, origin: vec2<f32>, angle: f32, len: f32, half_w: f32, lobed: bool,
) -> vec2<f32> {
    let d = uv - origin;
    let c = cos(angle);
    let s = sin(angle);
    let along = d.x * s + d.y * c;
    let across = d.x * c - d.y * s;
    let t = along / max(len, 1e-4);
    if t < -0.15 || t > 1.15 {
        return vec2<f32>(1.0, 0.0);
    }
    let tc = clamp(t, 0.0, 1.0);
    var profile = pow(sin(tc * 3.14159265), 0.72) * (1.08 - 0.28 * tc);
    if lobed {
        profile *= 0.68 + 0.36 * sin(tc * 15.2 - 0.55);
    } else {
        profile *= 0.94 + 0.07 * sin(tc * 22.0);
    }
    let w = half_w * max(profile, 0.0);
    let sdf = max(max(-along, along - len), abs(across) - w);
    let vein = 1.0 - smoothstep(0.0, max(half_w * 0.18, 0.012), abs(across));
    return vec2<f32>(sdf, vein * (1.0 - tc * 0.5));
}

/// Evaluates one feathery conifer needle shoot (`sdf, needle_tone, is_twig`).
fn conifer_shoot(
    uv: vec2<f32>, origin: vec2<f32>, angle: f32, len: f32, width: f32, seed: f32,
) -> vec3<f32> {
    let d = uv - origin;
    let c = cos(angle);
    let s = sin(angle);
    let along = d.x * s + d.y * c;
    let across = d.x * c - d.y * s;
    let t = along / max(len, 1e-4);
    if t < -0.08 || t > 1.12 {
        return vec3<f32>(1.0, 0.5, 0.0);
    }
    let tc = clamp(t, 0.0, 1.0);
    let twig_w = 0.022 * (1.0 - 0.55 * tc);
    let twig_d = max(max(-along, along - len), abs(across) - twig_w);

    let needle_env = width * (0.28 + 0.78 * sin(tc * 3.14159265)) * (1.05 - 0.35 * tc);
    let skew = along - abs(across) * 0.85;
    let comb_pos = skew * 26.0 + seed * 17.0;
    let cell = floor(comb_pos);
    let f = abs(fract(comb_pos) - 0.5) * 2.0;
    let jitter = 0.74 + 0.34 * leaf_hash(cell + seed * 91.0 + select(0.0, 37.0, across < 0.0));
    let n_len = needle_env * jitter;
    let tip_t = clamp(abs(across) / max(n_len, 1e-4), 0.0, 1.0);
    let needle_w = mix(0.68, 0.24, tip_t);
    let needle_d = max(max(-along, along - len * 1.04), max(abs(across) - n_len, (f - needle_w) * 0.032));

    let sdf = min(twig_d, needle_d);
    let is_twig = select(0.0, 1.0, twig_d < needle_d + 0.004);
    return vec3<f32>(sdf, leaf_hash(cell * 1.37 + seed * 53.0), is_twig);
}

/// Evaluates one radiating pine needle tuft burst (`sdf, needle_tone`).
fn pine_tuft(uv: vec2<f32>, center: vec2<f32>, radius: f32, seed: f32) -> vec2<f32> {
    let d = uv - center;
    let r = length(d);
    if r > radius * 1.25 {
        return vec2<f32>(1.0, 0.5);
    }
    let ang = atan2(d.y, d.x) + seed * 6.2831853;
    let sector = ang * 15.0 / 6.2831853;
    let id = floor(sector);
    let f = abs(fract(sector) - 0.5) * 2.0;
    let n_len = radius * (0.68 + 0.38 * leaf_hash(id * 2.3 + seed * 71.0));
    let rt = clamp(r / max(n_len, 1e-4), 0.0, 1.0);
    let needle_w = mix(0.76, 0.22, rt);
    let sdf = min(r - radius * 0.22, max(r - n_len, (f - needle_w) * (0.04 + 0.07 * rt)));
    return vec2<f32>(sdf, leaf_hash(id * 5.1 + seed * 19.0));
}

/// Analytical botanical leaf/needle card SDF evaluation (`uv` in `[-1, 1] × [0, 1]`).
/// Returns `vec4(keep_0_or_1, leaf_tone, is_twig, vein)`.
fn botanical_card(kind: u32, uv: vec2<f32>, seed: f32, fw: f32) -> vec4<f32> {
    let pad = clamp(fw * 0.36, 0.0, 0.095);
    var best_d = 1.0;
    var tone = 0.5;
    var is_twig = 0.0;
    var vein = 0.0;

    if kind == GRAIN_LEAF_NEEDLE_SPRAY {
        let s0 = conifer_shoot(uv, vec2<f32>(0.0, 0.04), 0.04 * sin(seed * 6.28), 0.90, 0.44, seed);
        let s1 = conifer_shoot(uv, vec2<f32>(0.0, 0.22), 0.62 + 0.08 * seed, 0.68, 0.34, seed + 0.31);
        let s2 = conifer_shoot(uv, vec2<f32>(0.0, 0.30), -0.60 - 0.08 * seed, 0.64, 0.33, seed + 0.67);
        best_d = s0.x; tone = s0.y; is_twig = s0.z;
        if s1.x < best_d { best_d = s1.x; tone = s1.y; is_twig = s1.z; }
        if s2.x < best_d { best_d = s2.x; tone = s2.y; is_twig = s2.z; }
    } else if kind == GRAIN_LEAF_NEEDLE_TUFT {
        let bend = 0.07 * sin(uv.y * 5.0 + seed * 6.28);
        best_d = max(max(-uv.y + 0.02, uv.y - 0.72), abs(uv.x - bend) - 0.024);
        is_twig = 1.0;
        let centers = array<vec3<f32>, 4>(
            vec3<f32>( 0.04, 0.74, 0.42),
            vec3<f32>(-0.36, 0.52, 0.38),
            vec3<f32>( 0.38, 0.48, 0.37),
            vec3<f32>(-0.10, 0.28, 0.33),
        );
        for (var k = 0u; k < 4u; k++) {
            let c = centers[k];
            let jx = (leaf_hash(f32(k) * 3.1 + seed * 13.0) - 0.5) * 0.14;
            let jy = (leaf_hash(f32(k) * 7.3 + seed * 29.0) - 0.5) * 0.10;
            let res = pine_tuft(uv, vec2<f32>(c.x + jx, c.y + jy), c.z, seed + f32(k) * 0.23);
            if res.x < best_d {
                best_d = res.x;
                tone = res.y;
                is_twig = 0.0;
            }
        }
    } else {
        let lobed = kind == GRAIN_LEAF_LOBED;
        let bend = 0.06 * sin(uv.y * 5.2 + seed * 6.2831853);
        best_d = max(max(-uv.y + 0.02, uv.y - 0.90), abs(uv.x - bend) - 0.014 * (1.0 - 0.5 * uv.y));
        is_twig = 1.0;
        // Denser, finer botanical leaf sprays (16 delicate birch leaves or 12 lobed oak leaves).
        let count = select(16u, 12u, lobed);
        for (var k = 0u; k < count; k++) {
            let fk = f32(k);
            let u = (fk + 0.5) / f32(count);
            let side = select(-1.0, 1.0, (k & 1u) == 0u);
            let is_tip = k == count - 1u;
            let oy = select(0.08 + 0.80 * u, 0.82, is_tip);
            let ox = select(bend + side * (0.04 + 0.22 * sin(u * 3.14159)), bend, is_tip);
            let jitter = leaf_hash(fk * 4.7 + seed * 41.0) - 0.5;
            let ang = select(side * (0.68 + 0.48 * (1.0 - u) + 0.34 * jitter), 0.18 * jitter, is_tip);
            let base_len = select(0.24, 0.31, lobed) * (0.76 + 0.34 * sin(u * 3.14159));
            let base_w = base_len * select(0.45, 0.54, lobed);
            let res = one_leaf(uv, vec2<f32>(ox, oy), ang, base_len, base_w, lobed);
            if res.x < best_d {
                best_d = res.x;
                tone = leaf_hash(fk * 9.3 + seed * 67.0);
                is_twig = 0.0;
                vein = res.y;
            }
        }
    }

    return vec4<f32>(select(0.0, 1.0, best_d <= pad), tone, is_twig, vein);
}
