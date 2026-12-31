// Instanced meshes with "PBR-lite" shading (ADR-0003): GGX specular + Lambert diffuse from
// the sun with cascaded shadows, hemispheric sky/ground ambient. Positions are
// camera-relative (camera at origin). Two pipelines (G1.3c, ADR-0026): procedural meshes
// (vs_plain, fs_plain) take their instance's material; models (vs_main, fs_main) name palette
// tokens, carry their bake, and are drawn with surface.wgsl's full surface. Neither pays for
// what the other needs.

@group(1) @binding(0) var shadow_map: texture_depth_2d_array;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // Bits 0–15 the token, 16–23 baked occlusion, 24–31 edge wear.
    @location(6) material: u32,
    // Bits 0–7 the part's tone, 16–31 the height above the model's base.
    @location(8) detail: u32,
    // Grain coordinates (m).
    @location(9) grain: vec2<f32>,
};

struct InstanceIn {
    @location(2) rotation: vec4<f32>,
    // xyz: camera-relative position, w: metalness
    @location(3) position_metal: vec4<f32>,
    @location(4) scale: vec3<f32>,
    // Bits 0–7 roughness, 8–15 wear from use, 16–31 years weathered (a half float).
    @location(7) surface: u32,
    @location(5) color: vec4<f32>,
};

struct PlainOut {
    // Invariant: the prepass computes the same depth (`after_prepass_depth_state`).
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    // Centroid: a triangle thinner than a pixel (a bevel) is shaded within itself, not at
    // the pixel's centre with its normal extrapolated beyond the faces'.
    @location(1) @interpolate(perspective, centroid) normal: vec3<f32>,
    // Position in the mesh's own space (m, scaled), for its surface.
    @location(2) local: vec3<f32>,
    @location(3) @interpolate(flat) color: vec3<f32>,
    // x: metalness, y: roughness
    @location(4) @interpolate(flat) material: vec2<f32>,
    // Engineering overlay value (or a huge negative number for "none").
    @location(5) @interpolate(flat) heat: f32,
    // The token pattern its vertices name over its colour (a stone's), 0 for none.
    @location(6) @interpolate(flat) pattern: u32,
    @location(7) @interpolate(perspective, centroid) local_normal: vec3<f32>,
    @location(8) @interpolate(flat) rot: vec4<f32>,
};

struct ModelOut {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) @interpolate(perspective, centroid) normal: vec3<f32>,
    @location(2) local: vec3<f32>,
    @location(3) @interpolate(flat) color: vec3<f32>,
    @location(4) @interpolate(flat) material: vec2<f32>,
    @location(5) @interpolate(flat) heat: f32,
    @location(6) @interpolate(flat) token: u32,
    // x: baked occlusion, y: edge wear, z: the part's tone, w: height above the base (0–1).
    @location(7) masks: vec4<f32>,
    // The normal in the model's own space.
    @location(8) local_normal: vec3<f32>,
    @location(9) grain: vec2<f32>,
    // x: years weathered, y: wear from use.
    @location(10) @interpolate(flat) ageing: vec2<f32>,
    // A part's (G2.11, `parts.wgsl`): its grain, the axis it runs along, its seed, and the
    // token of its marks (−1 for none); its instance's size. Zero for a model.
    @location(11) @interpolate(flat) part: vec4<f32>,
    @location(12) @interpolate(flat) scale: vec3<f32>,
    @location(13) @interpolate(flat) rot: vec4<f32>,
};

/// An instance's metalness and roughness.
fn instance_material(i: InstanceIn) -> vec2<f32> {
    return vec2<f32>(i.position_metal.w, f32(i.surface & 0xffu) / 255.0);
}

@vertex
fn vs_plain(v: VertexIn, i: InstanceIn) -> PlainOut {
    let local = shaped(v.position, v.normal, v.material, i.scale);
    let world = rotate(i.rotation, local) + i.position_metal.xyz;
    var out: PlainOut;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    // Inverse-transpose for non-uniform scale: divide by scale, then rotate.
    out.normal = rotate(i.rotation, v.normal / i.scale);
    out.local = local;
    out.color = i.color.rgb;
    out.material = instance_material(i);
    out.heat = i.color.a;
    out.pattern = (v.detail >> 8u) & 0xffu;
    out.local_normal = normalize(v.normal / i.scale);
    out.rot = i.rotation;
    return out;
}

@vertex
fn vs_main(v: VertexIn, i: InstanceIn) -> ModelOut {
    // A part (G2.11) is a unit primitive: bevelled, tapered by its instance (`placed`).
    let part = is_part(v.material);
    var local = v.position * i.scale;
    var normal = v.normal / i.scale;
    if part {
        local = placed(v.position, v.normal, v.material, i.scale, i.color.b);
        normal = tapered(normal, i.scale, i.color.b);
    }
    let world = rotate(i.rotation, local) + i.position_metal.xyz;
    var out: ModelOut;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    out.normal = rotate(i.rotation, normal);
    out.local = local;
    out.color = i.color.rgb;
    out.material = instance_material(i);
    out.heat = i.color.a;
    out.token = v.material & 0xffffu;
    out.masks = vec4<f32>(
        f32((v.material >> 16u) & 0xffu) / 255.0,
        f32(v.material >> 24u) / 255.0,
        f32(v.detail & 0xffu) / 255.0,
        f32(v.detail >> 16u) / 65535.0,
    );
    // The instance-space normal `normal` above (tapered for a part, as `out.normal` is), so
    // the local normal the surface is patterned from matches the world normal's lean.
    out.local_normal = normalize(normal);
    out.grain = v.grain;
    out.ageing = vec2<f32>(unpack2x16float(i.surface).y, f32((i.surface >> 8u) & 0xffu) / 255.0);
    out.part = vec4<f32>(0.0);
    out.scale = i.scale;
    out.rot = i.rotation;
    // Procedural tree bark and botanical foliage cards (`foliage.wgsl`).
    let grain_tag = (v.detail >> 8u) & 0xffu;
    if !part && grain_tag >= GRAIN_LEAVES {
        out.part.x = f32(grain_tag);
        out.part.w = v.grain.x;
    }
    if part {
        // Open (the screen's occlusion grounds it) but in a narrow cut (`MeshVertex::shaded`),
        // worn on its rounded edges, its tone its instance's, its height above its lowest point.
        let grain = (v.detail >> 8u) & 0xffu;
        out.token = v.material & 0x7fffu;
        out.masks = vec4<f32>(
            out.masks.x, part_wear(v.normal, grain), i.color.r, part_height(local, i.rotation, i.scale),
        );
        out.part = vec4<f32>(f32(grain), f32(part_axis(grain, i.scale)), i.color.g, v.grain.x);
        if grain == GRAIN_END {
            // End grain unpacks its packed bytes (`MeshVertex::end_grain`): rings/m in
            // part.z, and (heart_r, sapwood, bark) in metres through masks.w/y/x — the
            // fragment reads them as pattern params and restores sane occlusion/wear/height.
            out.part = vec4<f32>(
                f32(grain), f32(part_axis(grain, i.scale)),
                40.0 + 8.0 * f32((v.detail >> 16u) & 0xffu), -1.0,
            );
            out.masks = vec4<f32>(
                f32((v.material >> 16u) & 0xffu) / 100.0,
                f32(v.detail & 0xffu) / 100.0,
                i.color.r,
                f32((v.detail >> 24u) & 0xffu) / 100.0,
            );
        }
    }
    return out;
}

// Geometric specular anti-aliasing (Kaplanyan et al. 2016; Tokuyoshi and Kaplanyan 2019, as
// Unity's HDRP and Filament use it): a pixel is a Gaussian of σ = ½ pixel, so the spread of
// normals within it is a quarter of their squared change across it, and widens the lobe
// (α² grows by twice that), up to a cap. Without it, a bevel thinner than a pixel sparkles.
const PIXEL_VARIANCE: f32 = 0.25;
const SPREAD_CAP: f32 = 0.04;

/// What a pixel's spread of normals adds to α² (α = roughness²).
fn normal_spread(normal: vec3<f32>) -> f32 {
    let n = normalize(normal);
    let du = dpdx(n);
    let dv = dpdy(n);
    return min(2.0 * PIXEL_VARIANCE * (dot(du, du) + dot(dv, dv)), SPREAD_CAP);
}

// Second radiation constant (m K), and the display's primaries' wavelengths (m).
const C2: f32 = 0.014388;
const PRIMARIES: vec3<f32> = vec3<f32>(611e-9, 549e-9, 465e-9);
// The least heat that is seen in the dark (K, Draper), and how far over it a glow is strongest.
const DRAPER: f32 = 798.0;

/// The light of its own a surface sends out whose instance's metalness slot is `slot` (−K if it
/// is hot: scene.rs), where its pattern's brightness is `pattern`: it glows more in its cracks,
/// less where ash lies on it. The strength is `physics_view::incandescent`'s. A slot between whole
/// kelvins is an ember creeping over that share of it: bright along its front, dull behind.
fn hot_light(slot: f32, pattern: f32, local: vec3<f32>) -> vec3<f32> {
    let kelvin = -slot;
    if kelvin <= DRAPER {
        return vec3<f32>(0.0);
    }
    let radiance = pow(PRIMARIES * 1e9 / 611.0, vec3<f32>(-5.0)) * exp(-C2 / (PRIMARIES * kelvin));
    let glow = clamp((kelvin - DRAPER) / 800.0, 0.0, 1.0);
    var through = clamp(1.9 - 0.9 * pattern, 0.2, 1.6);
    let share = fract(kelvin);
    if share > 0.0 {
        let late = 0.75 * noise(local * 38.0) + 0.25 * noise(local * 190.0);
        let since = 0.12 + 0.76 * share - late;
        through *= smoothstep(0.0, 0.015, since) * (0.35 + 2.4 * exp(-since * 14.0));
    }
    return radiance / radiance.r * (1.9 * glow * glow * sqrt(glow) * through);
}

@fragment
fn fs_plain(in: PlainOut) -> @location(0) vec4<f32> {
    // Derivatives first: they need uniform control flow.
    let footprint = max(length(dpdx(in.local)), length(dpdy(in.local)));
    let spread = normal_spread(in.normal);
    // Metalness from 2 up marks a light source emitting (w − 2) times its colour.
    if in.material.x >= 2.0 {
        return vec4<f32>(in.color * (in.material.x - 2.0), 1.0);
    }
    let at = Place(in.local, normalize(in.local_normal), vec2<f32>(0.0), footprint, vec2<f32>(0.0));
    let surface = plain_surface(in.color, in.material.y, max(in.material.x, 0.0), at, in.pattern);
    let bumped = surface_bump(in.normal, in.rot, at, in.pattern, false);
    let occlusion = ambient_occlusion(in.clip.xy, surface.colour, 1.0);
    let glow = hot_light(in.material.x, 1.0, in.local);
    return vec4<f32>(lit(in.world, bumped, spread, surface, in.heat, occlusion) + glow, 1.0);
}

/// Opaque model / solid tree wood fragment entry point: ZERO `discard` statements so hardware
/// Early-Z runs at full speed across all buildings, parts, props, and solid forest trunks.
@fragment
fn fs_opaque(in: ModelOut) -> @location(0) vec4<f32> {
    return shade_opaque(in);
}

/// Cutout & LOD cross-fade fragment entry point (botanical leaf cards + fading tree wood).
@fragment
fn fs_cutout(in: ModelOut) -> @location(0) vec4<f32> {
    let uv_fw = max(length(dpdx(in.grain)), length(dpdy(in.grain)));
    let tag = u32(in.part.x + 0.5);
    if tag >= GRAIN_LEAF_NEEDLE_SPRAY && tag <= GRAIN_TREE_BARK {
        if lod_dither_discard(in.clip.xy, in.color.g) {
            discard;
        }
    }
    if tag >= GRAIN_LEAF_NEEDLE_SPRAY && tag <= GRAIN_LEAF_LOBED {
        let card = botanical_card(tag, in.grain, in.masks.y, uv_fw);
        if card.x < 0.5 {
            discard;
        }
        let occlusion = ambient_occlusion(in.clip.xy, palette[in.token].colour, in.masks.x);
        return vec4<f32>(
            botanical_leaf_lit(
                in.world, in.normal, palette[in.token],
                card, in.masks.z, in.color, occlusion,
            ),
            1.0,
        );
    }
    return shade_opaque(in);
}

/// Shades any non-discarding model, part, or solid tree bark fragment.
fn shade_opaque(in: ModelOut) -> vec4<f32> {
    let footprint = max(length(dpdx(in.local)), length(dpdy(in.local)));
    let grain_footprint = max(abs(dpdx(in.grain)), abs(dpdy(in.grain)));
    let spread = normal_spread(in.normal);
    let tag = u32(in.part.x + 0.5);
    if in.material.x >= 2.0 {
        return vec4<f32>(in.color * (in.material.x - 2.0), 1.0);
    }
    let at = Place(in.local, normalize(in.local_normal), in.grain, footprint, grain_footprint);
    if tag == GRAIN_TREE_BARK {
        let bark_s = tree_bark_surface(in.token, in.part.w, in.masks.z, in.masks.w, in.color, at);
        let bumped = surface_bump(in.normal, in.rot, at, PATTERN_WOOD, true);
        let occlusion = ambient_occlusion(in.clip.xy, bark_s.colour, in.masks.x);
        return vec4<f32>(lit(in.world, bumped, spread, bark_s, in.heat, occlusion), 1.0);
    }
    if tag == GRAIN_LEAVES {
        let leaves = leaves_surface(palette[in.token], in.masks.z, at);
        let occlusion = ambient_occlusion(in.clip.xy, leaves.colour, in.masks.x);
        return vec4<f32>(lit(in.world, in.normal, spread, leaves, in.heat, occlusion), 1.0);
    }
    // A part's pattern from where it lies in its wood (`parts.wgsl`); a model's from its bake.
    var pattern = vec2<f32>(0.0);
    var marks = vec2<f32>(-1.0, 0.0);
    if in.part.x > 0.5 {
        // (heart_r, sapwood, bark) metres for end grain, packed through masks by the vertex shader.
        let end_params = vec3<f32>(in.masks.w, in.masks.y, in.masks.x);
        pattern = part_pattern(palette[in.token], in.part, in.scale, at, end_params);
        marks = vec2<f32>(in.part.w, pattern.y);
    } else {
        pattern.x = pattern_of(palette[in.token].pattern, at);
    }
    // End grain's masks carry its pattern metres, not occlusion/wear/height: restore sane ones.
    let is_end = tag == GRAIN_END;
    let occ_m = select(in.masks.x, 1.0, is_end);
    let surface = model_surface(
        in.token, in.color, occ_m, select(in.masks.y, 0.0, is_end), in.masks.z,
        select(in.masks.w, 0.5, is_end),
        in.ageing.x, in.ageing.y, at, pattern.x, marks,
    );
    let is_bark = tag == GRAIN_BARK;
    let bumped = surface_bump(in.normal, in.rot, at, palette[in.token].pattern, is_bark);
    let occlusion = ambient_occlusion(in.clip.xy, surface.colour, occ_m);
    let glow = hot_light(in.material.x, pattern.x, in.local);
    return vec4<f32>(lit(in.world, bumped, spread, surface, in.heat, occlusion) + glow, 1.0);
}

/// A model drawn two-sided (G1.3e: the engineer's garments are single shells): a back face
/// seen, the inside of a collar or a sleeve, is lit as a face turned to the eye (glTF's
/// `doubleSided`).
@fragment
fn fs_two_sided(in: ModelOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var turned = in;
    if !front {
        turned.normal = -in.normal;
        turned.local_normal = -in.local_normal;
    }
    return shade_opaque(turned);
}

/// `surface` at `world` lit by the sun (with its shadows) and the sky; `spread` (from
/// `normal_spread`) widens its highlights, `occlusion` (baked and on screen:
/// `ambient_occlusion`) shades the ambient light only. With the engineering overlay on, `heat`
/// replaces the material.
fn lit(
    world: vec3<f32>, normal: vec3<f32>, spread: f32, surface: Surface, heat: f32, occlusion: vec3<f32>,
) -> vec3<f32> {
    let n = normalize(normal);
    let v = normalize(-world);
    let l = globals.sun_direction.xyz;
    var base = surface.colour;
    var metal = surface.metalness;
    // Its own roughness r, widened by the pixel's spread of normals: α² + spread, α = r².
    let own = clamp(surface.roughness, 0.045, 1.0);
    var roughness = sqrt(sqrt(min(own * own * own * own + spread, 1.0)));
    // What surrounds the parts (trees, people: `scene::SURROUNDINGS`, the largest f32) is left as
    // it is under an overlay.
    if globals.heatmap.x > 0.5 && heat < 3.0e38 {
        if heat > -1.0e37 {
            // Overlay: the measured value replaces the material; keep a matte finish so
            // reflections cannot be mistaken for data.
            base = heatmap_color(heat);
            metal = 0.0;
            roughness = 0.8;
        } else {
            // Parts without data recede into a dim grey.
            base = vec3<f32>(dot(base, vec3<f32>(0.2126, 0.7152, 0.0722)) * 0.5);
            roughness = 0.9;
            metal = 0.0;
        }
    }
    var visibility = 0.0;
    let raw_ndl = dot(n, l);
    if raw_ndl > select(0.0, -0.24, surface.skin > 0.5) {
        visibility = sun_visibility(world, n);
    }
    // Skin reflects less than other non-metals (its index is 1.38: Weyrich et al. 2006) and
    // scatters warm subsurface light gently across the shadow terminator.
    let dielectric = select(DIELECTRIC_F0, SKIN_F0, surface.skin > 0.5);
    let sun = globals.sun_color.rgb;
    var direct = direct_light(n, v, l, base, metal, dielectric, roughness, sun, visibility);
    if surface.skin > 0.5 && visibility > 0.0 {
        let wrap = clamp((raw_ndl + 0.24) / 1.24, 0.0, 1.0);
        let band = wrap * (1.0 - smoothstep(0.0, 0.35, max(raw_ndl, 0.0)));
        direct += vec3<f32>(1.0, 0.42, 0.26) * base * (band * 0.16 * visibility) * sun / PI;
    }
    let ambient = occlusion * ambient_light(
        n, v, globals.up.xyz, base, metal, dielectric, roughness, globals.sky_ambient.rgb,
        globals.ground_ambient.rgb,
    );
    return direct + ambient;
}
