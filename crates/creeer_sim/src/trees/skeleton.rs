//! The one tree skeleton (ARCHITECTURE.md §3, ADR-0046 addendum 2026-12-10): the single
//! generator of a tree's *shape* — stem centreline (bow, gnarl), radius profile (taper, root
//! flare, flutes as data), surface roots, crown leaders, dead stubs and (in `skeleton_crown`)
//! branches, forks and foliage anchors. `f64`, deterministic (`creeer_math::det` trig), in the
//! tree's frame (base at the origin, stem up +z).
//!
//! A tree keeps the shape of its *variant archetype* (3 girth bands × 2 archetypes, §`variant`):
//! the renderer instances one of six pre-built archetype meshes per species, so the sim shape a
//! tree grows, falls and promotes from is that archetype's skeleton scaled exactly as the
//! renderer scales its mesh (`(dbh/ref_dbh).clamp(0.65, 1.55)`, `(height/ref_height)` clamped
//! `0.70..=1.45`). Per-tree identity is lean, tone and scale — never a second bow formula.
//! Standing mesh, aim, trunk boxes, the promoted stem solid and the felled log's hull all read
//! these rings, so a first strike changes nothing visible but the notch (LAWS law 4).

use super::Species;
use super::spine;
use crate::scatter::Rng;
use creeer_math::det;
use creeer_math::glam::DVec3;
use std::f64::consts::{PI, TAU};

/// One node along a branch (trunk, root, leader, bough, fork or stub).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TubeNodeData {
    /// Centreline point (tree frame, m).
    pub pos: DVec3,
    /// Tube radius at the node before fluting (m).
    pub radius: f64,
    /// Root-flare strength here (0 above the flare): the fluted surface is this much wider.
    pub flare: f64,
    /// Mean fluted radius (m): the radius a round solid of this stem carries.
    pub mean_radius: f64,
    /// Baked occlusion (0..=1).
    pub ao: f64,
    /// Distance along the branch (m).
    pub along: f64,
}

/// A fluted root lobe: one ridge of the collar's fluting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LobeData {
    /// Its direction about the stem (rad, from +x towards +y).
    pub angle: f64,
    pub strength: f64,
    pub width: f64,
}

/// One curved tubular branch of the skeleton.
#[derive(Clone, Debug, PartialEq)]
pub struct BranchData {
    pub nodes: Vec<TubeNodeData>,
    /// Hierarchy depth: 0 trunk/leader, 1 surface root, 2 primary bough, 3 fork/stub.
    pub order: u8,
    pub tone: f64,
}

/// Where a spray of foliage hangs: along a living branch, leader or fork.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnchorData {
    pub pos: DVec3,
    pub dir: DVec3,
    pub size: f64,
    pub seed: f64,
}

/// A primary branch as the mass law needs it: node height, base and tip (tree frame, m) and its
/// radius at the base (m, before the collar swell). Its curved nodes ride in `branches` (order 2),
/// in the same order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BranchRecord {
    pub node_z: f64,
    pub base: DVec3,
    pub tip: DVec3,
    pub radius: f64,
}

/// One ring of a stem's centreline as a solid carries it: centre, mean (fluted) radius, flare
/// strength and baked occlusion, all scaled to the tree it belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StemRingData {
    pub centre: DVec3,
    pub radius: f64,
    pub flare: f64,
    pub ao: f64,
}

/// A grown skeleton: every shape fact about one archetype at one diameter.
#[derive(Clone, Debug, PartialEq)]
pub struct Skeleton {
    /// Reference diameter and (jittered) height it was grown at (m).
    pub dbh: f64,
    pub height: f64,
    pub crown_base: f64,
    pub flare_height: f64,
    pub crown_center: DVec3,
    pub crown_radius: f64,
    pub lobes: Vec<LobeData>,
    /// Trunk first, then surface roots, leaders, stubs, boughs and forks.
    pub branches: Vec<BranchData>,
    pub anchors: Vec<AnchorData>,
    /// Primary branches (mass records) in node order.
    pub records: Vec<BranchRecord>,
    /// Crown-split leaders' azimuths (rad), parallel to the order-0 branches after the
    /// trunk: the azimuths `skeleton_crown::bough_base` chooses by. Empty when unsplit.
    pub leader_azimuths: Vec<f64>,
    /// How many leading `anchors` hang on those leaders (0 when unsplit): the felled
    /// crown draws its leaves there when the part spans above the split.
    pub leader_anchors: usize,
    /// Centreline samples of the un-split spine, base to top (17 points, `z` from 0 to `height`):
    /// the stem's line above a crown split, where the trunk branch has ended.
    pub spine: Vec<DVec3>,
}

/// The girth bands a variant archetype is grown at (fractions of the species' diameter range):
/// the renderer, the sim scaling and the bark-height law all read this one list.
const BAND_FRAC: [f64; 3] = [0.16, 0.48, 0.82];

/// A species' diameter at `band` (0, 1 or 2).
#[must_use]
pub fn band_dbh(species: &Species, band: usize) -> f64 {
    let frac = BAND_FRAC[band.min(2)];
    species.dbh.0 + (species.dbh.1 - species.dbh.0) * frac
}

/// Which girth band `dbh` falls in (the variant thresholds of `spine::variant_of`).
#[must_use]
pub fn band_of(species: &Species, dbh: f64) -> usize {
    let span = (species.dbh.1 - species.dbh.0).max(0.05);
    let u = ((dbh - species.dbh.0) / span).clamp(0.0, 1.0);
    if u < 0.30 {
        0
    } else if u < 0.68 {
        1
    } else {
        2
    }
}

/// The seed of variant archetype `variant` (0..6) of the species named `name`: a stable hash of
/// the name through the old renderer formula, so client and sim agree without sharing a table.
#[must_use]
pub fn variant_seed(name: &str, variant: u8) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h.wrapping_mul(0xD1B5_4A32_D192_ED03)
        .wrapping_add((u64::from(variant) + 1).wrapping_mul(0x94D0_49BB_1331_11EB))
}

/// The archetype a tree draws and falls by: its variant (band × archetype from its own seed) and
/// that band's reference diameter.
#[must_use]
pub fn shape_of(species: &Species, seed: u64, dbh: f64) -> (u8, f64) {
    let variant = spine::variant_of(species, dbh, seed);
    (variant, band_dbh(species, usize::from(variant / 2)))
}

/// The instance scale a tree of `dbh` is drawn and simulated at from its archetype: the
/// renderer's own clamps (`tree_draw::draw_trees`), so sim rings and mesh vertices coincide.
#[must_use]
pub fn instance_scale(species: &Species, skel: &Skeleton, dbh: f64) -> (f64, f64) {
    let r_scale = (dbh / skel.dbh.max(0.05)).clamp(0.65, 1.55);
    let h_scale = (species.height_at(dbh) / skel.height.max(1.0)).clamp(0.70, 1.45);
    (r_scale, h_scale)
}

/// A signed draw in [-1, 1].
pub(crate) fn signed(rng: &mut Rng) -> f64 {
    rng.unit() * 2.0 - 1.0
}

/// A draw in [lo, hi].
pub(crate) fn range(rng: &mut Rng, lo: f64, hi: f64) -> f64 {
    lo + (hi - lo) * rng.unit()
}

/// The stem's radius before fluting at height `z` (m) of a tree of `dbh` and (jittered) `height`:
/// the species' taper law about breast height, shared with `Tree::radius`'s analytic form.
pub(crate) fn radius_at(species: &Species, dbh: f64, height: f64, z: f64) -> f64 {
    if z >= height {
        return 0.0;
    }
    let u = ((height - z.max(0.0)) / (height - 1.3).max(0.5)).max(0.0);
    0.5 * dbh * det::pow(u, species.taper)
}

/// The root collar's flare factor at `z` (m above the base, `flare_h` the flare's height):
/// `(root_flare - 1)` at the ground, gone by `flare_h` (the old renderer's law).
#[must_use]
pub fn flare_at(species: &Species, flare_h: f64, z: f64) -> f64 {
    let ft = det::pow(
        (1.0 - (z.max(-0.1) / flare_h).clamp(0.0, 1.0)).max(0.0),
        2.2,
    );
    ft * (species.form.root_flare - 1.0).max(0.0)
}

/// The fluted surface radius at azimuth `theta` (m): the renderer's `flute_radius` law in `f64`
/// (a Gaussian ridge per lobe over the flared collar, plain flare with no lobes).
#[must_use]
pub fn flute_radius(
    base_r: f64,
    flare: f64,
    flute_depth: f64,
    theta: f64,
    lobes: &[LobeData],
) -> f64 {
    if flare <= 1e-4 {
        return base_r;
    }
    if lobes.is_empty() {
        return base_r * (1.0 + flare);
    }
    let mut ridge = 0.0;
    for l in lobes {
        let d = ((theta - l.angle + PI).rem_euclid(TAU) - PI) / l.width;
        ridge += det::exp(-0.5 * d * d) * l.strength;
    }
    let fluted = 1.0 - flute_depth + flute_depth * (ridge * 1.15).min(1.65);
    base_r * (1.0 + flare * fluted)
}

/// The mean fluted radius (m): what a round solid of this stem section carries (its area-exact
/// polygon stands on this radius, `solid::shapes::cell_frustum`).
#[must_use]
pub fn mean_flute_radius(species: &Species, base_r: f64, flare: f64, lobes: &[LobeData]) -> f64 {
    if flare <= 1e-4 || lobes.is_empty() {
        return flute_radius(base_r, flare, species.form.flute_depth, 0.0, lobes);
    }
    // Area-exact: the round solid's area is the mean of r², not of r.
    let n = 48usize;
    let mut sq = 0.0;
    for k in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let theta = TAU * (k as f64 / n as f64);
        let r = flute_radius(base_r, flare, species.form.flute_depth, theta, lobes);
        sq += r * r;
    }
    #[allow(clippy::cast_precision_loss)]
    let mean_sq = sq / n as f64;
    mean_sq.sqrt()
}

/// Growing an archetype (`skeleton_grow::grow`, `skeleton_grow::variant`): the generation
/// half of this module, re-exported so callers read one skeleton API.
pub use super::skeleton_grow::{grow, variant};
