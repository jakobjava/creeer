// Procedural surfaces: grainy, weathered, used (G1.3c, ADR-0026, docs/art-style.md §6). The
// layers in order, as art/preview.py previews them in Blender: the part's tone, the token's
// pattern, mottling and fine grain, age, grime, rain streaks, edge chips. Noise is value noise
// from a small volume, filtered by its footprint on screen: an octave finer than a pixel fades
// to its mean.

// One palette token (renderer/palette.rs, `TokenRaw`).
struct Token {
    colour: vec3<f32>,
    roughness: f32,
    metalness: f32,
    // 1: each player has their own colour, the instance's.
    per_player: f32,
    wears_to: u32,
    ages_to: u32,
    pattern: u32,
    // The years ageing takes; 0: it does not age.
    weathers_in: f32,
    pad: vec2<u32>,
};
@group(2) @binding(0) var<storage, read> palette: array<Token>;

const PATTERN_WOOD: u32 = 1u;
const PATTERN_PAINT: u32 = 2u;
const PATTERN_METAL: u32 = 3u;
const PATTERN_STONE: u32 = 4u;
const PATTERN_FABRIC: u32 = 5u;
const PATTERN_LEATHER: u32 = 6u;
const PATTERN_HAIR: u32 = 8u;
const PATTERN_SKIN: u32 = 9u;
// A coarse-grained rock's (no palette token's: `parts::CRYSTALS`): stone with its crystals.
const PATTERN_CRYSTALS: u32 = 10u;
const PATTERN_CLAY: u32 = 11u;
const PATTERN_CHAR: u32 = 12u;
// Its crystals per metre: dark ones (mica, hornblende) and light ones (feldspar), a few in ten.
// Granite's are about 3 mm (`geology/rocks.ron`), finer than a pixel a step away at 1600 × 900:
// drawn as the clusters the eye makes of them, about a centimetre, seen within a few metres.
const CRYSTALS: f32 = 110.0;
// A rotation (about (1, 2, 3), 0.9 rad; its columns) the crystals' noise is turned by.
const CRYSTAL_TURN: mat3x3<f32> = mat3x3<f32>(
    vec3<f32>(0.6486, 0.6821, -0.3376),
    vec3<f32>(-0.5740, 0.7297, 0.3716),
    vec3<f32>(0.4998, -0.0472, 0.8649),
);
// Skin's reflectance at normal incidence: ((1.38 − 1) / (1.38 + 1))², its index measured by
// Weyrich et al. (2006) after Tuchin (2000).
const SKIN_F0: f32 = 0.0255;
// Heights are stored over this range (m; art/bake.py), the ground's splash reaches this high.
const HEIGHT_RANGE: f32 = 2.0;
const SPLASH: f32 = 0.35;
// Dirt gathers over about this many years outdoors (art-style.md §6b).
const GRIME_YEARS: f32 = 2.0;
// Grime's colour: dark earthy dirt (linear).
const GRIME: vec3<f32> = vec3<f32>(0.022, 0.018, 0.013);
// Wood: grain lines per metre across the grain, and how far (in lines) each wanders.
const GRAIN_LINES: f32 = 45.0;
const GRAIN_WANDER: f32 = 6.0;
// Hair: strands per metre across the way it lies, and how far (in strands) each wanders.
const HAIR_LINES: f32 = 600.0;
const HAIR_WANDER: f32 = 2.5;

// The noise volume (renderer/noise.rs): random values on a tiling lattice of NOISE_SIZE³.
@group(2) @binding(1) var noise_volume: texture_3d<f32>;
@group(2) @binding(2) var noise_sampler: sampler;
const NOISE_SIZE: f32 = 32.0;

/// Value noise in [0, 1], smooth (quintic) between lattice points: one linear fetch at the
/// fraction warped by the quintic (Quilez's improved texture interpolation).
fn noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return textureSampleLevel(noise_volume, noise_sampler, (i + u + 0.5) / NOISE_SIZE, 0.0).r;
}

/// Fractal noise of `octaves` octaves in [0, 1]. `footprint` is a pixel's size in `p`'s
/// units: an octave whose cells a pixel half covers fades to its mean, 0.5.
fn fbm(p: vec3<f32>, octaves: u32, footprint: f32) -> f32 {
    var sum = 0.0;
    var total = 0.0;
    var amplitude = 0.5;
    var q = p;
    var fp = footprint;
    for (var k = 0u; k < octaves; k++) {
        let seen = 1.0 - smoothstep(0.25, 0.5, fp);
        // Faded octaves are their mean without a fetch (and every finer one after them).
        var value = 0.5;
        if seen > 0.0 {
            value = mix(0.5, noise(q), seen);
        }
        sum += amplitude * value;
        total += amplitude;
        q = q * 2.03 + vec3<f32>(17.1, 31.7, 7.3);
        fp *= 2.03;
        amplitude *= 0.55;
    }
    return sum / total;
}

/// What a fragment knows about where it is, for the surface.
struct Place {
    // Position and normal in the model's own space (m, +Y up).
    local: vec3<f32>,
    normal: vec3<f32>,
    // Grain coordinates (m): along the part's grain, across it.
    grain: vec2<f32>,
    // A pixel's size: in the model's space (m), and in grain coordinates (u, v).
    footprint: f32,
    grain_footprint: vec2<f32>,
};

/// Noise over the grain coordinates, stretched by `s`.
fn grain_fbm(at: Place, s: vec2<f32>, seed: f32, octaves: u32) -> f32 {
    let p = vec3<f32>(at.grain * s, seed);
    return fbm(p, octaves, max(at.grain_footprint.x * s.x, at.grain_footprint.y * s.y));
}

/// Noise over the model's space at `scale` cells per metre.
fn local_fbm(at: Place, scale: f32, octaves: u32) -> f32 {
    return fbm(at.local * scale, octaves, at.footprint * scale);
}

/// Stone: soft clouds of a few centimetres, and its speckle.
fn stone_speckle(at: Place) -> f32 {
    return 1.0 + 0.4 * (local_fbm(at, 11.0, 3u) - 0.5)
        + 0.2 * (local_fbm(at, 40.0, 4u) + local_fbm(at, 220.0, 2u) - 1.0);
}

/// The pattern's brightness factor, about 1.
fn pattern_of(kind: u32, at: Place) -> f32 {
    switch kind {
        case PATTERN_WOOD: {
            // Soft streaks, about 1:8 along the grain, and thin dark grain lines: the crests
            // of a sine across the grain, displaced by slow noise along it.
            let streaks = grain_fbm(at, vec2<f32>(8.0, 60.0), 0.0, 5u);
            let wander = grain_fbm(at, vec2<f32>(0.5, 12.0), 1.7, 3u) * GRAIN_WANDER;
            let crest = sin((at.grain.y * GRAIN_LINES + wander) * 6.2831853);
            let strength = grain_fbm(at, vec2<f32>(1.0, 20.0), 3.1, 2u) * 1.6;
            // Lines finer than a pixel fade to their mean darkening (about 0.07).
            let seen = 1.0 - smoothstep(0.25, 0.5, at.grain_footprint.y * GRAIN_LINES);
            let lines = mix(0.07, smoothstep(0.75, 1.0, crest) * strength, seen);
            return 0.92 + 0.16 * streaks - 0.28 * lines;
        }
        case PATTERN_PAINT: {
            return 0.96 + 0.08 * local_fbm(at, 260.0, 2u);
        }
        case PATTERN_METAL: {
            return 0.93 + 0.14 * grain_fbm(at, vec2<f32>(4.0, 300.0), 5.3, 3u);
        }
        case PATTERN_STONE: {
            return stone_speckle(at);
        }
        case PATTERN_CLAY: {
            // Where hands pressed it and smoke stained it, and its grits.
            let pressed = local_fbm(at, 26.0, 3u) - 0.5;
            let seen = 1.0 - smoothstep(0.25, 0.5, at.footprint * 330.0);
            let grit = seen * smoothstep(0.74, 0.82, noise(at.local * 330.0));
            return 1.0 + 0.45 * pressed + 0.12 * (local_fbm(at, 240.0, 2u) - 0.5) - 0.22 * grit;
        }
        case PATTERN_CHAR: {
            // Plates about a centimetre across, the cracks between them the valleys of a noise.
            let crack = 1.0 - smoothstep(0.0, 0.16, abs(2.0 * local_fbm(at, 85.0, 2u) - 1.0));
            let ash = smoothstep(0.52, 0.72, local_fbm(at, 34.0, 3u));
            return (1.0 + 1.5 * ash + 0.5 * (local_fbm(at, 260.0, 2u) - 0.5)) * (1.0 - 0.6 * crack);
        }
        case PATTERN_CRYSTALS: {
            // The stone's speckle, and its crystals as spots of a few millimetres: seen within a
            // few metres, their mean (about the rock's own colour) beyond.
            let speckle = stone_speckle(at);
            let seen = 1.0 - smoothstep(0.25, 0.5, at.footprint * CRYSTALS);
            var spots = 1.0;
            if seen > 0.0 {
                // Two scales in turned frames: the noise lattice's axes do not show as square
                // spots (`art-style.md` pillar 9).
                let a = noise(CRYSTAL_TURN * at.local * CRYSTALS + vec3<f32>(3.1, 7.7, 1.3));
                let b = noise(at.local * (1.7 * CRYSTALS) * CRYSTAL_TURN + vec3<f32>(9.2, 0.4, 5.5));
                let n = 0.6 * a + 0.4 * b;
                let crystals = 1.0 - 0.45 * smoothstep(0.61, 0.66, n) + 0.15 * smoothstep(0.41, 0.36, n);
                spots = mix(1.0, crystals, seen);
            }
            return speckle * spots;
        }
        case PATTERN_FABRIC: {
            return 0.94 + 0.12 * grain_fbm(at, vec2<f32>(400.0, 400.0), 7.7, 1u);
        }
        case PATTERN_LEATHER: {
            let coarse = local_fbm(at, 110.0, 2u);
            let pebble = local_fbm(at, 380.0, 2u);
            return 0.85 + 0.14 * coarse + 0.16 * pebble;
        }
        case PATTERN_HAIR: {
            // Strands: the crests of a fine sine across the grain, each wandering along it;
            // darker and lighter hairs in long streaks. Finer than a pixel, they fade to their
            // mean.
            let wander = grain_fbm(at, vec2<f32>(3.0, 60.0), 9.1, 3u) * HAIR_WANDER;
            let strand = 0.5 + 0.5 * sin((at.grain.y * HAIR_LINES + wander) * 6.2831853);
            let shade = grain_fbm(at, vec2<f32>(6.0, 90.0), 4.4, 3u);
            let seen = 1.0 - smoothstep(0.25, 0.5, at.grain_footprint.y * HAIR_LINES);
            return 0.72 + 0.4 * mix(0.5, strand, seen) * (0.5 + shade);
        }
        default: {
            return 1.0;
        }
    }
}

/// A surface as lit: colour, roughness, metalness.
struct Surface {
    colour: vec3<f32>,
    roughness: f32,
    metalness: f32,
    // 1: skin, which reflects less than other non-metals (`SKIN_F0`).
    skin: f32,
};

/// The surface of a model's vertex of `token`, with its baked `occlusion`, `wear`, part `tone`
/// and `height`, on an object `exposure` years weathered with `used` wear from use; `accent` is
/// its instance's colour (a player's, for per-player tokens). `pattern` is its token's pattern's
/// brightness there (`pattern_of`, or a part's: `parts.wgsl`), `marks` a second token (its
/// index, −1 for none) and how much of it covers the first there.
fn model_surface(
    token_id: u32, accent: vec3<f32>, occlusion: f32, wear: f32, tone: f32, height: f32,
    exposure: f32, used: f32, at: Place, pattern: f32, marks: vec2<f32>,
) -> Surface {
    let token = palette[token_id];
    var colour = select(token.colour, accent, token.per_player > 0.5);
    if marks.x >= 0.0 {
        colour = mix(colour, palette[u32(marks.x)].colour, marks.y);
    }
    // 1-3: the part's tone (±18 %), its pattern, mottling (±15 %) and fine grain (±10 %).
    colour *= (0.82 + 0.36 * tone) * pattern;
    colour *= 0.85 + 0.30 * local_fbm(at, 3.5, 3u);
    colour *= 0.90 + 0.20 * local_fbm(at, 420.0, 1u);

    // 5 (first: ageing follows the dirt): the ground's splash up the sides, none on what faces
    // up, all over what faces down; dirt in creases; both gathering as the object ages.
    let object_age = clamp(exposure / GRIME_YEARS, 0.0, 1.0);
    let rise = height * HEIGHT_RANGE;
    var splash = pow(1.0 - smoothstep(0.0, SPLASH, rise), 1.5) * (1.0 - max(at.normal.y, 0.0));
    splash = max(splash, smoothstep(0.4, 0.6, -at.normal.y));
    var grime = max(splash, 1.0 - occlusion) * (local_fbm(at, 9.0, 4u) + 0.5);
    grime = clamp(grime * (0.1 + 0.9 * object_age), 0.0, 1.0);

    // 4: age, at the token's own rate; each part a little older or younger (its tone, ±0.3).
    // Wood greys all over and more in patches; metal rusts in patches, where dirt holds water.
    if token.weathers_in > 0.0 {
        let age = clamp(exposure / token.weathers_in + (tone - 0.5) * 0.6, 0.0, 1.0);
        let patches = local_fbm(at, 2.5, 5u) * 0.7 + grime * 0.5;
        let aged = smoothstep(-0.08, 0.08, patches - (1.25 - age));
        var amount = aged * 0.9;
        if token.pattern == PATTERN_WOOD {
            amount = max(age * 0.95, aged);
        }
        colour = mix(colour, palette[token.ages_to].colour * pattern, amount);
    }
    colour = mix(colour, GRIME, grime * 0.9);
    // A film of dirt over what is old, and rain streaks down the sides.
    let film_age = clamp(object_age + (tone - 0.5) * 0.6, 0.0, 1.0);
    colour *= 1.0 - 0.3 * film_age;
    let streak = smoothstep(0.5, 0.72, fbm(at.local * vec3<f32>(50.0, 1.5, 50.0), 3u, at.footprint * 50.0));
    colour *= 1.0 - streak * (1.0 - abs(at.normal.y)) * film_age * 0.3;

    // 6: wear along edges, in patches a few centimetres long (never a continuous line,
    // art-style.md §5), growing with age and use. It reveals the token beneath, with its own
    // finish (painted steel's bare metal, timber's cut wood). What is revealed weathers and
    // dirties too, lagging the surface: fresh on a new object, mostly its surface on an old one.
    let worn = clamp(max(object_age, used) * 1.2 + 0.1, 0.0, 1.0);
    let chips = smoothstep(0.58, 0.72, wear * local_fbm(at, 9.0, 3u)) * worn;
    let fresh = chips * (0.7 - 0.55 * film_age);
    let beneath = palette[token.wears_to];
    colour = mix(colour, beneath.colour * pattern, fresh);

    let micro_rough = clamp((1.0 - pattern) * 0.35, -0.09, 0.10);
    let leather_sheen = select(0.0, -0.07, token.pattern == PATTERN_LEATHER);
    let roughness = mix(
        token.roughness + grime * 0.15 + micro_rough + leather_sheen,
        beneath.roughness,
        fresh,
    );
    let skin = select(0.0, 1.0, token.pattern == PATTERN_SKIN);
    let metalness = mix(token.metalness, beneath.metalness, fresh);
    return Surface(colour, clamp(roughness, 0.0, 1.0), metalness, skin);
}

/// Procedural per-pixel micro-bump normal perturbation in local space, rotated into world space
/// via `rot` (3 trilinear 3D noise taps; zero 2x2 quad blockiness, fades cleanly with `footprint`).
fn surface_bump(
    n_world: vec3<f32>, rot: vec4<f32>, at: Place, pattern: u32, bark_like: bool,
) -> vec3<f32> {
    var freq = vec3<f32>(0.0);
    var strength = 0.0;
    if bark_like {
        freq = vec3<f32>(56.0, 14.0, 56.0);
        strength = 0.26;
    } else {
        switch pattern {
            case PATTERN_WOOD: {
                freq = vec3<f32>(68.0, 16.0, 68.0);
                strength = 0.13;
            }
            case PATTERN_LEATHER: {
                freq = vec3<f32>(280.0);
                strength = 0.17;
            }
            case PATTERN_FABRIC: {
                freq = vec3<f32>(320.0);
                strength = 0.11;
            }
            case PATTERN_STONE, PATTERN_CRYSTALS: {
                freq = vec3<f32>(95.0);
                strength = 0.22;
            }
            case PATTERN_CLAY: {
                freq = vec3<f32>(75.0);
                strength = 0.13;
            }
            case PATTERN_CHAR: {
                freq = vec3<f32>(120.0);
                strength = 0.3;
            }
            case PATTERN_METAL: {
                freq = vec3<f32>(220.0);
                strength = 0.06;
            }
            case PATTERN_SKIN: {
                freq = vec3<f32>(360.0);
                strength = 0.04;
            }
            default: {
                return n_world;
            }
        }
    }
    let max_f = max(freq.x, max(freq.y, freq.z));
    if at.footprint > 0.008 {
        return n_world;
    }
    let seen = 1.0 - smoothstep(0.20, 0.45, at.footprint * max_f);
    if seen <= 0.001 {
        return n_world;
    }
    let ln = normalize(at.normal);
    let up_ref = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(ln.y) > 0.9);
    let t1 = normalize(cross(up_ref, ln));
    let t2 = cross(ln, t1);
    let eps = max(0.35 / max_f, at.footprint * 0.5);
    let h0 = noise(at.local * freq);
    let h1 = noise((at.local + t1 * eps) * freq);
    let h2 = noise((at.local + t2 * eps) * freq);
    let scale = (strength * seen) / max(eps * max_f, 0.25);
    let delta_local = -(t1 * (h1 - h0) + t2 * (h2 - h0)) * scale;
    return normalize(normalize(n_world) + rotate(rot, delta_local));
}

/// A procedural mesh's surface: its instance's material with mottling and fine grain only (it
/// carries no bake), and the token pattern `pattern` its vertices name, if any (a stone's).
fn plain_surface(
    colour: vec3<f32>, roughness: f32, metalness: f32, at: Place, pattern: u32,
) -> Surface {
    var c = colour * (0.92 + 0.16 * local_fbm(at, 3.5, 3u));
    if pattern != 0u {
        c *= pattern_of(pattern, at);
    }
    c *= 0.95 + 0.10 * local_fbm(at, 420.0, 1u);
    return Surface(c, roughness, metalness, 0.0);
}
