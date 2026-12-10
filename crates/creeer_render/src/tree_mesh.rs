//! Procedural whole-tree meshes from the one skeleton (ARCHITECTURE.md §3, ADR-0046
//! addendum 2026-12-10): the sim's `trees::skeleton` is the shape truth; this module only
//! sweeps its branches into tube meshes (fluted trunks burying into the ground, curved boughs)
//! and emits 3 silhouette-matched LODs of wood per archetype. Foliage cards ride the same
//! skeleton in `tree_foliage`. Mesh frame: +Y up the stem, origin at the tree's base (the
//! client converts the sim's tree frame (+z up) into it).

use crate::mesh::MeshData;
use crate::vertex::{Grain, MeshVertex};
use creeer_math::glam::{Quat, Vec3};
use std::f32::consts::{PI, TAU};

/// Number of distinct archetypes generated per species (`3 girth bands × 2 archetypes`).
pub const TREE_VARIANTS: usize = 6;
/// Number of silhouette-matched LOD levels per variant (`LOD0` near, `LOD1` mid, `LOD2` far).
pub const TREE_LODS: usize = 3;

/// A crown's outline class (mirrors the sim species' outline: which foliage layout it takes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrownProfile {
    Cone,
    Paraboloid,
    Ellipsoid,
}

/// What the renderer still needs from a species besides its skeleton: the tokens and leaf
/// traits the meshes are drawn in. All shape numbers live in the skeleton (`creeer_sim`).
#[derive(Clone, Copy, Debug)]
pub struct TreeSpec {
    pub profile: CrownProfile,
    /// The collar fluting depth (`0.0` smooth, `0.48` deep valleys): the sweep's lobe law.
    pub flute_depth: f32,
    pub leaf_grain: Grain,
    pub leaf_density: f32,
    pub bark_token: u16,
    pub marks_token: Option<u16>,
    pub leaves_token: u16,
}

/// One spline control point along a trunk, root, leader, or branch (mesh frame, m).
#[derive(Clone, Copy, Debug)]
pub struct NodeData {
    pub pos: Vec3,
    pub radius: f32,
    pub flare: f32,
    pub ao: f32,
    pub along: f32,
}

/// A fluted root-lobe harmonic for a trunk base (angle in the sweep's ring angle, rad).
#[derive(Clone, Copy, Debug)]
pub struct LobeData {
    pub angle: f32,
    pub strength: f32,
    pub width: f32,
}

/// One curved tubular branch of the skeleton.
#[derive(Clone, Debug)]
pub struct BranchData {
    pub nodes: Vec<NodeData>,
    /// Hierarchy depth: `0` = trunk/leader, `1` = surface root, `2` = primary bough, `3` = fork/stub.
    pub order: u8,
    pub tone: f32,
}

/// One foliage anchor placed directly along a living branch or crown shoot.
#[derive(Clone, Copy, Debug)]
pub struct AnchorData {
    pub pos: Vec3,
    pub dir: Vec3,
    pub size: f32,
    pub seed: f32,
}

/// The shared skeleton data all 3 LODs (wood + foliage) are built from, in mesh frame.
#[derive(Clone, Debug)]
pub struct SkeletonData {
    pub ref_dbh: f32,
    pub ref_height: f32,
    pub crown_base: f32,
    pub crown_center: Vec3,
    pub crown_radius: f32,
    pub lobes: Vec<LobeData>,
    pub branches: Vec<BranchData>,
    pub anchors: Vec<AnchorData>,
}

/// One complete archetype (3 matched LODs of wood + foliage).
#[derive(Clone, Debug)]
pub struct TreeVariantData {
    pub ref_dbh: f32,
    pub ref_height: f32,
    pub wood: [MeshData; TREE_LODS],
    pub foliage: [MeshData; TREE_LODS],
}

/// Deterministic fast PRNG for foliage-card jitter (skeleton generation is the sim's now).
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

/// Builds all archetypes from their skeleton data: `items` is (variant seed, skeleton) per
/// archetype (the seed only jitters foliage cards between LODs).
pub fn build_variants(spec: &TreeSpec, items: &[(u64, SkeletonData)]) -> Vec<TreeVariantData> {
    items
        .iter()
        .map(|(seed, skel)| {
            let wood = [
                build_wood_lod(spec, skel, 0),
                build_wood_lod(spec, skel, 1),
                build_wood_lod(spec, skel, 2),
            ];
            let foliage = crate::tree_foliage::build_foliage_lods(spec, skel, *seed);
            TreeVariantData {
                ref_dbh: skel.ref_dbh,
                ref_height: skel.ref_height,
                wood,
                foliage,
            }
        })
        .collect()
}

fn build_wood_lod(spec: &TreeSpec, skel: &SkeletonData, lod: usize) -> MeshData {
    let mut mesh = MeshData::default();
    let max_order = match lod {
        0 => 3,
        1 => 2,
        _ => 0,
    };
    for branch in &skel.branches {
        if branch.order > max_order {
            continue;
        }
        let radial = match (lod, branch.order) {
            (0, 0) => 12,
            (0, 1 | 2) => 6,
            (0, _) => 4,
            (1, 0) => 7,
            (1, _) => 4,
            (_, _) => 5,
        };
        let lobes = if branch.order == 0 {
            skel.lobes.as_slice()
        } else {
            &[]
        };
        sweep_tube(&mut mesh, spec, &branch.nodes, lobes, radial, branch.tone);
    }
    mesh
}

fn flute_radius(base_r: f32, flare: f32, flute_depth: f32, theta: f32, lobes: &[LobeData]) -> f32 {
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
    nodes: &[NodeData],
    lobes: &[LobeData],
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
