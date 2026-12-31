// Parts' surfaces (G2.11, ADR-0041): a wooden part's pattern as a solid texture, found from
// where a fragment lies in the wood (after Perlin 1985 and Peachey 1985): a stem's growth rings
// are cylinders about its pith, so a pole's side shows its fibres running along it, its cut
// ends the rings, and a sawn board the rings cut across where it was sawn from its log. Bark is
// furrowed along the stem. Every scale is in metres, so a part looks the same at any size, and
// detail finer than a pixel fades to its mean (`fbm`'s footprint), as the models' does.

// How a part's surface follows its wood (vertex.rs, `Grain`).
const GRAIN_ROUND: u32 = 1u;
const GRAIN_SAWN: u32 = 2u;
const GRAIN_BARK: u32 = 3u;
const GRAIN_SOLID: u32 = 4u;
const GRAIN_LEAVES: u32 = 5u;
const GRAIN_END: u32 = 11u;

// Bark's furrows: across the stem (per metre) and along it, and its plates' breaks.
const FURROWS: f32 = 28.0;
const FURROW_ALONG: f32 = 3.0;

/// `local` (m) as its section across axis `axis` (0: x, 1: y, 2: z) and its length along it:
/// (across, across, along).
fn in_wood(local: vec3<f32>, axis: u32) -> vec3<f32> {
    switch axis {
        case 0u: {
            return vec3<f32>(local.y, local.z, local.x);
        }
        case 2u: {
            return local;
        }
        default: {
            return vec3<f32>(local.x, local.z, local.y);
        }
    }
}

/// Where a sawn part's pith lies in its section (m, about its middle), by its `seed`: a board is
/// sawn beside the pith of a log wider than it is, a squared beam about it.
fn pith_of(seed: f32, section: vec2<f32>) -> vec2<f32> {
    let angle = seed * 6.2831853;
    let out = max(section.x, section.y) * (0.15 + 1.4 * fract(seed * 7.31));
    return vec2<f32>(cos(angle), sin(angle)) * out;
}

/// The Wood pattern's brightness at `p` (across, across, along; m) with the pith at `pith`: the
/// models' soft streaks and wandering grain lines, the lines here the rings' crests (`lines`
/// rings per metre, `wander_amt` in rings: an end face wants little wander, a split face's
/// long fibres more).
fn solid_wood(p: vec3<f32>, pith: vec2<f32>, footprint: f32, seed: f32, lines: f32, wander_amt: f32) -> f32 {
    let c = p.xy - pith;
    let shift = vec3<f32>(seed * 17.0, seed * 29.0, seed * 7.0);
    let streaks = fbm(vec3<f32>(c * 60.0, p.z * 8.0) + shift, 5u, footprint * 60.0);
    let wander = fbm(vec3<f32>(c * 12.0, p.z * 0.5) + shift + 1.7, 3u, footprint * 12.0)
        * wander_amt;
    let crest = sin((length(c) * lines + wander) * 6.2831853);
    let strength = fbm(vec3<f32>(c * 20.0, p.z) + shift + 3.1, 2u, footprint * 20.0) * 1.6;
    let seen = select(1.0 - smoothstep(0.25, 0.5, footprint * lines), 0.0, lines <= 0.0);
    let ring_lines = mix(0.07, smoothstep(0.75, 1.0, crest) * strength, seen);
    return 0.92 + 0.16 * streaks - 0.28 * ring_lines;
}

/// Real end grain (ADR-0046 addendum, one-tree-look) at `p` (across, across, along; m) for a
/// stem cut face: growth rings about the pith (`at.grain`, m) at `lines` rings per metre (one
/// over the species' ring width — a spruce's ~1.8 mm, an oak's ~1.6 mm), light earlywood with
/// a thin dark latewood band closing each year, darker heartwood inside `heart_r`, paler
/// sapwood out to `heart_r + sap_t`, and the bark ring at the edge. A split face (normal
/// across the grain) shows long grain instead: the same rings' cylinders sliced lengthways
/// (fibres along the stem), with the same heart/sap/bark zoning by radius. `end_params` is
/// (heart_r, sap_t, bark_t) in metres, unpacked by the vertex shader from the vertex bytes.
fn end_grain(p: vec3<f32>, at: Place, lines: f32, end_params: vec3<f32>, seed: f32) -> f32 {
    let heart_r = end_params.x;
    let sap_t = end_params.y;
    let bark_t = end_params.z;
    let c = p.xy - at.grain;
    let r = length(c);
    let heart = 1.0 - smoothstep(heart_r - 0.003, heart_r + 0.003, r);
    let bark_ring = smoothstep(heart_r + sap_t - bark_t, heart_r + sap_t - bark_t * 0.35, r);
    let zone = mix(1.06, 0.80, heart) * mix(1.0, 0.40, bark_ring);
    // End face: clean concentric years, barely wandering.
    let wander = fbm(vec3<f32>(p.xy * 7.0, p.z * 0.7) + seed * 13.0, 3u, at.footprint * 7.0) * 0.12;
    let fr = fract(r * lines + wander);
    let late = smoothstep(0.70, 0.88, fr) * (1.0 - smoothstep(0.90, 1.0, fr) * 0.4);
    var end_b = mix(1.05, 0.68, late);
    end_b *= 0.95 + 0.10 * fbm(vec3<f32>(p.xy * 110.0, p.z * 36.0) + seed * 7.0, 2u, at.footprint * 110.0);
    end_b *= zone;
    let seen = 1.0 - smoothstep(0.30, 0.60, at.footprint * lines);
    end_b = mix(0.98, end_b, seen);
    // Split face: long fibres along the grain, zoned the same way by radius.
    let long_b = solid_wood(p, at.grain, at.footprint, seed, lines, 2.5) * zone;
    let endness = smoothstep(0.45, 0.80, abs(at.normal.y));
    return mix(long_b, end_b, endness);
}

/// Bark's brightness at `p` (across, across, along; m): ridged vertical fissures + scaly plate
/// breaks in 5 footprint-gated 3D noise taps (down from 11), fading cleanly at distance.
fn bark(p: vec3<f32>, footprint: f32, seed: f32) -> f32 {
    let seen = 1.0 - smoothstep(0.25, 0.5, footprint * FURROWS);
    if seen <= 0.001 {
        return 0.84;
    }
    let shift = vec3<f32>(seed * 23.0, seed * 11.0, seed * 5.0);
    let n1 = fbm(vec3<f32>(p.xy * FURROWS, p.z * FURROW_ALONG) + shift, 3u, footprint * FURROWS);
    let n2 = fbm(
        vec3<f32>(p.xy * (FURROWS * 2.1), p.z * 8.5 + p.x * 6.0) + shift + 4.3,
        2u,
        footprint * (FURROWS * 2.1),
    );
    let primary = smoothstep(0.0, 0.26, abs(2.0 * n1 - 1.0));
    let plates = smoothstep(0.04, 0.34, abs(2.0 * n2 - 1.0));
    let ridge = 0.44 + 0.38 * primary + 0.18 * plates;
    return mix(0.84, ridge, seen);
}

/// How much of a birch's dark marks cover its bark at `p` (0–1): short dashes across the stem,
/// and larger dark patches; finer than a pixel, their share (a birch reads grey-white with
/// dark bands from afar, never as a white line).
fn marks_at(p: vec3<f32>, footprint: f32, seed: f32) -> f32 {
    let dashes = fbm(vec3<f32>(p.xy * 7.0, p.z * 45.0) + seed * 41.0, 3u, footprint * 45.0);
    let patches = fbm(vec3<f32>(p.xy * 3.0, p.z * 4.0) + seed * 13.0, 2u, footprint * 4.0);
    let seen = 1.0 - smoothstep(0.25, 0.5, footprint * 45.0);
    let marked = max(smoothstep(0.56, 0.62, dashes), smoothstep(0.62, 0.7, patches));
    return mix(max(0.28, smoothstep(0.62, 0.7, patches)), marked, seen);
}

/// A part's pattern and marks at `local`: `part` is its grain, axis, seed and marks token (as
/// `vs_main` gives it), `scale` its instance's size along its axes.
fn part_pattern(token: Token, part: vec4<f32>, scale: vec3<f32>, at: Place, end_params: vec3<f32>) -> vec2<f32> {
    let grain = u32(part.x);
    let axis = u32(part.y);
    let p = in_wood(at.local, axis);
    if token.pattern != PATTERN_WOOD {
        // (Brushed along the part, woven along and across it.)
        var along = at;
        along.grain = vec2<f32>(p.z, p.x + p.y);
        along.grain_footprint = vec2<f32>(at.footprint);
        return vec2<f32>(pattern_of(token.pattern, along), 0.0);
    }
    switch grain {
        case GRAIN_BARK: {
            let marked = select(0.0, marks_at(p, at.footprint, part.z), part.w >= 0.0);
            return vec2<f32>(bark(p, at.footprint, part.z), marked);
        }
        case GRAIN_END: {
            // part.z carries the ring frequency (rings/m), unpacked in the vertex shader.
            return vec2<f32>(end_grain(p, at, part.z, end_params, dot(at.grain, vec2<f32>(3.7, 9.1))), 0.0);
        }
        case GRAIN_SAWN: {
            let section = in_wood(scale, axis).xy;
            return vec2<f32>(solid_wood(p, pith_of(part.z, section), at.footprint, part.z, GRAIN_LINES, GRAIN_WANDER), 0.0);
        }
        default: {
            // A round part's end (a log cap) rings about its axis with little wander; its
            // side keeps the wandering long grain.
            let end_face = abs(at.normal.y) > 0.65;
            let wander = select(GRAIN_WANDER, 0.5, end_face);
            return vec2<f32>(solid_wood(p, vec2<f32>(0.0), at.footprint, part.z, GRAIN_LINES, wander), 0.0);
        }
    }
}

/// Foliage's surface (`creeer_render::foliage`): its token's colour in its lump's or tip's
/// `tone` (±18 %), mottled at 30 cm and dappled at a few centimetres, as leaves and needles
/// catch the light; its creases and underside darkened by its baked occlusion (`lit`). Leaves do
/// not weather, gather grime or wear at their edges: none of those layers is paid for.
fn leaves_surface(token: Token, tone: f32, at: Place) -> Surface {
    var colour = token.colour * (0.82 + 0.36 * tone);
    colour *= 0.85 + 0.3 * local_fbm(at, 3.5, 2u);
    colour *= 0.88 + 0.24 * local_fbm(at, 40.0, 1u);
    return Surface(colour, token.roughness, token.metalness, 0.0);
}

/// A part's edge wear from its unit normal `n` (0 on its faces, 1 on its rounded edges): a box's
/// edges and corners, a cylinder's rims.
fn part_wear(n: vec3<f32>, grain: u32) -> f32 {
    if grain == GRAIN_SOLID {
        return 0.0;
    }
    var flat = max(abs(n.y), length(n.xz));
    if grain == GRAIN_SAWN {
        flat = max(abs(n.x), max(abs(n.y), abs(n.z)));
    }
    return smoothstep(0.03, 0.25, 1.0 - flat);
}

/// How high `local` (an instance's, turned by `rotation`, of `scale`) is above the instance's
/// lowest point along the world's up, over the models' height range (0–1).
fn part_height(local: vec3<f32>, rotation: vec4<f32>, scale: vec3<f32>) -> f32 {
    let up = globals.up.xyz;
    let lowest = abs(dot(rotate(rotation, vec3<f32>(1.0, 0.0, 0.0)), up)) * scale.x
        + abs(dot(rotate(rotation, vec3<f32>(0.0, 1.0, 0.0)), up)) * scale.y
        + abs(dot(rotate(rotation, vec3<f32>(0.0, 0.0, 1.0)), up)) * scale.z;
    return clamp((dot(rotate(rotation, local), up) + 0.5 * lowest) / HEIGHT_RANGE, 0.0, 1.0);
}

/// The axis a part's grain runs along: a cylinder's Y, a box's longest side.
fn part_axis(grain: u32, scale: vec3<f32>) -> u32 {
    if grain != GRAIN_SAWN {
        return 1u;
    }
    if scale.x >= scale.y && scale.x >= scale.z {
        return 0u;
    }
    return select(2u, 1u, scale.y >= scale.z);
}

/// A tapered part's normal (in its instance's space, scaled: `n / scale`): its side leans back
/// as its radius shrinks along Y. `n.xz * scale.xz` recovers the unit normal's across
/// components, whose length is the across-slope the lean is proportional to: each side then
/// leans by its own slope, 0.5 * scale.z / scale.y on ±Z as 0.5 * scale.x / scale.y on ±X.
fn tapered(n: vec3<f32>, scale: vec3<f32>, taper: f32) -> vec3<f32> {
    let across = length(n.xz * scale.xz);
    let lean = across * 0.5 * (1.0 - taper) / max(scale.y, 1e-6);
    return vec3<f32>(n.x, n.y + lean, n.z);
}
