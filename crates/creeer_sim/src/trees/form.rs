//! Data-driven organic tree morphology and botanical foliage traits (`flora/trees.ron`).

use serde::Deserialize;

/// Botanical leaf/needle card pattern rendered by the foliage shader (`flora/trees.ron`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub enum LeafShape {
    /// Layered feathery conifer needle sprays along drooping woody shoots (spruce, fir).
    NeedleSpray,
    /// Radiating airy needle-fan tufts clustered near branch tips (pine).
    NeedleTuft,
    /// Airy serrated ovate leaf twigs with sky gaps & visible petioles (birch, beech).
    #[default]
    Broadleaf,
    /// Deeply lobed oak/maple-style leaf clusters on gnarled twigs (oak).
    LobedLeaf,
}

/// Data-driven organic trunk, root, branching, and foliage form (`flora/trees.ron`, G3.1).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeForm {
    /// Root-collar flare multiplier at ground level (`1.0` straight, `1.8` dramatic flare).
    #[serde(default = "default_root_flare")]
    pub root_flare: f64,
    /// Height above ground over which the fluted root flare blends into the trunk (m).
    #[serde(default = "default_flare_height")]
    pub flare_height: f64,
    /// Number of fluted root lobes and surface roots on mature trunks (`0..=8`).
    #[serde(default = "default_buttress_roots")]
    pub buttress_roots: u8,
    /// Radial fluting depth at the collar (`0.0` smooth circle, `0.48` deep organic valleys).
    #[serde(default = "default_flute_depth")]
    pub flute_depth: f64,
    /// Maximum organic trunk sweep/curve as a share of height (`0.0..=0.05`).
    #[serde(default = "default_trunk_curve")]
    pub trunk_curve: f64,
    /// Trunk twist and gnarled irregularity (`0.0` straight, `1.0` heavily gnarled).
    #[serde(default = "default_gnarl")]
    pub gnarl: f64,
    /// Height fraction where the stem forks into spreading crown leaders (`1.0` = single
    /// central leader like spruce; `0.5..0.78` = decurrent spreading crown like oak/pine).
    #[serde(default = "default_crown_split")]
    pub crown_split: f64,
    /// Secondary branch fork lateral spread (`0.0` none, `0.65` wide forked limbs).
    #[serde(default = "default_fork_spread")]
    pub fork_spread: f64,
    /// Primary branch gravity droop (`> 0` droops downward; `< 0` sweeps upward).
    #[serde(default = "default_branch_droop")]
    pub branch_droop: f64,
    /// Upward tip phototropism lift near branch ends (`0.0..=0.6`).
    #[serde(default = "default_tip_lift")]
    pub tip_lift: f64,
    /// Botanical leaf/needle card pattern rendered by the foliage shader.
    #[serde(default)]
    pub leaf_shape: LeafShape,
    /// Characteristic botanical spray card size (m) at mature scale (`0.55..1.5`).
    #[serde(default = "default_leaf_card_size")]
    pub leaf_card_size: f64,
    /// Foliage spray density multiplier (`0.6` airy, `1.4` dense).
    #[serde(default = "default_leaf_density")]
    pub leaf_density: f64,
    /// Per-tree foliage tint & brightness variation (`0.0..=0.28`).
    #[serde(default = "default_color_variation")]
    pub color_variation: f64,
}

fn default_root_flare() -> f64 {
    1.55
}
fn default_flare_height() -> f64 {
    1.55
}
fn default_buttress_roots() -> u8 {
    5
}
fn default_flute_depth() -> f64 {
    0.34
}
fn default_trunk_curve() -> f64 {
    0.016
}
fn default_gnarl() -> f64 {
    0.35
}
fn default_crown_split() -> f64 {
    0.66
}
fn default_fork_spread() -> f64 {
    0.52
}
fn default_branch_droop() -> f64 {
    0.10
}
fn default_tip_lift() -> f64 {
    0.24
}
fn default_leaf_card_size() -> f64 {
    0.95
}
fn default_leaf_density() -> f64 {
    1.0
}
fn default_color_variation() -> f64 {
    0.16
}

impl Default for TreeForm {
    fn default() -> Self {
        Self {
            root_flare: default_root_flare(),
            flare_height: default_flare_height(),
            buttress_roots: default_buttress_roots(),
            flute_depth: default_flute_depth(),
            trunk_curve: default_trunk_curve(),
            gnarl: default_gnarl(),
            crown_split: default_crown_split(),
            fork_spread: default_fork_spread(),
            branch_droop: default_branch_droop(),
            tip_lift: default_tip_lift(),
            leaf_shape: LeafShape::Broadleaf,
            leaf_card_size: default_leaf_card_size(),
            leaf_density: default_leaf_density(),
            color_variation: default_color_variation(),
        }
    }
}
