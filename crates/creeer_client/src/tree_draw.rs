//! Realistic, GPU-instanced procedural tree drawing (G1.7, G3.1, ADR-0031, ADR-0041):
//! 100% data-driven whole-tree instanced variants with Bayer dithered LOD cross-fades,
//! visible 3D directional felling notches, seamless stumps, and progressive debarked sapwood.

use crate::part_view::{Form, Made, Thing};
use crate::physics_sandbox::PhysicsSnapshot;
pub(crate) use crate::tree_canopy::branches;
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3, Vec3};
use creeer_render::tree_mesh::{CrownProfile, TreeSpec};
use creeer_render::{Grain, Instance, Material, Scene};
use creeer_sim::trees::species::{LeafShape, Outline};
use creeer_sim::trees::{Species, Tree};

/// A mass of foliage's shape (`creeer_render::foliage`, used on felled branches).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mass {
    Clump,
    Tier,
}

/// A mass of foliage to draw on felled branches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foliage {
    pub centre: DVec3,
    pub turn: DQuat,
    pub half: DVec3,
    pub mass: Mass,
    pub species: u16,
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

/// How a felled/notched tree is placed in world space.
#[derive(Clone, Copy)]
pub(crate) struct Placing<F: Fn(DVec3) -> DVec3> {
    pub place: F,
    pub turn: DQuat,
    pub species: u16,
    pub key: u64,
}

/// Turns a mesh's +Y onto the tree frame's +z.
pub(crate) fn up_the_stem(turn: DQuat) -> DQuat {
    turn * DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2)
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

/// Draws a stem span as rod segments along the tree's skeleton centreline (`Tree::centreline_at`
/// at its surface radius), so a felled or notched stem stands exactly where the standing mesh
/// puts it — bow, gnarl and flare included (`r_scale` for peeled spans). Segments between the
/// span's ends and every centreline ring height inside it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stem_things<F: Fn(DVec3) -> DVec3>(
    out: &mut Vec<Thing>,
    tree: &Tree,
    (from, to): (f64, f64),
    at: &Placing<F>,
    made: Made,
    salt: u64,
    r_scale: f64,
) {
    let mut zs: Vec<f64> = vec![from];
    for r in &tree.stem_rings {
        if r.centre.z > from && r.centre.z < to {
            zs.push(r.centre.z);
        }
    }
    zs.push(to);
    for w in zs.windows(2) {
        let (a, b) = (w[0], w[1]);
        if b - a < 0.02 {
            continue;
        }
        rod(
            out,
            at,
            (tree.centreline_at(a), tree.centreline_at(b)),
            (
                (tree.surface_radius(a) * r_scale).max(0.004),
                (tree.surface_radius(b) * r_scale).max(0.003),
            ),
            made,
            at.key * 64 + salt,
        );
    }
}

/// Converts a data-driven `flora/trees.ron` `Species` into a pure `TreeSpec` for procedural
/// mesh generation (nothing hardcoded by species name).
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
        dbh_range: (s.dbh.0 as f32, s.dbh.1 as f32),
        height_abc: (s.height.0 as f32, s.height.1 as f32, s.height.2 as f32),
        taper: s.taper as f32,
        crown_ratio: s.crown.ratio as f32,
        profile,
        crown_radius: (s.crown.radius.0 as f32, s.crown.radius.1 as f32),
        branch_spacing: s.branching.spacing as f32,
        branches_per_node: s.branching.per_node,
        branch_angle_rad: (
            s.branching.angle.0.to_radians() as f32,
            s.branching.angle.1.to_radians() as f32,
        ),
        root_flare: s.form.root_flare as f32,
        flare_height: s.form.flare_height as f32,
        buttress_roots: s.form.buttress_roots,
        flute_depth: s.form.flute_depth as f32,
        trunk_curve: s.form.trunk_curve as f32,
        gnarl: s.form.gnarl as f32,
        crown_split: s.form.crown_split as f32,
        fork_spread: s.form.fork_spread as f32,
        branch_droop: s.form.branch_droop as f32,
        tip_lift: s.form.tip_lift as f32,
        leaf_grain,
        leaf_card_size: s.form.leaf_card_size as f32,
        leaf_density: s.form.leaf_density as f32,
        bark_token,
        marks_token,
        leaves_token,
    }
}

/// A tapering wooden rod (barked log or peeled sapwood) from `a` to `b` in tree frame.
pub(crate) fn rod<F: Fn(DVec3) -> DVec3>(
    out: &mut Vec<Thing>,
    at: &Placing<F>,
    (a, b): (DVec3, DVec3),
    (ra, rb): (f64, f64),
    made: Made,
    key: u64,
) {
    let (wa, wb) = ((at.place)(a), (at.place)(b));
    let along = wb - wa;
    let length = along.length();
    if length < 1e-6 || ra <= 0.0 {
        return;
    }
    out.push(Thing {
        centre: 0.5 * (wa + wb),
        turn: DQuat::from_rotation_arc(DVec3::X, along / length),
        form: Form::Rod {
            radius: ra,
            length,
            taper: (rb / ra).clamp(0.0, 1.0),
        },
        made,
        key,
        age: (0.0, 0.0),
        mass: 0.0,
    });
}

/// Draws the upper trunk + canopy above `cut_top` for an actively notched standing tree whose
/// lower stem is rendered as a concave `SolidBody` by `SolidView`.
pub(crate) fn notched_tree_upper(
    out: &mut PhysicsSnapshot,
    t: &creeer_sim::trees::Standing,
    tree: &Tree,
    species: &Species,
    cz: f64,
) {
    let cut_top = (cz + 1.3).min(tree.height).max(2.2).min(tree.height);
    if cut_top >= tree.height - 0.05 {
        return;
    }
    let lean_turn =
        creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
    let at = Placing {
        place: |p: DVec3| t.base + lean_turn * p,
        turn: lean_turn,
        species: t.species,
        key: t.id,
    };
    felled_stem(out, tree, (cut_top, tree.height), &at, 0.0);
    let upper = creeer_sim::trees::Part {
        species: t.species,
        seed: t.seed,
        dbh: t.dbh,
        from: cut_top,
        to: tree.height,
        cut: Vec::new(),
    };
    branches(out, tree, &upper, &at, species, true);
}

/// A felled stump: the stem from below ground to `to` on its centreline, so only the fresh
/// cut top cap shows and the stump stands where the trunk stood.
pub(crate) fn standing_cut_stem<F: Fn(DVec3) -> DVec3>(
    out: &mut PhysicsSnapshot,
    tree: &Tree,
    to: f64,
    at: &Placing<F>,
) {
    stem_things(
        &mut out.things,
        tree,
        (-0.25, to),
        at,
        Made::Log(at.species),
        0,
        1.0,
    );
}

/// Felled log stem, progressively revealing clean peeled sapwood (`Made::Built`) along
/// `debarked` (`0.0..=1.0`). Uses one continuous rod per span so no spurious mid-log ring appears.
pub(crate) fn felled_stem<F: Fn(DVec3) -> DVec3>(
    out: &mut PhysicsSnapshot,
    tree: &Tree,
    (from, to): (f64, f64),
    at: &Placing<F>,
    debarked: f64,
) {
    let frac = debarked.clamp(0.0, 1.0);
    let split = from + (to - from) * frac;
    // On the centreline at surface radii (the skeleton stem), segments per ring height.
    let draw_span = |out: &mut PhysicsSnapshot, a: f64, b: f64, made: Made, salt: u64| {
        if b - a < 0.02 {
            return;
        }
        let r_scale = if made == Made::Built { 0.94 } else { 1.0 };
        stem_things(&mut out.things, tree, (a, b), at, made, salt, r_scale);
    };
    if frac > 0.01 {
        draw_span(out, from, split, Made::Built, 0);
    }
    if frac < 0.99 {
        draw_span(out, split, to, Made::Log(at.species), 32);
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
        let Some(variants) = meshes.tree_variants(usize::from(t.species)) else {
            continue;
        };
        let Some(var) = variants
            .get(usize::from(t.variant))
            .or_else(|| variants.first())
        else {
            continue;
        };
        let lod = usize::from(t.lod).min(var.wood.len() - 1);
        let r_scale = (t.dbh / var.ref_dbh.max(0.05)).clamp(0.65, 1.55);
        let h_scale = (t.height / var.ref_height.max(1.0)).clamp(0.70, 1.45);
        let inst = Instance {
            frame: Frame64::new(origin + t.base, t.turn),
            scale: Vec3::new(r_scale, h_scale, r_scale),
            material: Material::tree(t.tone, t.fade, t.variation),
            heat: Some(creeer_render::SURROUNDINGS),
        };
        scene.add(var.wood[lod], inst);
        scene.add(var.foliage[lod], inst);
    }
}

/// Draws legacy clump/tier foliage on felled branches.
pub fn draw(
    scene: &mut Scene,
    meshes: &crate::part_meshes::PartMeshes,
    origin: DVec3,
    foliage: &[Foliage],
) {
    for f in foliage {
        let Some(mesh) = meshes.foliage(usize::from(f.species), f.mass) else {
            continue;
        };
        scene.add(
            mesh,
            Instance {
                frame: Frame64::new(origin + f.centre, f.turn),
                scale: (f.half * 2.0).as_vec3(),
                material: Material::dielectric([1.0; 3], 0.8),
                heat: Some(creeer_render::SURROUNDINGS),
            },
        );
    }
}
