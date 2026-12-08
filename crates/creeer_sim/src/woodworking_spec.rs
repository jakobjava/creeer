//! Data-driven schema for `data/woodworking.ron` (G3.1 Phase 4).

use crate::items::{Bulk, Piece};
use serde::Deserialize;

/// Path of the woodworking config in the data packs.
pub const PATH: &str = "woodworking.ron";

/// Primary lumber breakdown operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operation {
    /// Split (rive) along the grain (stone/axe) or rip-saw (saw) into flat planks.
    Rive,
    /// Hew the four curved sides off a round log into a rectangular square beam/timber.
    Hew,
    /// Shave a debarked log or pole down into a true cylindrical axle/shaft.
    Shave,
    /// Cut thick wide cog-slab blanks suitable for clamping in the carving jig.
    Slab,
}

/// Physical tool tier for woodworking (matched from tool hardness/kind, never hardcoded names).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolTier {
    Stone,
    MetalAxe,
    MetalSaw,
    PoweredSaw,
}

/// Per-tier speed, yield, and kerf parameters from `data/woodworking.ron`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct TierSpec {
    pub label: String,
    pub work_efficiency: f64,
    pub yield_share: f64,
    pub min_plank_thickness: f64,
    pub kerf_m: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Tiers {
    pub stone: TierSpec,
    pub metal_axe: TierSpec,
    pub metal_saw: TierSpec,
    pub powered_saw: TierSpec,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct RiveSpec {
    pub work_j_per_m2: f64,
    pub min_radius: f64,
    pub max_planks: usize,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct HewSpec {
    pub work_j_per_m2: f64,
    pub min_radius: f64,
    pub square_ratio: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ShaveSpec {
    pub work_j_per_m2: f64,
    pub min_radius: f64,
    pub radius_keep: f64,
    pub max_shaft_radius: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SlabSpec {
    pub work_j_per_m2: f64,
    pub min_radius: f64,
    pub slab_thickness: f64,
    pub min_slab_length: f64,
    pub max_slab_length: f64,
}

/// Full data-driven woodworking specification (`data/woodworking.ron`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Woodworking {
    pub default_cleave: f64,
    pub species_cleave: Vec<(String, f64)>,
    pub tiers: Tiers,
    pub rive: RiveSpec,
    pub hew: HewSpec,
    pub shave: ShaveSpec,
    pub slab: SlabSpec,
}

/// Physical wood stock being broken down.
#[derive(Clone, Debug)]
pub enum Stock {
    /// A debarked round log or pole (length along axis, mean radius, exact mass, wood id, density).
    Log {
        length: f64,
        radius: f64,
        mass: f64,
        material: String,
        density: f64,
    },
    /// A rectangular sawn/hewn beam or billet (`size = [length, height, width]`, exact mass).
    Beam {
        size: [f64; 3],
        mass: f64,
        material: String,
        density: f64,
    },
}

impl Stock {
    pub fn material(&self) -> &str {
        match self {
            Self::Log { material, .. } | Self::Beam { material, .. } => material,
        }
    }

    pub fn mass(&self) -> f64 {
        match self {
            Self::Log { mass, .. } | Self::Beam { mass, .. } => *mass,
        }
    }

    pub fn density(&self) -> f64 {
        match self {
            Self::Log { density, .. } | Self::Beam { density, .. } => *density,
        }
    }

    /// Approximate cut thickness (m) used by the powered circular saw to track through-cut depth.
    pub fn cut_depth(&self) -> f64 {
        match self {
            Self::Log { radius, .. } => 2.0 * *radius,
            Self::Beam { size, .. } => size[1].min(size[2]).max(0.03),
        }
    }
}

/// Result of completing a primary lumber breakdown operation (exact mass conserved).
#[derive(Clone, Debug)]
pub struct Breakdown {
    pub pieces: Vec<Piece>,
    pub chips: Option<Bulk>,
    pub work_joules: f64,
}
