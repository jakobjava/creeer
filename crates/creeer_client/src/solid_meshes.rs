//! How an editable [`SolidBody`] is meshed for looking at (`solid_view.rs`, ADR-0046 addendum).
//!
//! A solid's bark faces are drawn exactly as an uncut standing tree's trunk is: the species'
//! palette bark token (and its marks token) through the procedural tree-bark shader
//! (`MeshVertex::tree_bark`, `Material::tree`), with smooth area-weighted normals instead of
//! flat facets. Freshly cut faces are drawn as a log's cut ends are: the `wood_cut` token as a
//! round-grain part (`Grain::Round`), whose rings read as end grain across the grain and as
//! fibres along a split face. Everything is built in one canonical frame — the solid's grain
//! direction turned onto mesh +Y, the frame the tree-bark shader's pattern is written in — and
//! the caller composes the inverse turn into the instance frame, so no vertex is ever moved
//! relative to the physics solid it draws.

use creeer_math::glam::{DQuat, DVec3, Vec3};
use creeer_render::{Grain, Material, MeshData, MeshVertex};
use creeer_sim::solid::{FaceSurface, SolidBody};
use creeer_sim::trees::Species;
use creeer_sim::trees::spine;
use std::collections::BTreeMap;

/// The token a log's cut ends and a stump are drawn in (`part_meshes.rs`'s cut, `art-style.md`
/// §3.4): solid cut faces name it too, so a fresh saw cut looks like a log end everywhere.
pub(crate) const CUT_TOKEN: &str = "wood_cut";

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
    /// (`tree_skeleton::add_trunk`'s occlusion by height over the root flare, and
    /// `tree_mesh`'s height = reference height / 2 m), evaluated at the reference-mesh height
    /// this tree's variant is scaled from. The skeleton's ±6 % height jitter is not known
    /// here; it moves the crown-base term by centimetres at trunk heights.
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

/// The [`HeightMode::Trunk`] of a standing tree: its variant's girth band
/// (`spine::variant_of`, as `tree_mesh::build_variants` bands dbh) and the height scale its
/// uncut mesh is drawn at (`tree_draw::draw_trees`, clamped `0.70..=1.45`).
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub(crate) fn trunk_height_mode(species: &Species, dbh: f64, seed: u64) -> HeightMode {
    let band = usize::from(spine::variant_of(species, dbh, seed) / 2).min(2);
    let frac = [0.16, 0.48, 0.82][band];
    let ref_dbh = species.dbh.0 + (species.dbh.1 - species.dbh.0) * frac;
    let ref_height = species.height_at(ref_dbh);
    let h_scale = (species.height_at(dbh) / ref_height).clamp(0.70, 1.45) as f32;
    // `tree_skeleton`: flare height grows with maturity (girth band 0, ½, 1).
    let maturity = (band as f64 * 0.5).clamp(0.0, 1.0);
    let flare_h = (species.form.flare_height * (0.75 + 0.45 * maturity)).clamp(0.55, 2.6) as f32;
    let crown_base = (ref_height * (1.0 - species.crown.ratio).clamp(0.15, 0.72)) as f32;
    HeightMode::Trunk {
        h_scale,
        flare_h,
        crown_base,
        ref_height: ref_height as f32,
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

/// The turn taking a solid's grain direction onto mesh +Y (its canonical frame), exact for
/// the axis-aligned grains every solid builder makes (a stem's +Z, a box's longest side);
/// the shortest arc for any other direction. A proper rotation, so winding is preserved.
pub(crate) fn grain_to_up(grain: DVec3) -> DQuat {
    let up = DVec3::Y;
    if grain.dot(DVec3::Z).abs() > 0.9 {
        // +Z (a stem) onto +Y, or -Z onto +Y: a quarter turn about X.
        let s = if grain.z >= 0.0 { -1.0 } else { 1.0 };
        DQuat::from_rotation_x(s * std::f64::consts::FRAC_PI_2)
    } else if grain.dot(DVec3::X).abs() > 0.9 {
        // ±X onto +Y: a quarter turn about Z.
        let s = if grain.x >= 0.0 { 1.0 } else { -1.0 };
        DQuat::from_rotation_z(s * std::f64::consts::FRAC_PI_2)
    } else if grain.dot(up).abs() > 0.9 {
        if grain.y >= 0.0 {
            DQuat::IDENTITY
        } else {
            DQuat::from_rotation_x(std::f64::consts::PI)
        }
    } else {
        DQuat::from_rotation_arc(grain.normalize_or(up), up)
    }
}

/// A bark face gathered for welding: its ring's positions (canonical m) and quantised keys,
/// its (canonical) normal and its area (m², the smoothing weight).
struct BarkFace {
    keys: Vec<(i32, i32, i32)>,
    positions: Vec<Vec3>,
    normal: Vec3,
    weight: f64,
}

/// One welded bark vertex so far: area-weighted normal sum, its first face's normal (the
/// crease test's reference), and whether faces meeting here turn too sharply to smooth.
#[derive(Default)]
struct Weld {
    sum: DVec3,
    first: Vec3,
    sharp: bool,
    slot: Option<u32>,
}

/// Builds a solid's bark (smooth), cut and natural (flat) meshes in its canonical frame,
/// with the turn taking canonical back to the solid's frame (`to_mesh`, composed into the
/// instance frame by the caller). Empty buckets come back empty; the caller drops them.
pub(crate) fn solid_to_meshes(
    solid: &SolidBody,
    paint: &SolidPaint,
) -> (MeshData, MeshData, MeshData, DQuat) {
    // Canonical only when the look needs the grain axis up: tree bark, or round-grain cuts.
    let to_canonical = (paint.bark_token.is_some() || paint.cut_token.is_some())
        .then_some(solid.grain)
        .flatten()
        .map(grain_to_up);
    let (turn, to_mesh) = match to_canonical {
        Some(r) => (r, r.conjugate()),
        None => (DQuat::IDENTITY, DQuat::IDENTITY),
    };
    let at = |p: DVec3| (turn * p).as_vec3();
    let facing = |n: DVec3| (turn * n).as_vec3();
    let (mut cut, mut natural) = (MeshData::default(), MeshData::default());
    let mut bark_faces: Vec<BarkFace> = Vec::new();
    for cell in solid.cells().iter() {
        for face in &cell.faces {
            if face.ring.len() < 3 {
                continue;
            }
            match face.surface {
                FaceSurface::Bark => {
                    let mut keys = Vec::with_capacity(face.ring.len());
                    let mut positions = Vec::with_capacity(face.ring.len());
                    for &vi in &face.ring {
                        let p = at(cell.vertices[vi]);
                        positions.push(p);
                        keys.push(key_of(p));
                    }
                    // Area of the (planar, convex) ring: half the fan cross-sum's length.
                    let p0 = cell.vertices[face.ring[0]];
                    let mut cross = DVec3::ZERO;
                    for k in 1..face.ring.len() - 1 {
                        cross += (cell.vertices[face.ring[k]] - p0)
                            .cross(cell.vertices[face.ring[k + 1]] - p0);
                    }
                    bark_faces.push(BarkFace {
                        keys,
                        positions,
                        normal: facing(face.normal),
                        weight: (0.5 * cross.length()).max(1e-9),
                    });
                }
                FaceSurface::CutWood | FaceSurface::Split => push_flat(
                    &mut cut,
                    cell,
                    face,
                    &at,
                    &facing,
                    paint.cut_token.map(|token| {
                        move |p: Vec3, n: Vec3| {
                            MeshVertex::plain(p.to_array(), n.to_array()).as_part(
                                token,
                                Grain::Round,
                                None,
                            )
                        }
                    }),
                ),
                FaceSurface::Natural | FaceSurface::Flaked => push_flat(
                    &mut natural,
                    cell,
                    face,
                    &at,
                    &facing,
                    None::<fn(Vec3, Vec3) -> MeshVertex>,
                ),
            }
        }
    }
    // An empty bucket has no indices (a face only ever pushes both), and the caller drops it.
    let bark = bark_mesh(&bark_faces, paint);
    (bark, cut, natural, to_mesh)
}

/// A position's weld key: its canonical coordinates on a 0.1 mm grid, so vertices computed
/// twice (a stem ring shared by the frustums below and above it, a split plane's crossings)
/// are one vertex, while real features (millimetres and up) never merge.
fn key_of(p: Vec3) -> (i32, i32, i32) {
    let q = |v: f32| {
        #[allow(clippy::cast_possible_truncation)] // on the grid: integral by construction
        let on_grid = (f64::from(v) * 10_000.0).round() as i64;
        i32::try_from(on_grid).unwrap_or(i32::MAX)
    };
    (q(p.x), q(p.y), q(p.z))
}

/// One bark vertex at `position` facing `normal`, in the species' bark token if the paint
/// has one (the tree-bark shader, with its micro-bump) or plain otherwise.
fn bark_vertex(paint: &SolidPaint, position: Vec3, normal: Vec3) -> MeshVertex {
    match paint.bark_token {
        Some(token) => {
            let (occlusion, height) = ao_height(paint.height, position.y);
            MeshVertex::tree_bark(
                position.to_array(),
                normal.to_array(),
                token,
                paint.marks_token,
                (occlusion, paint.bark_tone, height, position.y),
            )
        }
        None => MeshVertex::plain(position.to_array(), normal.to_array()),
    }
}

/// The cosine past which two bark faces meeting at a vertex are a crease, not a curve
/// (~65°): a stem's own facets are a tenth of a turn apart (36° at 10 sides) and stay
/// smooth; a splinter's corner or a peel's edge keeps its flat normals.
const CREASE_COS: f32 = 0.42;

/// Welds bark faces into one smooth mesh: vertices at the same place share the area-weighted
/// average of their faces' normals, unless those faces meet in a crease (then each keeps
/// its own flat normal). Cut faces are a separate mesh, so a bark vertex on a notch's edge
/// still ends sharp against the fresh wood.
fn bark_mesh(faces: &[BarkFace], paint: &SolidPaint) -> MeshData {
    let mut mesh = MeshData::default();
    let mut welds: BTreeMap<(i32, i32, i32), Weld> = BTreeMap::new();
    for face in faces {
        for &key in &face.keys {
            let w = welds.entry(key).or_default();
            if w.sum == DVec3::ZERO {
                w.first = face.normal;
            } else if w.first.dot(face.normal) < CREASE_COS {
                w.sharp = true;
            }
            w.sum += DVec3::from(face.normal) * face.weight;
        }
    }
    for face in faces {
        let m = u32::try_from(face.keys.len()).unwrap_or(0);
        let mut slots: Vec<u32> = Vec::with_capacity(face.keys.len());
        for (key, &p) in face.keys.iter().zip(&face.positions) {
            let w = welds.get_mut(key).expect("gathered above");
            let slot = match w.slot {
                Some(slot) if !w.sharp => slot,
                _ => {
                    let normal = if w.sharp {
                        face.normal
                    } else {
                        w.sum.normalize_or(DVec3::from(face.normal)).as_vec3()
                    };
                    let index = mesh.vertices.len();
                    mesh.vertices.push(bark_vertex(paint, p, normal));
                    #[allow(clippy::cast_possible_truncation)] // mesh sizes are small
                    let index = index as u32;
                    if !w.sharp {
                        w.slot = Some(index);
                    }
                    index
                }
            };
            slots.push(slot);
        }
        for k in 1..m.saturating_sub(1) {
            mesh.indices
                .extend_from_slice(&[slots[0], slots[k as usize], slots[k as usize + 1]]);
        }
    }
    mesh
}

/// Pushes one flat-shaded face (its ring, fan-triangulated) into `mesh`, its vertices made
/// by `make` (`None`: plain vertices).
fn push_flat<F>(
    mesh: &mut MeshData,
    cell: &creeer_sim::solid::ConvexCell,
    face: &creeer_sim::solid::ConvexFace,
    at: &impl Fn(DVec3) -> Vec3,
    facing: &impl Fn(DVec3) -> Vec3,
    make: Option<F>,
) where
    F: Fn(Vec3, Vec3) -> MeshVertex,
{
    let Ok(base) = u32::try_from(mesh.vertices.len()) else {
        return;
    };
    let n = facing(face.normal);
    for &vi in &face.ring {
        let v = match &make {
            Some(make) => make(at(cell.vertices[vi]), n),
            None => MeshVertex::plain(at(cell.vertices[vi]).to_array(), n.to_array()),
        };
        mesh.vertices.push(v);
    }
    let m = u32::try_from(face.ring.len()).unwrap_or(0);
    for k in 1..m.saturating_sub(1) {
        mesh.indices
            .extend_from_slice(&[base, base + k, base + k + 1]);
    }
}
