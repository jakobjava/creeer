//! Data-driven organic tree morphology and botanical foliage traits (`flora/trees.ron`).
//!
//! Every field is required pack data (LAWS 2): no field carries a serde default, so a
//! species pack that omits one is refused at load naming the field, instead of silently
//! growing a spruce-like default form.

use serde::Deserialize;

/// Botanical leaf/needle card pattern rendered by the foliage shader (`flora/trees.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum LeafShape {
    /// Layered feathery conifer needle sprays along drooping woody shoots (spruce, fir).
    NeedleSpray,
    /// Radiating airy needle-fan tufts clustered near branch tips (pine).
    NeedleTuft,
    /// Airy serrated ovate leaf twigs with sky gaps & visible petioles (birch, beech).
    Broadleaf,
    /// Deeply lobed oak/maple-style leaf clusters on gnarled twigs (oak).
    LobedLeaf,
}

/// Data-driven organic trunk, root, branching, and foliage form (`flora/trees.ron`, G3.1).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeForm {
    /// Root-collar flare multiplier at ground level (`1.0` straight, `1.8` dramatic flare).
    pub root_flare: f64,
    /// Height above ground over which the fluted root flare blends into the trunk (m).
    pub flare_height: f64,
    /// Number of fluted root lobes and surface roots on mature trunks (`0..=8`).
    pub buttress_roots: u8,
    /// Radial fluting depth at the collar (`0.0` smooth circle, `0.48` deep organic valleys).
    pub flute_depth: f64,
    /// Maximum organic trunk sweep/curve as a share of height (`0.0..=0.05`).
    pub trunk_curve: f64,
    /// Trunk twist and gnarled irregularity (`0.0` straight, `1.0` heavily gnarled).
    pub gnarl: f64,
    /// Height fraction where the stem forks into spreading crown leaders (`1.0` = single
    /// central leader like spruce; `0.5..0.78` = decurrent spreading crown like oak/pine).
    pub crown_split: f64,
    /// Lowest trunk-top height fraction the generator may use at the split (the clamp's
    /// floor). Today `0.45` for every shipped species; content authors: `0 <= min <= max <= 1`.
    pub trunk_top_min: f64,
    /// Highest trunk-top height fraction at the split (the clamp's ceiling). Today `0.88`.
    pub trunk_top_max: f64,
    /// Random jitter (± this, in height fraction) added to `crown_split` before the clamp.
    /// Today `0.05`; content authors: `0.0..=0.5`.
    pub trunk_top_jitter: f64,
    /// Crown-split leaders by girth band: (count in band 0, count in band >= 1), each
    /// `0..=4`. `(0, 0)` exactly when `crown_split >= 0.94` (the single-leader early
    /// return, where the counts are unused); otherwise both counts are >= 1.
    pub leader_count: (u8, u8),
    /// Secondary branch fork lateral spread (`0.0` none, `0.65` wide forked limbs).
    pub fork_spread: f64,
    /// Primary branch gravity droop (`> 0` droops downward; `< 0` sweeps upward).
    pub branch_droop: f64,
    /// Upward tip phototropism lift near branch ends (`0.0..=0.6`).
    pub tip_lift: f64,
    /// Botanical leaf/needle card pattern rendered by the foliage shader.
    pub leaf_shape: LeafShape,
    /// Characteristic botanical spray card size (m) at mature scale (`0.55..1.5`).
    pub leaf_card_size: f64,
    /// Foliage spray density multiplier (`0.6` airy, `1.4` dense).
    pub leaf_density: f64,
    /// Per-tree foliage tint & brightness variation (`0.0..=0.28`).
    pub color_variation: f64,
}
