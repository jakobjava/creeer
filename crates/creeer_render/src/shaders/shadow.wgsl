// Depth-only pass rendering instanced meshes into one sun shadow cascade, plus alpha-cutout
// shadows for botanical leaf-spray cards (dappled leafy forest shadows).

@group(1) @binding(0) var<uniform> cascade_view_proj: mat4x4<f32>;

@vertex
fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(6) material: u32,
    @location(2) rotation: vec4<f32>,
    @location(3) position_metal: vec4<f32>,
    @location(4) scale: vec3<f32>,
    @location(5) color: vec4<f32>,
) -> @builtin(position) vec4<f32> {
    let local = placed(position, normal, material, scale, color.b);
    let world = rotate(rotation, local) + position_metal.xyz;
    return cascade_view_proj * vec4<f32>(world, 1.0);
}

struct ShadowCutoutOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) grain: vec2<f32>,
    @location(1) @interpolate(flat) tag: u32,
    @location(2) @interpolate(flat) seed: f32,
    @location(3) @interpolate(flat) fade: f32,
};

@vertex
fn vs_cutout(
    @location(0) position: vec3<f32>,
    @location(6) material: u32,
    @location(8) detail: u32,
    @location(9) grain: vec2<f32>,
    @location(2) rotation: vec4<f32>,
    @location(3) position_metal: vec4<f32>,
    @location(4) scale: vec3<f32>,
    @location(5) color: vec4<f32>,
) -> ShadowCutoutOut {
    let local = position * scale;
    let world = rotate(rotation, local) + position_metal.xyz;
    var out: ShadowCutoutOut;
    out.clip = cascade_view_proj * vec4<f32>(world, 1.0);
    out.grain = grain;
    out.tag = (detail >> 8u) & 0xffu;
    out.seed = f32(material >> 24u) / 255.0;
    out.fade = color.g;
    return out;
}

@fragment
fn fs_cutout(in: ShadowCutoutOut) {
    let uv_fw = max(length(dpdx(in.grain)), length(dpdy(in.grain)));
    if shadow_lod_discard(in.fade) {
        discard;
    }
    if in.tag >= GRAIN_LEAF_NEEDLE_SPRAY && in.tag <= GRAIN_LEAF_LOBED {
        if botanical_card(in.tag, in.grain, in.seed, uv_fw).x < 0.5 {
            discard;
        }
    }
}
