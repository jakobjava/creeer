//! Server-owned editable compound-convex solids (`creeer_sim::solid`, ADR-0046):
//! promotion, hull budgeting, bond-component splitting, `SolidSpec` bytes.

use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_physics::world::joint::{Joint, Kind as JointKind};
use creeer_sim::items::{Bulk, Form, Item};
use creeer_sim::solid::{
    FaceSurface, STEM_GEN, STEM_SIDES, SolidBase, SolidBody, SolidCut, StemRing,
};
use std::collections::BTreeMap;

/// A node bond: a branch solid joined to its stem solid at the branch's base (the tree's
/// own junction, Leonardo's rule in matter form). The branch's foliage rides here as mass
/// (ARCHITECTURE §1.4): while bonded it is part of the branch body's mass, and when the
/// bond severs it is laid as loose `Bulk` where the piece falls. Anchors are in each
/// body's own solid-local frame, remapped by every commit that recentres them.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct NodeBond {
    pub(super) stem: EntityId,
    pub(super) branch: EntityId,
    /// Foliage still riding this bond (kg).
    pub(super) foliage_kg: f64,
    /// The junction in the stem solid's local frame (m).
    pub(super) stem_local: DVec3,
    /// The junction in the branch solid's local frame (m).
    pub(super) branch_local: DVec3,
    /// Junction break stress (Pa): the branch wood's bending strength along its own
    /// grain (`f_m_par` — a branch base is a cantilever that fails in bending, not by
    /// axial pull at the stem angle; that sizing tore 97% of bonds on landing, measured
    /// in the ADR-0046 addendum). Infinite where no material law is loaded (no invented
    /// strength, LAWS 2). Judged as σ = |F|/A + |M|/W over the base section.
    pub(super) break_stress: f64,
    /// Consecutive ticks this bond's junction stress has exceeded `break_stress`
    /// (runtime only, not saved): sustained overload tears fibres; a single-tick
    /// rigid-body impact spike resets once load settles below strength.
    pub(super) over_ticks: u32,
    /// The branch base radius the section (A, W) is sized on (m).
    pub(super) base_radius: f64,
    /// Effective aerodynamic drag area carried at this bond (m²): the branch's
    /// foliage share of its crown's still-air outline area times the species'
    /// crown drag, scaled by the sim's fixed drag coefficient so the sim's
    /// `F = ½·AIR·C_d·drag_area·|v|²` (creeer_sim::solid::bonds_load
    /// `compound_load`) reproduces the species' own
    /// `F = ½·AIR·drag·outline_area·|v|²` (trees.rs `wind_on_crown`) exactly.
    /// Wind takes hold at the branch piece's centre; zero where the bond
    /// carries no foliage or drag geometry (a bare structural piece).
    pub(super) drag_area: f64,
}

/// A compound's cached measures for the severance tick (root frame):
/// total mass (kg, wood + bonded foliage), centre of mass (m), and per piece
/// (root first) its solid id and revision (the freshness fingerprint), its
/// mass including any bonded foliage (kg), its centre (m), and its AABB
/// (lo, hi; m) — rebuilt whenever a piece's revision moves.
#[derive(Clone, Debug)]
#[allow(dead_code)] // total_mass is read by the cache equality test
pub(super) struct CompoundCache {
    pub(super) total_mass: f64,
    pub(super) centre_root: DVec3,
    pub(super) inertia_root: creeer_math::glam::DMat3,
    pub(super) pieces: Vec<(EntityId, u32, f64, DVec3, DVec3, DVec3)>,
}

/// Cached merged collision hulls and exact local mass properties of one
/// compound piece in its root frame.
#[derive(Clone, Debug)]
pub(super) struct CachedPieceHulls {
    pub(super) revision: u32,
    pub(super) pos: DVec3,
    pub(super) turn: DQuat,
    pub(super) cap: usize,
    pub(super) mass: f64,
    pub(super) centroid: DVec3,
    pub(super) inertia: creeer_math::glam::DMat3,
    pub(super) hulls: Vec<creeer_physics::world::hull::Hull>,
}

/// A solid as it is drawn: encoded spec bytes, revision, sRGB colour, foliage
/// seed, and the compound's other pieces as clients are told them.
pub(super) type DrawnSolid = (
    Vec<u8>,
    u32,
    Option<[u8; 3]>,
    Option<u64>,
    Vec<creeer_net::entity::SolidPiece>,
);

/// Server-owned runtime state for editable compound-convex solids.
#[derive(Debug, Default)]
pub(super) struct Solids {
    /// Dynamic rigid bodies whose geometry is an editable [`SolidBody`]
    /// (rooted standing stems included: they are compounds like any other,
    /// keyed by their root entity in `Trees::rooted`).
    pub(super) bodies: BTreeMap<EntityId, SolidBody>,
    /// Stem entities of felled trees, by the tree they fell from (their fragments inherit
    /// the tag when a blow parts them).
    pub(super) stems: BTreeMap<EntityId, u64>,
    /// Node bonds joining branch solids to their stems, sorted by (stem, branch).
    /// A bonded crown is one compound body: the stem piece is its root (its
    /// solid id is the entity id) and each branch piece rides in the root's
    /// frame at [`Solids::piece_pose`]; severing a bond splits the compound.
    pub(super) bonds: Vec<NodeBond>,
    /// Non-root compound pieces by solid id: (root solid id, piece origin in
    /// the root piece's frame (m), piece turn from its own frame). Root pieces
    /// (every single solid, and each compound's stem) have no entry: their
    /// root is themselves. A piece's world pose is its root's composed with
    /// this pose (`piece_world_pose`).
    pub(super) piece_pose: BTreeMap<EntityId, (EntityId, DVec3, DQuat)>,
    /// Each compound root's body velocity and spin at the last severance tick
    /// (m/s, rad/s): the acceleration the bond loads are judged from is their
    /// change over a tick. Runtime only, never saved.
    pub(super) prev_motion: BTreeMap<EntityId, (DVec3, DVec3)>,
    /// Per-compound caches for the severance tick, built when the compound's
    /// body is built and refreshed whenever a piece's revision moved: sums
    /// and per-piece centres/AABBs in the root frame, so a tick's bond loads
    /// are arithmetic on numbers, never a re-measure of every solid.
    pub(super) compound_cache: BTreeMap<EntityId, CompoundCache>,
    /// Per-piece merged collision hulls cached in the compound's root frame
    /// (`centre = 0`), keyed by `(revision, rel_pos, rel_turn, cap)`: compound
    /// rebuilds after a cut or severance shift unchanged pieces' hulls via
    /// `Hull::about(centre)` in microseconds instead of re-running Quickhull
    /// over every piece. Runtime only, dropped when a piece leaves.
    pub(super) piece_hulls: BTreeMap<EntityId, CachedPieceHulls>,
    /// Branch solids' foliage: entity → the seed of the tree it grew from (its leaf
    /// material's tone). Fragments of a split inherit it; stems never carry one.
    pub(super) foliage: BTreeMap<EntityId, u64>,
    /// A two-point tool's first setting placement (avatar → held entity,
    /// datum body, the stored prick point in that body's frame): the
    /// second placement on a prick sets the legs' opening from the two
    /// stored datums, read in the world at the second placement so a
    /// nudged body carries its datum with it (research §4 step 5).
    /// Runtime only.
    pub(super) pair_datums: BTreeMap<EntityId, (EntityId, EntityId, DVec3)>,
    /// Staged promotions (C6): (solid, frame alignment) applied at commit.
    pub(super) pending: BTreeMap<EntityId, (SolidBody, DQuat)>,
    /// Per-cut messages to tell (rule e): (entity, revision, encoded cut).
    pub(super) cut_notes: Vec<(EntityId, u32, Vec<u8>)>,
    /// Each player's working stance at a measured surface (the bench view,
    /// ADR 00XX): transient, per player, changing no physics state.
    pub(super) stances:
        std::collections::BTreeMap<EntityId, (EntityId, creeer_sim::bench_top::BenchTop)>,
    /// Stances changed since their players were told: (avatar, its new stance).
    pub(super) stance_notes: Vec<(EntityId, Option<creeer_net::message::StanceView>)>,
}

mod build;
mod commit;
mod commit_compound;
mod commit_root;
mod compound;
mod hinge;
mod load;
#[cfg(test)]
#[path = "tick_budget_tests.rs"]
mod tick_budget_tests;
mod winkler;
mod winkler_math;
pub(super) use build::{
    PIECE_HULLS, body_for_compound, body_for_solid, body_for_solid_capped, compound_mass,
    compound_pieces, encode_cut, encode_solid,
};
pub(super) use hinge::notch_opening_from_cells;

impl Solids {
    /// Drops far solids' recipe-cells caches (rule d; rebuilds on touch).
    pub(super) fn drop_far_caches(&mut self, near: &std::collections::HashSet<EntityId>) {
        for (id, solid) in &mut self.bodies {
            if !near.contains(id) {
                solid.drop_cache();
            }
        }
    }
}

impl ServerWorld {
    /// Drops far solids' derived caches (see `Solids::drop_far_caches`).
    pub fn drop_far_solid_caches(&mut self, near: &std::collections::HashSet<EntityId>) {
        self.solids.drop_far_caches(near);
    }
}

impl ServerWorld {
    /// Encoded `SolidSpec`, revision, colour and foliage seed for body `id`, if a solid.
    pub(super) fn solid_drawn(&self, id: EntityId) -> Option<DrawnSolid> {
        // A rooted standing stem (or stump) emits no solid mesh (GS-9): the
        // procedural trunk (standing) and the `TreeCut` stump bytes (down) are
        // its one drawing until GS-10's wire replicates the compound itself.
        if self.is_rooted_root(id) {
            return None;
        }
        let solid = self.solids.bodies.get(&id)?;
        let colour = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.colour_for_solid(solid));
        let foliage_seed = self.solids.foliage.get(&id).copied();
        let pieces = self.compound_drawn_pieces(id);
        Some((
            encode_solid(solid),
            solid.revision,
            colour,
            foliage_seed,
            pieces,
        ))
    }

    /// `id`'s solid pith axis points (body-local), if it is a solid body.
    pub(crate) fn solid_pith(&self, id: EntityId) -> Option<Vec<DVec3>> {
        self.solids.bodies.get(&id).map(|s| s.pith.clone())
    }

    /// The compound pieces of root `id` as clients are told them: every
    /// non-root piece's shape and its pose in the entity (body) frame —
    /// origin at the compound centre of mass, axes the root piece's. Empty
    /// for a single solid.
    fn compound_drawn_pieces(&self, id: EntityId) -> Vec<creeer_net::entity::SolidPiece> {
        let pieces = build::compound_pieces(&self.solids, id);
        if pieces.len() < 2 {
            return Vec::new();
        }
        let Some((_, centre, _)) = build::compound_mass(&self.solids, id, &pieces) else {
            return Vec::new();
        };
        pieces
            .iter()
            .skip(1)
            .filter_map(|(pid, pos, turn)| {
                let solid = self.solids.bodies.get(pid)?;
                Some(creeer_net::entity::SolidPiece {
                    id: pid.0,
                    spec: encode_solid(solid),
                    revision: solid.revision,
                    foliage_seed: self.solids.foliage.get(pid).copied(),
                    local_pos: *pos - centre,
                    local_turn: (*turn).normalize(),
                })
            })
            .collect()
    }

    /// Whether `id` carries sawable timber matter: a grain solid, a built
    /// member with a grain part solid, or a loose solid wood piece. GS-13:
    /// bonded branches no longer refuse a stem here (nor anywhere on the
    /// saw path) -- the crowned stem is ordinary workable matter through
    /// the one handler, and this gate only asks whether grain-bearing
    /// matter stands behind the entity.
    pub(super) fn is_sawable_timber(&self, id: EntityId) -> bool {
        if let Some(solid) = self.solids.bodies.get(&id) {
            return solid.grain.is_some();
        }
        // A built member's timber is its part solid (GS-5: the handler
        // resolves it there, so a powered saw can be presented with it).
        if let Some(parts) = self.building.part_solids.get(&id) {
            return parts.iter().any(|p| p.solid.grain.is_some());
        }
        if let Some(Item::Piece(piece, inside)) = self.items.bodies.get(&id)
            && inside.is_empty()
            && piece.wall == 0.0
            && self
                .items
                .densities
                .as_ref()
                .is_some_and(|d| d.is_wood(&piece.material))
        {
            return true;
        }
        false
    }

    /// Removes registry entries promotion supersedes (commit only).
    fn finish_promotion(&mut self, id: EntityId) {
        self.items.bodies.remove(&id);
    }

    /// Stage a loose piece as workable stock before hosting a play scene.
    /// Use the same promotion and physical body as the first real cut.
    pub fn prepare_workpiece(&mut self, id: EntityId) -> Result<(), String> {
        if self.solids.bodies.contains_key(&id) {
            return Ok(());
        }
        let (solid, _) = self
            .ensure_solid(id)
            .ok_or("cannot prepare the workpiece")?;
        self.commit_solid(id, solid, None);
        self.solids
            .bodies
            .contains_key(&id)
            .then_some(())
            .ok_or_else(|| "could not stage the workpiece".into())
    }

    /// Builds `id`'s [`SolidBody`] untouched-world (C6): `(solid, align)`.
    pub(super) fn ensure_solid(&mut self, id: EntityId) -> Option<(SolidBody, DQuat)> {
        if let Some(existing) = self.solids.bodies.get(&id) {
            return Some((existing.clone(), DQuat::IDENTITY));
        }
        if let Some((staged, align)) = self.solids.pending.get(&id) {
            if self.index(id).is_some() {
                return Some((staged.clone(), *align));
            }
            self.solids.pending.remove(&id);
            return None;
        }
        let idx = self.index(id)?;
        if self.world.bodies[idx].structure.is_anchored() {
            return None;
        }
        // Felled stems and branches are born solids (W3-7) and never reach promotion;
        // what remains is the loose `Item::Piece` (wooden block/rod or rock lump), which
        // W3-5/W3-6 still promote on first work — kept working here unchanged.
        let Item::Piece(piece, inside) = self.items.bodies.get(&id)? else {
            return None;
        };
        if !inside.is_empty() || piece.wall > 0.0 {
            return None;
        }
        let is_wood = self
            .items
            .densities
            .as_ref()
            .is_some_and(|d| d.is_wood(&piece.material));
        let (base, grain, align_rot) = match piece.form {
            Form::Block { size } => {
                let g = if is_wood {
                    if size.x >= size.y && size.x >= size.z {
                        Some(DVec3::X)
                    } else if size.y >= size.z {
                        Some(DVec3::Y)
                    } else {
                        Some(DVec3::Z)
                    }
                } else {
                    None
                };
                (
                    SolidBase::Box {
                        half: size * 0.5,
                        surface: if is_wood {
                            FaceSurface::CutWood
                        } else {
                            FaceSurface::Natural
                        },
                    },
                    g,
                    DQuat::IDENTITY,
                )
            }
            Form::Rod { radius, length } => {
                let half_l = 0.5 * length;
                (
                    SolidBase::CurvedStem {
                        rings: vec![
                            StemRing {
                                center: DVec3::new(0.0, 0.0, -half_l),
                                radius: radius.max(0.01),
                            },
                            StemRing {
                                center: DVec3::new(0.0, 0.0, half_l),
                                radius: radius.max(0.01),
                            },
                        ],
                        sides: STEM_SIDES,
                        bark: is_wood,
                        r#gen: STEM_GEN,
                    },
                    is_wood.then_some(DVec3::Z),
                    // Form::Rod runs along +X; CurvedStem runs along +Z.
                    DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2),
                )
            }
            Form::Lump { size } => (
                SolidBase::Lump {
                    half: size * 0.5,
                    surface: FaceSurface::Natural,
                },
                None,
                DQuat::IDENTITY,
            ),
            Form::Ball { radius } => (
                SolidBase::Lump {
                    half: DVec3::splat(radius),
                    surface: FaceSurface::Natural,
                },
                None,
                DQuat::IDENTITY,
            ),
        };
        let mut solid = SolidBody::from_base(base, piece.material.clone(), piece.density, grain);
        if let Some(densities) = self.items.densities.as_ref()
            && let Some(row) = densities.material(&piece.material)
        {
            solid.heat = creeer_sim::heat_state::SolidHeat::born(Some(row));
        }
        // Stage only (C6): item entry/pose/hull stay until a committed cut.
        self.solids.pending.insert(id, (solid.clone(), align_rot));
        Some((solid, align_rot))
    }

    /// The per-cut messages queued since the last send round (rule e).
    pub fn take_cut_notes(&mut self) -> Vec<(EntityId, u32, Vec<u8>)> {
        std::mem::take(&mut self.solids.cut_notes)
    }
}
