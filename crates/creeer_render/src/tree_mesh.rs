//! 100% data-driven procedural whole-tree geometry generator (G3.1):
//! continuous fluted root-flared trunks (buried cleanly into sloped ground with zero internal
//! rings or seams), organic crawling surface roots, curved multi-leader crown splits, and
//! 3-level curved branching — emitting 3 silhouette-matched LODs from a single tree skeleton.

use crate::mesh::MeshData;
use crate::vertex::{Grain, MeshVertex};
use creeer_math::glam::{Quat, Vec3};
use std::f32::consts::{PI, TAU};

/// Number of distinct procedural variants generated per species (`3 girth bands × 2 archetypes`).
pub const TREE_VARIANTS: usize = 6;
/// Number of silhouette-matched LOD levels per variant (`LOD0` near, `LOD1` mid, `LOD2` far).
pub const TREE_LODS: usize = 3;

/// Pure data-driven crown profile (mirrors `flora/trees.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrownProfile {
    Cone,
    Paraboloid,
    Ellipsoid,
}

impl CrownProfile {
    pub fn reach(self, u: f32) -> f32 {
        let u = u.clamp(0.0, 1.0);
        match self {
            Self::Cone => u,
            Self::Paraboloid => u.sqrt(),
            Self::Ellipsoid => 2.0 * (u * (1.0 - u)).sqrt(),
        }
    }
}

/// Pure data-driven tree specification populated directly from `flora/trees.ron`.
#[derive(Clone, Copy, Debug)]
pub struct TreeSpec {
    pub dbh_range: (f32, f32),
    pub height_abc: (f32, f32, f32),
    pub taper: f32,
    pub crown_ratio: f32,
    pub profile: CrownProfile,
    pub crown_radius: (f32, f32),
    pub branch_spacing: f32,
    pub branches_per_node: (u8, u8),
    pub branch_angle_rad: (f32, f32),
    pub root_flare: f32,
    pub flare_height: f32,
    pub buttress_roots: u8,
    pub flute_depth: f32,
    pub trunk_curve: f32,
    pub gnarl: f32,
    pub crown_split: f32,
    pub fork_spread: f32,
    pub branch_droop: f32,
    pub tip_lift: f32,
    pub leaf_grain: Grain,
    pub leaf_card_size: f32,
    pub leaf_density: f32,
    pub bark_token: u16,
    pub marks_token: Option<u16>,
    pub leaves_token: u16,
}

impl TreeSpec {
    pub fn height_at(&self, dbh: f32) -> f32 {
        let d = dbh * 100.0;
        let (a, b, c) = self.height_abc;
        1.3 + (d / (a + b * d)).powf(c)
    }

    pub fn radius_at(&self, dbh: f32, height: f32, y: f32) -> f32 {
        if y >= height {
            return 0.0;
        }
        let u = ((height - y.max(0.0)) / (height - 1.3).max(0.5)).max(0.0);
        0.5 * dbh * u.powf(self.taper)
    }
}

/// One spline control point along a trunk, root, leader, or branch.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TubeNode {
    pub pos: Vec3,
    pub radius: f32,
    pub flare: f32,
    pub ao: f32,
    pub along: f32,
}

/// Fluted root-lobe harmonic specification for a trunk base.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RootLobe {
    pub angle: f32,
    pub strength: f32,
    pub width: f32,
}

/// One curved tubular limb in the shared tree skeleton.
#[derive(Clone, Debug)]
pub(crate) struct Limb {
    pub nodes: Vec<TubeNode>,
    /// Hierarchy depth: `0` = trunk/leader, `1` = surface root, `2` = primary bough, `3` = fork/stub.
    pub order: u8,
    pub tone: f32,
}

/// One foliage anchor placed directly along a living branch or crown shoot.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FoliageAnchor {
    pub pos: Vec3,
    pub dir: Vec3,
    pub size: f32,
    pub seed: f32,
}

/// Shared skeleton from which all 3 LODs (wood + foliage) are built with identical silhouettes.
#[derive(Clone, Debug)]
pub(crate) struct TreeSkeleton {
    pub ref_dbh: f32,
    pub ref_height: f32,
    pub crown_base: f32,
    pub crown_center: Vec3,
    pub crown_radius: f32,
    pub lobes: Vec<RootLobe>,
    pub limbs: Vec<Limb>,
    pub anchors: Vec<FoliageAnchor>,
}

/// One complete pre-generated procedural tree variant (3 matched LODs of wood + foliage).
#[derive(Clone, Debug)]
pub struct TreeVariantData {
    pub ref_dbh: f32,
    pub ref_height: f32,
    pub wood: [MeshData; TREE_LODS],
    pub foliage: [MeshData; TREE_LODS],
}

/// Deterministic fast PRNG for procedural tree skeleton generation.
#[derive(Clone, Copy)]
pub(crate) struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15)
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x.wrapping_add(0xBF58_476D_1CE4_E5B9);
        self.0
    }

    pub fn unit(&mut self) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let v = (self.next_u64() >> 40) as f32 / ((1u32 << 24) as f32);
        v
    }

    pub fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

/// Generates all [`TREE_VARIANTS`] procedural variants (across young, mature, and veteran girth
/// bands) with 3 silhouette-matched LODs each from purely data-driven `spec`.
pub fn build_variants(spec: &TreeSpec, species_seed: u64) -> Vec<TreeVariantData> {
    let (lo, hi) = spec.dbh_range;
    let bands = [
        lo + (hi - lo) * 0.16,
        lo + (hi - lo) * 0.48,
        lo + (hi - lo) * 0.82,
    ];
    let mut out = Vec::with_capacity(TREE_VARIANTS);
    for v in 0..TREE_VARIANTS {
        let band = v / 2;
        let dbh = bands[band.min(2)];
        let seed = species_seed
            .wrapping_mul(0xD1B5_4A32_D192_ED03)
            .wrapping_add((v as u64 + 1).wrapping_mul(0x94D0_49BB_1331_11EB));
        let skel = crate::tree_skeleton::build_skeleton(spec, dbh, seed, band);
        let wood = [
            build_wood_lod(spec, &skel, 0),
            build_wood_lod(spec, &skel, 1),
            build_wood_lod(spec, &skel, 2),
        ];
        let foliage = crate::tree_foliage::build_foliage_lods(spec, &skel, seed);
        out.push(TreeVariantData {
            ref_dbh: skel.ref_dbh,
            ref_height: skel.ref_height,
            wood,
            foliage,
        });
    }
    out
}

fn build_wood_lod(spec: &TreeSpec, skel: &TreeSkeleton, lod: usize) -> MeshData {
    let mut mesh = MeshData::default();
    let max_order = match lod {
        0 => 3,
        1 => 2,
        _ => 0,
    };
    for limb in &skel.limbs {
        if limb.order > max_order {
            continue;
        }
        let radial = match (lod, limb.order) {
            (0, 0) => 12,
            (0, 1 | 2) => 6,
            (0, _) => 4,
            (1, 0) => 7,
            (1, _) => 4,
            (_, _) => 5,
        };
        let lobes = if limb.order == 0 {
            skel.lobes.as_slice()
        } else {
            &[]
        };
        sweep_tube(&mut mesh, spec, &limb.nodes, lobes, radial, limb.tone);
    }
    mesh
}

fn flute_radius(base_r: f32, flare: f32, flute_depth: f32, theta: f32, lobes: &[RootLobe]) -> f32 {
    if flare <= 1e-4 {
        return base_r;
    }
    if lobes.is_empty() {
        return base_r * (1.0 + flare);
    }
    let mut ridge = 0.0f32;
    for l in lobes {
        let d = ((theta - l.angle + PI).rem_euclid(TAU) - PI) / l.width;
        ridge += (-0.5 * d * d).exp() * l.strength;
    }
    let fluted = 1.0 - flute_depth + flute_depth * (ridge * 1.15).min(1.65);
    base_r * (1.0 + flare * fluted)
}

/// Sweeps a continuous, seamless, cap-free tubular bark mesh using parallel-transport frames.
fn sweep_tube(
    mesh: &mut MeshData,
    spec: &TreeSpec,
    nodes: &[TubeNode],
    lobes: &[RootLobe],
    radial: usize,
    tone: f32,
) {
    if nodes.len() < 2 || radial < 3 {
        return;
    }
    let rings = nodes.len();
    // Parallel-transport (Bishop) frames: U × V = T so CCW triangles always face outward.
    let mut frames = Vec::with_capacity(rings);
    let t0 = (nodes[1].pos - nodes[0].pos).normalize_or(Vec3::Y);
    let ref_ax = if t0.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let mut u = ref_ax.cross(t0).normalize_or(Vec3::X);
    let mut v = t0.cross(u).normalize_or(Vec3::NEG_Z);
    frames.push((t0, u, v));
    for i in 1..rings {
        let t = if i + 1 < rings {
            (nodes[i + 1].pos - nodes[i - 1].pos).normalize_or(frames[i - 1].0)
        } else {
            (nodes[i].pos - nodes[i - 1].pos).normalize_or(frames[i - 1].0)
        };
        let prev_t = frames[i - 1].0;
        let q = Quat::from_rotation_arc(prev_t, t);
        u = (q * u).normalize_or(u);
        v = t.cross(u).normalize_or(v);
        frames.push((t, u, v));
    }

    let first_vert = u32::try_from(mesh.vertices.len()).expect("tree mesh size");
    let stride = radial + 1;
    let ring_pos = |i: usize, theta: f32| -> Vec3 {
        let n = nodes[i];
        let (_, fu, fv) = frames[i];
        let r = flute_radius(n.radius, n.flare, spec.flute_depth, theta, lobes);
        n.pos + (fu * theta.cos() + fv * theta.sin()) * r
    };

    for (i, &n) in nodes.iter().enumerate() {
        let height_norm = (n.pos.y.max(0.0) / 2.0).clamp(0.0, 1.0);
        for s in 0..=radial {
            #[allow(clippy::cast_precision_loss)]
            let theta = TAU * (s as f32) / (radial as f32);
            let p = ring_pos(i, theta);
            let d_th = ring_pos(i, theta + 0.04) - ring_pos(i, theta - 0.04);
            let d_al = if i == 0 {
                ring_pos(1, theta) - p
            } else if i + 1 == rings {
                p - ring_pos(i - 1, theta)
            } else {
                ring_pos(i + 1, theta) - ring_pos(i - 1, theta)
            };
            let normal = d_th.cross(d_al).normalize_or(Vec3::X);
            let flute_ao = if n.flare > 0.05 && !lobes.is_empty() {
                let r = flute_radius(n.radius, n.flare, spec.flute_depth, theta, lobes);
                let mean = n.radius * (1.0 + n.flare);
                (0.84 + 0.16 * (r / mean.max(1e-4))).clamp(0.75, 1.0)
            } else {
                1.0
            };
            mesh.vertices.push(MeshVertex::tree_bark(
                p.to_array(),
                normal.to_array(),
                spec.bark_token,
                spec.marks_token,
                (
                    (n.ao * flute_ao).clamp(0.25, 1.0),
                    tone,
                    height_norm,
                    n.along,
                ),
            ));
        }
    }

    for i in 0..(rings - 1) {
        #[allow(clippy::cast_possible_truncation)]
        let row = first_vert + (i * stride) as u32;
        #[allow(clippy::cast_possible_truncation)]
        let next = row + stride as u32;
        #[allow(clippy::cast_possible_truncation)]
        for s in 0..radial as u32 {
            let (a, b, c, d) = (row + s, row + s + 1, next + s + 1, next + s);
            mesh.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
}
