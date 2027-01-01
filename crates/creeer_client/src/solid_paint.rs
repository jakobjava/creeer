//! How an editable solid is painted (`solid_meshes.rs` meshing, `solid_view.rs` paints):
//! the bark height law, the fallback colours, and the paint a cached solid mesh is built
//! from — including its species' growth data for end grain (ring width, sapwood, bark).

use creeer_render::Material;
use creeer_sim::trees::Species;
use creeer_sim::trees::spine;

/// Fallback bark and sapwood colours for solids with no species/palette token, as linear RGB
/// (what they are in the world): instances carry sRGB, so these go through
/// [`linear_srgb`] once — never twice (a double conversion was the old colour jump).
pub(crate) const BARK_LINEAR: [f32; 3] = [0.14, 0.10, 0.07];
pub(crate) const SAPWOOD_LINEAR: [f32; 3] = [0.46, 0.34, 0.21];
/// Fallback grey for a non-wood solid with no matter colour (linear RGB).
const STONE_LINEAR: [f32; 3] = [0.35, 0.35, 0.36];

/// An sRGB colour (`[u8; 3]`) as an instance's base colour: sRGB units, converted to linear
/// light once by the renderer (`scene.rs`), as every other `Material` colour is carried.
pub(crate) fn srgb_u8(rgb: [u8; 3]) -> [f32; 3] {
    rgb.map(|c| f32::from(c) / 255.0)
}

/// A linear-light colour as an instance's base colour (sRGB units for the renderer to convert
/// back): the one conversion a linear constant needs, applied exactly once.
pub(crate) fn linear_srgb(linear: [f32; 3]) -> [f32; 3] {
    linear.map(creeer_render::scene::linear_to_srgb)
}

/// How a bark vertex's baked occlusion and height (its collar darkening) follow its height
/// along the grain, in canonical metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum HeightMode {
    /// Occlusion 1 (open) and height 1 (no collar): a felled log or loose piece, as it was
    /// drawn as a part before it was promoted to a solid.
    Flat,
    /// A standing tree's lower trunk: the procedural trunk mesh's own laws
    /// (the skeleton trunk limb's occlusion by height over the root flare, and
    /// `tree_mesh`'s height = reference height / 2 m), evaluated at the reference-mesh height
    /// this tree's variant skeleton is scaled from (its jittered height included).
    Trunk {
        /// Instance height scale of the uncut tree (`height / reference height`, clamped as
        /// `tree_draw::draw_trees` clamps it).
        h_scale: f32,
        /// Root-flare height in reference metres (species form, by girth band).
        flare_h: f32,
        /// Crown base in reference metres.
        crown_base: f32,
        /// Reference height (m).
        ref_height: f32,
    },
}

/// The [`HeightMode::Trunk`] of a standing tree, from its archetype skeleton itself (the
/// variant it draws, its jittered reference height, flare height and crown base) and the
/// height scale its uncut mesh is drawn at (`tree_draw::draw_trees`, clamped `0.70..=1.45`):
/// the promoted stem's baked occlusion is the trunk mesh's, evaluated on the same skeleton.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub(crate) fn trunk_height_mode(species: &Species, dbh: f64, seed: u64) -> HeightMode {
    let variant = spine::variant_of(species, dbh, seed);
    let skel = creeer_sim::trees::skeleton::variant(species, variant);
    let h_scale = (species.height_at(dbh) / skel.height.max(1.0)).clamp(0.70, 1.45) as f32;
    HeightMode::Trunk {
        h_scale,
        flare_h: skel.flare_height as f32,
        crown_base: skel.crown_base as f32,
        ref_height: skel.height as f32,
    }
}

/// A bark vertex `canonical_y` metres along the grain (canonical frame: grain is +Y): its
/// baked occlusion (1 open) and its height over the base (0..=1, the tree-bark collar's
/// input), as the uncut trunk mesh bakes them (`tree_mesh::sweep_tube`).
pub(crate) fn ao_height(mode: HeightMode, canonical_y: f32) -> (f32, f32) {
    match mode {
        HeightMode::Flat => (1.0, 1.0),
        HeightMode::Trunk {
            h_scale,
            flare_h,
            crown_base,
            ref_height,
        } => {
            // Reference-mesh height: the uncut mesh's vertex at this world height.
            let y = (canonical_y / h_scale.max(1e-4)).max(0.0);
            let occlusion = if y < 0.25 {
                0.44
            } else if y < flare_h {
                let u = ((y - 0.25) / (flare_h - 0.25).max(0.1)).clamp(0.0, 1.0);
                0.44 + 0.50 * u
            } else {
                0.94 - 0.16 * ((y - crown_base).max(0.0) / (ref_height - crown_base).max(1.0))
            };
            (occlusion.clamp(0.25, 1.0), (y / 2.0).clamp(0.0, 1.0))
        }
    }
}

/// How everything about one solid is painted: its bark and cut tokens, the materials its
/// three meshes are instanced with, and their overlay heats. Built by `solid_view` from the
/// species (standing tree or felled log) or the matter colour (anything else); compared
/// whole against the cached paint, so a mesh rebuilds exactly when its look would change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SolidPaint {
    /// What its faces are drawn in, if it is no wood.
    pub face: Option<crate::solid_face::Face>,
    /// Palette token of the bark faces (`None`: drawn plain, in `bark_material`).
    pub bark_token: Option<u16>,
    /// A second token drawn over the bark in patches (a birch's marks), if the species has one.
    pub marks_token: Option<u16>,
    /// Bark vertices' tone (bits of `MeshVertex::tree_bark`): the trunk limb's own tone
    /// (`0.5`, `tree_skeleton::add_trunk`) for a standing tree, the log rod's part tone for a
    /// promoted felled log.
    pub bark_tone: f32,
    /// Bark occlusion/height law along the grain.
    pub height: HeightMode,
    /// Token of the cut faces as round grain (`None`: drawn plain, in `cut_material`).
    pub cut_token: Option<u16>,
    /// The species' growth for end grain (m): one year's ring width, the sapwood band's
    /// thickness and the bark's thickness (`Species::growth`; a spruce-like default when
    /// the solid has no species). Stem cut faces ring about the solid's stored pith axis
    /// at these spacings; both sides of a cut share them.
    pub ring_width_m: f32,
    pub sapwood_m: f32,
    pub bark_m: f32,
    /// A standing stem's lower solid: its top end is where the drawn trunk carries on, not a
    /// cut, so it is not drawn (its corners stood a hair proud of the trunk above as a tan
    /// ring, the user's play 2026-12-11). Kept beside the mesher's shared-face cull
    /// (`solid_shared`): the seam cap has no partner cell inside this solid, so it is
    /// exterior here and only the paint knows the trunk continues above it.
    pub open_ends: bool,
    /// Instance material and overlay heat of the bark / cut / natural meshes.
    pub bark_material: Material,
    pub bark_heat: Option<f32>,
    pub cut_material: Material,
    pub cut_heat: Option<f32>,
    pub natural_material: Material,
    pub natural_heat: Option<f32>,
}

/// The plain fallback paints for a solid with no species and no cut token: its matter colour
/// (sRGB, carried once) at the roughnesses the plain path always had.
pub(crate) fn plain_paints(colour_srgb: Option<[u8; 3]>, wood: bool) -> (Material, Material) {
    let bark = Material::dielectric(linear_srgb(BARK_LINEAR), 0.92);
    let inner = if wood {
        let base = colour_srgb.map_or_else(|| linear_srgb(SAPWOOD_LINEAR), srgb_u8);
        Material::dielectric(base, 0.78)
    } else {
        let base = colour_srgb.map_or_else(|| linear_srgb(STONE_LINEAR), srgb_u8);
        Material::dielectric(base, 0.86)
    };
    (bark, inner)
}

/// Whether `material` is drawn in a look of its own (`Material::look`), not as its kind is:
/// charcoal has a wood's grain, but no pale rings on its broken faces.
pub(crate) fn own_look(material: &str) -> bool {
    static OWN: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    OWN.get_or_init(|| {
        let table = creeer_materials::MaterialTable::from_data(&crate::content::data());
        (table.iter().flat_map(|t| t.all()))
            .filter(|m| m.look.is_some())
            .map(|m| m.id.clone())
            .collect()
    })
    .iter()
    .any(|m| m == material)
}

/// How much paler wood is where an edge has just been over it (a part's tone, 0 to 1).
const FRESH: f32 = 0.4;

impl SolidPaint {
    /// The cut wood's material where an edge has just been: the same wood and grain, a little
    /// paler.
    pub(crate) fn fresh(&self) -> Material {
        let mut wood = self.cut_material;
        if self.cut_token.is_some() {
            wood.base_color[0] = (wood.base_color[0] + FRESH).min(1.0);
        }
        wood
    }
}

#[cfg(test)]
mod look_tests {
    #[test]
    fn charred_things_are_drawn_black_not_as_timber() {
        let data = crate::content::data();
        let kit = creeer_sim::items::kit::Densities::from_data(&data).expect("kits");
        for charred in ["charcoal", "charcoal_wood", "char_cloth"] {
            let colour = kit.colour(charred).expect("a colour");
            assert!(colour.iter().all(|c| *c < 64), "{charred}: {colour:?}");
            assert!(super::own_look(charred));
        }
        assert!(!super::own_look("spruce_c24"));
    }
}
