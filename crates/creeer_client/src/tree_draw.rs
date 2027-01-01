//! Realistic, GPU-instanced procedural tree drawing (G1.7, G3.1, ADR-0031, ADR-0041):
//! 100% data-driven whole-tree instanced variants with Bayer dithered LOD cross-fades,
//! visible 3D directional felling notches, seamless stumps, and progressive debarked sapwood.

use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3, Vec3};
use creeer_render::tree_mesh::{CrownProfile, TreeSpec};
use creeer_render::{Grain, Instance, Material, Scene};
use creeer_sim::trees::species::{LeafShape, Outline};
use creeer_sim::trees::{Species, spine};

/// A mass of foliage's shape on felled branches: the standing builder's cluster layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mass {
    Clump,
    Tier,
}

/// A mass of foliage to draw on felled branches: a standing-builder leaf cluster of `mass`
/// at distance LOD `lod` (`lod_for_distance`, the standing trees' own bands).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foliage {
    pub centre: DVec3,
    pub turn: DQuat,
    pub half: DVec3,
    pub mass: Mass,
    pub species: u16,
    pub lod: u8,
    /// The tree's seed: its crown's tone is `standing_tone(seed)`, as the standing
    /// tree's is, so the fall cannot repaint the leaves.
    pub seed: u64,
    /// The species' colour variation (clamped as standing trees clamp it, ≤0.35).
    pub variation: f32,
}

/// The foliage LOD for a thing `d` (m) from the eye: the standing trees' cross-fade band
/// midpoints (`tree_view`'s LOD0 cross-fade ends at 46 m, LOD1's at 92 m), so a felled
/// crown and a standing one at the same distance carry the same detail.
#[must_use]
pub fn lod_for_distance(d: f64) -> u8 {
    if d < 41.0 {
        0
    } else if d < 83.0 {
        1
    } else {
        2
    }
}

/// One GPU-instanced procedural standing tree draw (wood + botanical foliage cards) with
/// complementary Bayer dithered LOD cross-fade and per-tree color variation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeInstance {
    pub base: DVec3,
    pub turn: DQuat,
    pub dbh: f32,
    pub height: f32,
    pub species: u16,
    pub variant: u8,
    pub lod: u8,
    pub tone: f32,
    pub fade: f32,
    pub variation: f32,
}

/// Deterministic small pseudo-random value in `[-1, 1]` from a seed.
pub(crate) fn hash_signed(seed: u64) -> f64 {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    #[allow(clippy::cast_precision_loss)]
    let u = (x & 0xFFFF) as f64 / 65535.0;
    u * 2.0 - 1.0
}

/// A standing tree's per-instance bark tone (`0..=1`, from its seed): the one formula both
/// the uncut procedural tree (`tree_view::emit_standing_tree`) and its promoted lower stem
/// (`solid_view`) draw it by, so striking the tree changes nothing about its bark's tone,
/// pattern seed or warmth shift.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn standing_tone(seed: u64) -> f32 {
    (0.5 + 0.5 * hash_signed(seed ^ 0x55)).clamp(0.0, 1.0) as f32
}

/// A species' colour variation, clamped as every tree draw clamps it (`0..=0.35`):
/// the one value standing, notched and felled foliage all wear.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn tree_variation(s: &Species) -> f32 {
    s.form.color_variation.clamp(0.0, 0.35) as f32
}

/// A felled/notched crown's instance material: the tree's own standing material
/// (`standing_tone` at its species' variation, fade solid) — never a plain
/// colour, because the foliage shader reads a tree material's word as
/// (tone, fade, variation) and white decode as a maximum warm shift.
pub(crate) fn foliage_material(seed: u64, variation: f32) -> Material {
    Material::tree(standing_tone(seed), 1.0, variation)
}

/// Converts a data-driven `flora/trees.ron` `Species` into the renderer's `TreeSpec`: only
/// the tokens and leaf traits the meshes are drawn in (all shape is the sim skeleton's now).
#[allow(clippy::cast_possible_truncation)]
pub fn tree_spec(
    s: &Species,
    bark_token: u16,
    marks_token: Option<u16>,
    leaves_token: u16,
) -> TreeSpec {
    let profile = match s.crown.outline {
        Outline::Cone => CrownProfile::Cone,
        Outline::Paraboloid => CrownProfile::Paraboloid,
        Outline::Ellipsoid => CrownProfile::Ellipsoid,
    };
    let leaf_grain = match s.form.leaf_shape {
        LeafShape::NeedleSpray => Grain::LeafNeedleSpray,
        LeafShape::NeedleTuft => Grain::LeafNeedleTuft,
        LeafShape::Broadleaf => Grain::LeafBroad,
        LeafShape::LobedLeaf => Grain::LeafLobed,
    };
    TreeSpec {
        profile,
        flute_depth: s.form.flute_depth as f32,
        leaf_grain,
        leaf_density: s.form.leaf_density as f32,
        bark_token,
        marks_token,
        leaves_token,
    }
}

/// One archetype's skeleton data for the renderer: the sim's `skeleton::variant` converted
/// from the tree frame (+z up) to the mesh frame (+Y up) — `(x, y, z) → (x, z, −y)`, a proper
/// rotation, so winding is preserved. Lobe angles shift by the sweep frame's quarter turn
/// (its ring angle `θ` measures from mesh +z towards +x, the tree azimuth from +x: a ridge
/// at tree azimuth `a` sits at sweep `θ = a + π/2`). Returns the variant seed too (foliage
/// jitter in the renderer).
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn variant_skeleton(
    s: &Species,
    variant: u8,
) -> (u64, creeer_render::tree_mesh::SkeletonData) {
    use creeer_render::tree_mesh::{AnchorData, BranchData, LobeData, NodeData, SkeletonData};
    use creeer_sim::trees::skeleton;
    let skel = skeleton::variant(s, variant);
    let pt = |p: DVec3| Vec3::new(p.x as f32, p.z as f32, -(p.y as f32));
    let f = |x: f64| x as f32;
    let data = SkeletonData {
        ref_dbh: f(skel.dbh),
        ref_height: f(skel.height),
        crown_base: f(skel.crown_base),
        crown_center: pt(skel.crown_center),
        crown_radius: f(skel.crown_radius),
        lobes: skel
            .lobes
            .iter()
            .map(|l| LobeData {
                angle: f(l.angle + std::f64::consts::FRAC_PI_2),
                strength: f(l.strength),
                width: f(l.width),
            })
            .collect(),
        branches: skel
            .branches
            .iter()
            .map(|l| BranchData {
                nodes: l
                    .nodes
                    .iter()
                    .map(|n| NodeData {
                        pos: pt(n.pos),
                        radius: f(n.radius),
                        flare: f(n.flare),
                        ao: f(n.ao),
                        along: f(n.along),
                    })
                    .collect(),
                order: l.order,
                tone: f(l.tone),
            })
            .collect(),
        anchors: skel
            .anchors
            .iter()
            .map(|a| AnchorData {
                pos: pt(a.pos),
                dir: pt(a.dir),
                size: f(a.size),
                seed: f(a.seed),
            })
            .collect(),
    };
    (skeleton::variant_seed(&s.name, variant), data)
}

/// A standing tree drawn whole at its finest.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn instance(t: &creeer_sim::trees::Standing, species: &Species) -> TreeInstance {
    TreeInstance {
        base: t.base,
        turn: spine::mesh_turn(t.turn, t.seed, species.form.trunk_curve),
        dbh: t.dbh as f32,
        height: species.height_at(t.dbh) as f32,
        species: t.species,
        variant: spine::variant_of(species, t.dbh, t.seed),
        lod: 0,
        tone: standing_tone(t.seed),
        fade: 1.0,
        variation: tree_variation(species),
    }
}

/// Draws procedural whole-tree instances (fluted wood + botanical leaf-spray cards).
pub fn draw_trees(
    scene: &mut Scene,
    meshes: &crate::part_meshes::PartMeshes,
    origin: DVec3,
    trees: &[TreeInstance],
) {
    for t in trees {
        draw_tree(scene, meshes, origin, t, None);
    }
}

/// Draws one of them, its wood as `wood` if given.
pub(crate) fn draw_tree(
    scene: &mut Scene,
    meshes: &crate::part_meshes::PartMeshes,
    origin: DVec3,
    t: &TreeInstance,
    wood: Option<creeer_render::MeshId>,
) {
    let Some(var) = variant(meshes, t) else {
        return;
    };
    let lod = usize::from(t.lod).min(var.wood.len() - 1);
    let inst = Instance {
        frame: Frame64::new(origin + t.base, t.turn),
        scale: scale(var, t),
        material: Material::tree(t.tone, t.fade, t.variation),
        heat: Some(creeer_render::SURROUNDINGS),
    };
    scene.add(wood.unwrap_or(var.wood[lod]), inst);
    scene.add(var.foliage[lod], inst);
}

/// The meshes `t` is drawn with.
pub(crate) fn variant<'a>(
    meshes: &'a crate::part_meshes::PartMeshes,
    t: &TreeInstance,
) -> Option<&'a crate::part_meshes::TreeVariantMeshes> {
    let variants = meshes.tree_variants(usize::from(t.species))?;
    (variants.get(usize::from(t.variant))).or_else(|| variants.first())
}

/// How they are scaled to it.
pub(crate) fn scale(var: &crate::part_meshes::TreeVariantMeshes, t: &TreeInstance) -> Vec3 {
    let across = (t.dbh / var.ref_dbh.max(0.05)).clamp(0.65, 1.55);
    let up = (t.height / var.ref_height.max(1.0)).clamp(0.70, 1.45);
    Vec3::new(across, up, across)
}

/// Draws legacy clump/tier foliage on felled branches.
pub fn draw(
    scene: &mut Scene,
    meshes: &crate::part_meshes::PartMeshes,
    origin: DVec3,
    foliage: &[Foliage],
) {
    for f in foliage {
        let Some(mesh) = meshes.foliage(usize::from(f.species), f.mass, f.lod) else {
            continue;
        };
        scene.add(
            mesh,
            Instance {
                frame: Frame64::new(origin + f.centre, f.turn),
                scale: (f.half * 2.0).as_vec3(),
                material: foliage_material(f.seed, f.variation),
                heat: Some(creeer_render::SURROUNDINGS),
            },
        );
    }
}
