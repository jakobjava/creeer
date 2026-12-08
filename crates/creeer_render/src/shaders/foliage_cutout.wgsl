// Shared pre-baked botanical foliage atlas lookup and screen-space LOD cross-fade (ADR-0046).
// Included in camera, depth prepass, and sun shadow shaders so depth, GTAO, shading, and
// dappled leaf shadows match bit-for-bit with a single hardware-filtered texture fetch.

const GRAIN_LEAF_NEEDLE_SPRAY: u32 = 6u;
const GRAIN_LEAF_NEEDLE_TUFT: u32 = 7u;
const GRAIN_LEAF_BROAD: u32 = 8u;
const GRAIN_LEAF_LOBED: u32 = 9u;
const GRAIN_TREE_BARK: u32 = 10u;

@group(2) @binding(3) var foliage_atlas: texture_2d_array<f32>;
@group(2) @binding(4) var foliage_sampler: sampler;

/// Interleaved Gradient Noise (Jimenez 2014) in [0, 1): high-frequency blue-noise-like
/// screen-space pattern eliminating checkerboard dots during LOD fades.
fn lod_noise(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(pixel), vec2<f32>(0.06711056, 0.00583715))));
}

/// Complementary screen-space dither LOD cross-fade test: returns true to discard.
/// `fade >= 0.995`: solid; `0.0..0.5`: fading OUT; `0.5..0.995`: fading IN.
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

/// Single mipmapped texture lookup into the pre-baked botanical leaf/needle spray atlas.
/// Uses explicit `textureSampleLevel` from `fw` so it stays valid after `discard` on all backends.
/// `uv` is in `[-1, 1] × [0, 1]`; returns `vec4(keep_0_or_1, leaf_tone, is_twig, vein)`.
fn botanical_card(kind: u32, uv: vec2<f32>, seed: f32, fw: f32) -> vec4<f32> {
    let layer = i32(clamp(kind - GRAIN_LEAF_NEEDLE_SPRAY, 0u, 3u));
    let flip = select(1.0, -1.0, seed >= 0.5);
    let tex_uv = vec2<f32>(uv.x * flip * 0.5 + 0.5, uv.y);
    let lod = clamp(log2(max(fw * 128.0, 1.0)), 0.0, 8.0);
    let s = textureSampleLevel(foliage_atlas, foliage_sampler, tex_uv, layer, lod);
    return vec4<f32>(select(0.0, 1.0, s.r >= 0.45), s.g, s.b, s.a);
}
