//! What a surface is like (ADR-0003): colour, roughness, whether it is metal, how it glows.

use crate::scene::linear_to_srgb;

/// "PBR-lite" surface description (ADR-0003).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Base colour in sRGB (0–1).
    pub base_color: [f32; 3],
    /// 0 = mirror-smooth, 1 = fully matte.
    pub roughness: f32,
    /// 0 = dielectric, 1 = bare metal; below 0, so hot that it glows ([`Material::hot`]).
    pub metalness: f32,
    /// Emitted light multiplier (0: none).
    pub emission: f32,
    /// Years weathered outdoors (0: new).
    pub exposure: f32,
    /// Wear from use, 0 (none) to 1 (battered).
    pub wear: f32,
}

impl Material {
    pub const fn dielectric(base_color: [f32; 3], roughness: f32) -> Self {
        Self {
            base_color,
            roughness,
            metalness: 0.0,
            emission: 0.0,
            exposure: 0.0,
            wear: 0.0,
        }
    }

    pub const fn metal(base_color: [f32; 3], roughness: f32) -> Self {
        Self {
            metalness: 1.0,
            ..Self::dielectric(base_color, roughness)
        }
    }

    pub const fn emissive(base_color: [f32; 3], strength: f32) -> Self {
        Self {
            emission: strength,
            ..Self::dielectric(base_color, 1.0)
        }
    }

    /// This material at `kelvin`, from which it glows by itself with `emission`, over what it
    /// reflects; its token's surface, if it has one, stays. (To a whole kelvin: a fraction is a
    /// share, [`Self::smouldering`]. Celsius and back left 1241.9999 K of some, 1242 of others, and
    /// coals burned mottled or white by chance.)
    pub const fn hot(self, kelvin: f32, emission: f32) -> Self {
        Self {
            metalness: -kelvin.round(),
            emission,
            ..self
        }
    }

    /// This material with an ember at `kelvin` creeping over `share` of it (0–1; `mesh.wgsl`).
    pub fn smouldering(self, kelvin: f32, emission: f32, share: f32) -> Self {
        if share >= 1.0 {
            return self.hot(kelvin, emission);
        }
        // (The share is the fraction of the kelvins: 0 is all of it.)
        Self {
            metalness: -(kelvin.trunc() + share.clamp(0.01, 0.99)),
            ..self.hot(kelvin, emission)
        }
    }

    /// A part's tone (0–1), grain seed (0–1) and taper (`top / bottom`, 1 for none).
    pub fn part(tone: f32, seed: f32, taper: f32) -> Self {
        Self::dielectric(
            [tone, seed, taper].map(|x| linear_to_srgb(x.clamp(0.0, 1.0))),
            1.0,
        )
    }

    /// A tree's tone, Bayer LOD fade (1 solid, <1 fading) and variation amplitude.
    pub fn tree(tone: f32, fade: f32, variation: f32) -> Self {
        Self::dielectric(
            [tone, fade, variation].map(|x| linear_to_srgb(x.clamp(0.0, 1.0))),
            0.85,
        )
    }

    /// This material weathered `exposure` years with `wear` from use.
    pub const fn aged(self, exposure: f32, wear: f32) -> Self {
        Self {
            exposure,
            wear,
            ..self
        }
    }
}
