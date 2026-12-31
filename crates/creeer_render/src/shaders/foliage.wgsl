// Sunlit translucent botanical foliage shading and continuous 3D procedural tree bark shading
// (G3.1). Depends on `foliage_cutout.wgsl`, `surface.wgsl`, `parts.wgsl`, and `lighting.wgsl`.

/// Applies subtle per-tree natural hue & brightness variation driven by `flora/trees.ron`.
fn tree_tint(colour: vec3<f32>, inst_tone: f32, variation: f32) -> vec3<f32> {
    let shift = (inst_tone - 0.5) * 2.0 * variation;
    let warmth = vec3<f32>(1.0 + shift * 1.15, 1.0 + shift * 0.75, 1.0 - shift * 0.45);
    return max(colour * warmth, vec3<f32>(0.005));
}

/// Shaded botanical foliage card with crown-volume lighting, suppressed grazing sky glare,
/// and warm backlit chlorophyll translucency.
fn botanical_leaf_lit(
    world: vec3<f32>, normal: vec3<f32>, token: Token,
    card: vec4<f32>, cluster_tone: f32, inst_color: vec3<f32>,
    occlusion: vec3<f32>,
) -> vec3<f32> {
    var base = tree_tint(token.colour, inst_color.r, inst_color.b);
    base *= (0.86 + 0.28 * cluster_tone) * (0.86 + 0.28 * card.y);
    base *= 1.0 - 0.16 * card.w;
    let twig_col = vec3<f32>(0.075, 0.052, 0.030);
    base = mix(base, twig_col, card.z * 0.85);
    // Matte organic roughness (0.94) prevents bright blue sky-Fresnel glare on shaded leaves.
    let n = normalize(normal);
    let v = normalize(-world);
    let l = globals.sun_direction.xyz;
    let sun_vis = sun_visibility(world, n);
    let direct = direct_light(n, v, l, base, 0.0, 0.02, 0.94, globals.sun_color.rgb, sun_vis);
    let sky_amt = dot(n, globals.up.xyz) * 0.5 + 0.5;
    // Warm-green filtered canopy sky bounce instead of harsh chalky blue specular wash.
    let canopy_sky = mix(globals.sky_ambient.rgb, vec3<f32>(0.20, 0.30, 0.24), 0.55);
    let ambient = occlusion * mix(globals.ground_ambient.rgb, canopy_sky, sky_amt) * base;
    let back = pow(clamp(dot(v, -l), 0.0, 1.0), 3.0);
    let wrap = clamp((dot(n, l) + 0.42) / 1.42, 0.0, 1.0);
    let trans = (0.36 * back + 0.14 * wrap) * base * vec3<f32>(1.24, 1.28, 0.54)
        * globals.sun_color.rgb * mix(0.20, 1.0, sun_vis) * (1.0 - card.z) * occlusion;
    return direct + ambient + trans;
}

/// Seamless 3D procedural bark for continuous fluted trunks, surface roots, and curved boughs.
fn tree_bark_surface(
    token_id: u32, marks_token: f32, tone: f32, height: f32, inst_color: vec3<f32>, at: Place,
) -> Surface {
    let token = palette[token_id];
    let p = vec3<f32>(at.local.x, at.local.z, at.local.y);
    let pat = bark(p, at.footprint, inst_color.r);
    let marked = select(0.0, marks_at(p, at.footprint, inst_color.r), marks_token >= 0.0);
    var col = token.colour;
    if marks_token >= 0.0 {
        col = mix(col, palette[u32(marks_token + 0.5)].colour, marked);
    }
    let shift = (inst_color.r - 0.5) * 0.24;
    col *= (1.0 + shift) * (0.84 + 0.32 * tone) * pat;
    col *= 0.90 + 0.20 * local_fbm(at, 3.2, 2u);
    // Subtle dark earthy/mossy dampness right around the root collar where trunk meets soil.
    let collar = pow(1.0 - smoothstep(0.0, 0.30, height), 1.6);
    col = mix(col, col * vec3<f32>(0.52, 0.56, 0.44), collar * 0.55);
    return Surface(col, clamp(token.roughness, 0.65, 0.98), 0.0, 0.0);
}

struct CutoutPrepassOut {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) grain: vec2<f32>,
    @location(1) @interpolate(flat) tag: u32,
    @location(2) @interpolate(flat) seed: f32,
    @location(3) @interpolate(flat) fade: f32,
};

/// Depth-prepass vertex shader for cutout/dithered procedural trees (`@invariant` matches `vs_main`).
@vertex
fn vs_prepass_cutout(v: VertexIn, i: InstanceIn) -> CutoutPrepassOut {
    let local = v.position * i.scale;
    let world = rotate(i.rotation, local) + i.position_metal.xyz;
    var out: CutoutPrepassOut;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.grain = v.grain;
    out.tag = (v.detail >> 8u) & 0xffu;
    out.seed = f32(v.material >> 24u) / 255.0;
    out.fade = i.color.g;
    return out;
}

/// Depth-prepass fragment discard matching `shade_model` bit-for-bit so `Equal` scene pass and
/// GTAO agree on every leaf pixel and Bayer LOD cross-fade pixel.
@fragment
fn fs_prepass_cutout(in: CutoutPrepassOut) {
    let uv_fw = max(length(dpdx(in.grain)), length(dpdy(in.grain)));
    if lod_dither_discard(in.clip.xy, in.fade) {
        discard;
    }
    if in.tag >= GRAIN_LEAF_NEEDLE_SPRAY && in.tag <= GRAIN_LEAF_LOBED {
        if botanical_card(in.tag, in.grain, in.seed, uv_fw).x < 0.5 {
            discard;
        }
    }
}
