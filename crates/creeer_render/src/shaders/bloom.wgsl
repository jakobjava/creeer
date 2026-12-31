// Bloom (ADR-0169): the light a camera or an eye scatters about what is far brighter than what
// surrounds it. The filters are Bevy's (`bevy_post_process`'s bloom.wgsl, MIT or Apache-2.0: see
// CREDITS.md), after Jimenez, "Next Generation Post Processing in Call of Duty: Advanced
// Warfare" (SIGGRAPH 2014): each level half the last by 13 taps, then back up by a 3x3 tent.
// Ours is that only what is brighter than the display's white blooms (art-style.md §6a rule 8).

@group(1) @binding(0) var source: texture_2d<f32>;
@group(1) @binding(1) var smooth_sampler: sampler;
// x: automatic exposure (exposure.wgsl).
@group(1) @binding(2) var<storage, read> exposure: vec4<f32>;

struct Seen {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Seen {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return Seen(vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0), vec2<f32>(uv.x, 1.0 - uv.y));
}

// How bright (of the display's white) a thing starts to bloom at, and is wholly over it.
const FROM: f32 = 1.0;
const WHOLLY: f32 = 2.5;
// No brighter than this counts (a single wild pixel would flicker).
const MOST: f32 = 24.0;

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn tap(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(source, smooth_sampler, uv, 0.0).rgb;
}

/// The scene at `uv` as exposed, less what does not bloom.
fn bright(uv: vec2<f32>) -> vec3<f32> {
    let c = max(tap(uv), vec3<f32>(0.0)) * exposure.x * globals.params.x;
    let peak = max(c.r, max(c.g, c.b));
    let over = smoothstep(FROM, WHOLLY, peak);
    return c * over * (min(peak, MOST) / max(peak, 1e-4));
}

/// The weight that keeps one bright pixel from shimmering (Karis 2013).
fn karis(c: vec3<f32>) -> f32 {
    return 1.0 / (1.0 + luma(c) * 0.25);
}

/// The scene to the first level.
@fragment
fn fs_first(in: Seen) -> @location(0) vec4<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(source));
    let a = bright(in.uv + t * vec2<f32>(-2.0, 2.0));
    let b = bright(in.uv + t * vec2<f32>(0.0, 2.0));
    let c = bright(in.uv + t * vec2<f32>(2.0, 2.0));
    let d = bright(in.uv + t * vec2<f32>(-2.0, 0.0));
    let e = bright(in.uv);
    let f = bright(in.uv + t * vec2<f32>(2.0, 0.0));
    let g = bright(in.uv + t * vec2<f32>(-2.0, -2.0));
    let h = bright(in.uv + t * vec2<f32>(0.0, -2.0));
    let i = bright(in.uv + t * vec2<f32>(2.0, -2.0));
    let j = bright(in.uv + t * vec2<f32>(-1.0, 1.0));
    let k = bright(in.uv + t * vec2<f32>(1.0, 1.0));
    let l = bright(in.uv + t * vec2<f32>(-1.0, -1.0));
    let m = bright(in.uv + t * vec2<f32>(1.0, -1.0));
    // Five groups of four, each weighted by its own brightness.
    let g0 = (a + b + d + e) * 0.25;
    let g1 = (b + c + e + f) * 0.25;
    let g2 = (d + e + g + h) * 0.25;
    let g3 = (e + f + h + i) * 0.25;
    let g4 = (j + k + l + m) * 0.25;
    let sum = 0.125 * (g0 * karis(g0) + g1 * karis(g1) + g2 * karis(g2) + g3 * karis(g3))
        + 0.5 * g4 * karis(g4);
    return vec4<f32>(sum, 1.0);
}

/// A level to the next, half as large.
@fragment
fn fs_down(in: Seen) -> @location(0) vec4<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(source));
    var sum = 0.125 * tap(in.uv);
    for (var k = 0; k < 4; k++) {
        let s = vec2<f32>(f32((k & 1) * 2 - 1), f32((k >> 1) * 2 - 1));
        sum += 0.03125 * tap(in.uv + t * 2.0 * s);
        sum += 0.125 * tap(in.uv + t * s);
        let axis = select(vec2<f32>(0.0, s.x), vec2<f32>(s.x, 0.0), k >= 2);
        sum += 0.0625 * tap(in.uv + t * 2.0 * axis);
    }
    return vec4<f32>(sum, 1.0);
}

/// A level spread onto the one twice as large (added to it).
@fragment
fn fs_up(in: Seen) -> @location(0) vec4<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(source));
    var sum = 0.25 * tap(in.uv);
    for (var k = 0; k < 4; k++) {
        let s = vec2<f32>(f32((k & 1) * 2 - 1), f32((k >> 1) * 2 - 1));
        sum += 0.0625 * tap(in.uv + t * s);
        let axis = select(vec2<f32>(0.0, s.x), vec2<f32>(s.x, 0.0), k >= 2);
        sum += 0.125 * tap(in.uv + t * axis);
    }
    return vec4<f32>(sum, 1.0);
}
