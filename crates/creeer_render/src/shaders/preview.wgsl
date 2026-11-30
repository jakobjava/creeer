// Translucent placement preview shader (builder surface / 2-click span preview).
// Drawn after opaque geometry with reversed-Z depth test, no depth write, and alpha blending.

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(6) material: u32,
    @location(8) detail: u32,
    @location(9) grain: vec2<f32>,
};

struct InstanceIn {
    @location(2) rotation: vec4<f32>,
    @location(3) position_metal: vec4<f32>,
    @location(4) scale: vec3<f32>,
    @location(7) surface: u32,
    // rgb: linear tint, a: alpha
    @location(5) color: vec4<f32>,
};

struct PreviewOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
};

fn preview_rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

@vertex
fn vs_preview(v: VertexIn, i: InstanceIn) -> PreviewOut {
    let local = v.position * i.scale;
    let world = preview_rotate(i.rotation, local) + i.position_metal.xyz;
    var out: PreviewOut;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    out.normal = preview_rotate(i.rotation, v.normal / i.scale);
    out.color = i.color;
    return out;
}

@fragment
fn fs_preview(in: PreviewOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let v = normalize(-in.world);
    let ndl = max(dot(n, globals.sun_direction.xyz), 0.0);
    let rim = pow(1.0 - clamp(abs(dot(n, v)), 0.0, 1.0), 2.0);
    let shade = 0.55 + 0.45 * ndl + 0.55 * rim;
    let alpha = clamp(in.color.a + 0.25 * rim, 0.0, 0.92);
    return vec4<f32>(in.color.rgb * shade, alpha);
}
