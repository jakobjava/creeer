//! What the forge clearing holds: its pieces' ids and the pad's own frame
//! (split from `forge_preview.rs`, which stages them).

use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;

/// Entity ids and local tangent frame of the staged forge clearing.
#[derive(Clone, Debug, PartialEq)]
pub struct ForgeSite {
    pub pad: EntityId,
    pub hearth_floor: EntityId,
    pub wall_back: EntityId,
    pub wall_east: EntityId,
    pub wall_west_back: EntityId,
    pub wall_west_front: EntityId,
    pub charcoal_bed: EntityId,
    pub charcoal_lumps: [EntityId; 3],
    pub crucible: EntityId,
    pub bar_mould: EntityId,
    pub head_mould: EntityId,
    pub copper_ore: EntityId,
    pub iron_ore: EntityId,
    pub tin_ingots: [EntityId; 3],
    pub plank_a: EntityId,
    pub plank_b: EntityId,
    pub bast_cord: EntityId,
    pub leather: EntityId,
    pub nozzle: EntityId,
    pub striker: EntityId,
    pub flint_cobble: EntityId,
    pub tinder: EntityId,
    pub ground: DVec3,
    pub east: DVec3,
    pub north: DVec3,
    pub stand: DVec3,
}

impl ForgeSite {
    /// Converts a pad-local offset `(east, up, north)` (m) into world space.
    pub fn at(&self, x: f64, y: f64, z: f64) -> DVec3 {
        self.ground + self.east * x + self.up() * y + self.north * z
    }

    /// Radial up at the pad centre.
    pub fn up(&self) -> DVec3 {
        self.ground.normalize()
    }

    /// Every raw physical piece staged at the site (excluding the basalt pad).
    pub fn staged_items(&self) -> Vec<(&'static str, EntityId)> {
        vec![
            ("hearth_floor", self.hearth_floor),
            ("wall_back", self.wall_back),
            ("wall_east", self.wall_east),
            ("wall_west_back", self.wall_west_back),
            ("wall_west_front", self.wall_west_front),
            ("charcoal_bed", self.charcoal_bed),
            ("charcoal_lump_0", self.charcoal_lumps[0]),
            ("charcoal_lump_1", self.charcoal_lumps[1]),
            ("charcoal_lump_2", self.charcoal_lumps[2]),
            ("crucible", self.crucible),
            ("bar_mould", self.bar_mould),
            ("head_mould", self.head_mould),
            ("copper_ore", self.copper_ore),
            ("iron_ore", self.iron_ore),
            ("tin_ingot_0", self.tin_ingots[0]),
            ("tin_ingot_1", self.tin_ingots[1]),
            ("tin_ingot_2", self.tin_ingots[2]),
            ("plank_a", self.plank_a),
            ("plank_b", self.plank_b),
            ("bast_cord", self.bast_cord),
            ("leather", self.leather),
            ("nozzle", self.nozzle),
            ("striker", self.striker),
            ("flint_cobble", self.flint_cobble),
            ("tinder", self.tinder),
        ]
    }
}
