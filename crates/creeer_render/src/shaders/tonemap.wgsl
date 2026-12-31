// HDR → display: exposure, Khronos PBR Neutral tonemapping, sRGB encoding (the swapchain is a
// non-sRGB format because egui requires one, so the encoding happens here).

@group(1) @binding(0) var hdr: texture_2d<f32>;
// x: automatic exposure (exposure.wgsl).
@group(1) @binding(1) var<storage, read> exposure: vec4<f32>;

// What blooms, spread and already exposed (bloom.wgsl), and how much of it is seen: the sum of
// its six levels, each a scattered share of the light.
@group(1) @binding(2) var spread: texture_2d<f32>;
@group(1) @binding(3) var spread_sampler: sampler;
const BLOOM: f32 = 0.05;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the screen: (-1,-1), (3,-1), (-1,3).
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// What the toe takes off (of the brightness): less than the 4 % of a non-metal's reflection, as
// most of what is seen in the shade is rough and reflects the ground as well as the sky.
const TOE: f32 = 0.02;

/// Khronos PBR Neutral (2024): keeps base colours faithful up to ~0.8, then rolls off
/// highlights smoothly towards white. Its toe (it takes off the 4 % every non-metal reflects)
/// is taken here from the brightness, not alike from each channel: that took nearly all the red
/// out of what is dim, and every grey thing in the shade was navy blue (ADR-0169).
fn pbr_neutral(input: vec3<f32>) -> vec3<f32> {
    let start_compression = 0.8 - 0.04;
    let desaturation = 0.15;
    let y = max(dot(input, vec3<f32>(0.2126, 0.7152, 0.0722)), 1e-6);
    let offset = select(TOE, y - y * y / (4.0 * TOE), y < 2.0 * TOE);
    var color = input * ((y - offset) / y);
    let peak = max(color.r, max(color.g, color.b));
    if peak < start_compression {
        return color;
    }
    let d = 1.0 - start_compression;
    let new_peak = 1.0 - d * d / (peak + d - start_compression);
    color = color * (new_peak / peak);
    let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
    return mix(color, vec3<f32>(new_peak), g);
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    // Automatic exposure times manual compensation (Lighting::exposure).
    let hdr_color = textureLoad(hdr, vec2<i32>(position.xy), 0).rgb * exposure.x * globals.params.x;
    let uv = position.xy / vec2<f32>(textureDimensions(hdr));
    let scattered = textureSampleLevel(spread, spread_sampler, uv, 0.0).rgb * BLOOM;
    let mapped = clamp(pbr_neutral(max(hdr_color + scattered, vec3<f32>(0.0))), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(linear_to_srgb(mapped), 1.0);
}
