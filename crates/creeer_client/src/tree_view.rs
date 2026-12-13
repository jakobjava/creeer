//! The trees about the player, as this client grows them (G1.7, G3.1, ADR-0031):
//! standing trees render as 100% data-driven procedural whole-tree GPU instances (continuous
//! fluted trunks, surface roots, multi-level curved branches, and alpha-cutout botanical
//! leaf-spray cards) with silky-smooth complementary Bayer 4×4 dithered LOD cross-fades.
//! Felled stumps, actively notched stems, and down/debarked logs render seamlessly in place.

use crate::physics_sandbox::PhysicsSnapshot;
use crate::tree_aim::{aim_points, segment_hit};
use crate::tree_draw::{Mass, TreeInstance, standing_tone};
use creeer_math::glam::{DQuat, DVec3};
use creeer_physics::world::shape::StaticShape;
use creeer_sim::scatter::Cell;
use creeer_sim::trees::{Forest, Standing, Tree};
use creeer_terrain::Terrain;
use std::collections::BTreeMap;
use std::sync::Arc;

#[path = "tree_view_member.rs"]
mod member;

/// How far from the camera trees are drawn (m), with smooth overlapping Bayer cross-fade bands.
const DRAWN: f64 = 225.0;
const FAR_OUT: f64 = 190.0;
const LOD0_OUT: f64 = 36.0;
const LOD0_END: f64 = 46.0;
const LOD1_OUT: f64 = 74.0;
const LOD1_END: f64 = 92.0;
/// Only nearby trees that may be chopped need full CPU branch skeletons kept ready.
const GROW_NEAR: f64 = 16.0;
/// The camera moves this far before cells are gathered again (m).
const REGATHER: f64 = 12.0;

/// Decoded branch solids by (entity, piece id): spec bytes and the body
/// decoded from them.
type BranchSolidCache = BTreeMap<(u32, u32), (Vec<u8>, Option<Arc<creeer_sim::solid::SolidBody>>)>;

/// The trees near the camera.
#[derive(Debug)]
pub struct TreeView {
    forest: Arc<Forest>,
    cells: BTreeMap<Cell, Vec<Standing>>,
    centre: DVec3,
    edits: (u64, usize),
    grown: BTreeMap<u64, Tree>,
    /// Decoded down branch solids for foliage, by (entity, piece id) with
    /// the spec bytes they were decoded from: a spec change re-decodes once,
    /// not every frame.
    branch_solids: std::cell::RefCell<BranchSolidCache>,
    eye: DVec3,
    /// Last `(avatar_pos, felled_count)` at which static trunk collision boxes were pushed.
    trunks_at: (DVec3, usize),
}

impl TreeView {
    /// For `terrain`, from the packs; none if they have no trees.
    pub fn new(terrain: &Terrain) -> Option<Self> {
        let spawn = creeer_server::world::spawn_point(terrain);
        let clearing = creeer_server::world::trees::SPAWN_CLEARING;
        let forest = Forest::from_data(&crate::content::data(), terrain).ok()?;
        let forest = forest.with_clearing(spawn, clearing);
        Some(Self {
            forest: Arc::new(forest),
            cells: BTreeMap::new(),
            centre: DVec3::ZERO,
            edits: (u64::MAX, 0),
            grown: BTreeMap::new(),
            branch_solids: std::cell::RefCell::new(BTreeMap::new()),
            eye: DVec3::ZERO,
            trunks_at: (DVec3::splat(f64::NAN), usize::MAX),
        })
    }

    /// Keeps the cells about the camera at `eye`, growing only very close trees for chopping.
    pub fn update(&mut self, terrain: &Terrain, eye: DVec3, edits: (u64, usize)) {
        self.eye = eye;
        if edits != self.edits {
            self.cells.clear();
            self.edits = edits;
        }
        if self.cells.is_empty() || (eye - self.centre).length() > REGATHER {
            self.centre = eye;
            let near = self.forest.cells_near(eye, DRAWN + REGATHER);
            let keep: std::collections::BTreeSet<Cell> = near.iter().copied().collect();
            self.cells.retain(|c, _| keep.contains(c));
            for cell in near {
                (self.cells.entry(cell)).or_insert_with(|| self.forest.in_cell(terrain, cell));
            }
        }
        let forest = &self.forest;
        let standing: Vec<&Standing> = self
            .cells
            .values()
            .flatten()
            .filter(|t| (t.base - eye).length() <= GROW_NEAR)
            .collect();
        self.grown
            .retain(|id, _| standing.iter().any(|t| t.id == *id));
        for t in standing {
            self.grown.entry(t.id).or_insert_with(|| forest.grow(t));
        }
    }

    /// Draws standing procedural trees with smooth Bayer LOD cross-fades, plus notched/down
    /// stems and down log parts.
    #[allow(clippy::cast_possible_truncation)] // colour variation to the instance word
    pub fn draw(&self, out: &mut PhysicsSnapshot, c: &creeer_server::Connection) {
        let eye = self.eye;
        for t in self.cells.values().flatten() {
            let d = (t.base - eye).length();
            if d > DRAWN {
                continue;
            }
            let species = &self.forest.species[usize::from(t.species)];
            let cut_info = c.trees.get(&t.id);
            let down = cut_info.filter(|cut| cut.down).map(|cut| cut.z);
            let has_solid_notch = cut_info.is_some_and(|cut| !cut.down && !cut.solid.is_empty());
            if down.is_none() && !has_solid_notch {
                emit_standing_tree(out, t, species, d);
                continue;
            }
            if has_solid_notch {
                let stem = Tree::stem_only(species, t.dbh);
                let tree = self.grown.get(&t.id).unwrap_or(&stem);
                let cz = cut_info.map_or(0.8, |cut| cut.z);
                crate::tree_draw::notched_tree_upper(out, t, tree, species, cz, eye);
                continue;
            }

            // Felled: the stump is its severed solid, drawn by `SolidView` from the
            // `TreeCut.solid` bytes (notch faces and all); the falling stem and branches
            // are solids of their own. No rod span is drawn here any more.
            let _ = down;
        }
        // Foliage on born branch solids: clusters hang on the branch's own pith,
        // posed with its body, in its tree's leaf material (its seed rides the
        // solid). A compound crown's branches are its pieces: each hangs at
        // the entity pose composed with the piece's local pose.
        let poses = c.poses();
        for (id, kind) in &c.kinds {
            let (creeer_net::entity::Kind::Solid(sol), Some(pose)) = (kind, poses.get(id).copied())
            else {
                continue;
            };
            self.emit_piece_foliage(
                out,
                *id,
                id.0,
                &sol.spec,
                sol.foliage_seed,
                pose,
                DVec3::ZERO,
                DQuat::IDENTITY,
                eye,
            );
            for piece in &sol.pieces {
                self.emit_piece_foliage(
                    out,
                    *id,
                    piece.id,
                    &piece.spec,
                    piece.foliage_seed,
                    pose,
                    piece.local_pos,
                    piece.local_turn,
                    eye,
                );
            }
        }
        self.branch_solids
            .borrow_mut()
            .retain(|(entity, _), _| c.kinds.contains_key(&creeer_net::entity::EntityId(*entity)));
    }

    /// Hangs one piece's foliage clusters at its composed pose (entity pose
    /// with the piece's local pose), in its tree's leaf material.
    #[allow(clippy::too_many_arguments)]
    fn emit_piece_foliage(
        &self,
        out: &mut PhysicsSnapshot,
        entity: creeer_net::entity::EntityId,
        piece_id: u32,
        spec: &[u8],
        seed: Option<u64>,
        pose: creeer_net::interp::Pose,
        local_pos: DVec3,
        local_turn: DQuat,
        eye: DVec3,
    ) {
        let Some(seed) = seed else {
            return;
        };
        let Some(solid) = self.branch_solid(entity, piece_id, spec) else {
            return;
        };
        let Some(species_idx) = self
            .forest
            .species
            .iter()
            .position(|s| s.wood == solid.material)
        else {
            return;
        };
        let species = &self.forest.species[species_idx];
        let mass = if species.crown.outline == creeer_sim::trees::species::Outline::Cone {
            Mass::Tier
        } else {
            Mass::Clump
        };
        crate::solid_foliage::emit_branch_foliage(
            out,
            pose.position + pose.orientation * local_pos,
            pose.orientation * local_turn,
            &solid.pith,
            seed,
            u16::try_from(species_idx).unwrap_or(u16::MAX),
            species.form.color_variation.clamp(0.0, 0.35) as f32,
            mass,
            eye,
        );
    }

    /// The decoded branch solid for `(entity, piece)` at `spec`, decoded once
    /// per spec bytes (the foliage loop runs every frame).
    fn branch_solid(
        &self,
        entity: creeer_net::entity::EntityId,
        piece_id: u32,
        spec: &[u8],
    ) -> Option<Arc<creeer_sim::solid::SolidBody>> {
        let mut cache = self.branch_solids.borrow_mut();
        let key = (entity.0, piece_id);
        if let Some((bytes, body)) = cache.get(&key)
            && bytes.as_slice() == spec
        {
            return body.clone();
        }
        let body = crate::solid_view::decode_solid(spec).map(Arc::new);
        cache.insert(key, (spec.to_vec(), body.clone()));
        body
    }

    /// The standing tree the ray from `origin` along unit `dir` meets first within `length`
    /// (m): its id, the height up its stem and how far along the ray.
    pub fn aim(
        &self,
        c: &creeer_server::Connection,
        origin: DVec3,
        dir: DVec3,
        length: f64,
    ) -> Option<(Standing, f64, f64)> {
        let mut best: Option<(Standing, f64, f64)> = None;
        for t in self.cells.values().flatten() {
            if (t.base - origin).length() > length + 30.0 {
                continue;
            }
            let species = &self.forest.species[usize::from(t.species)];
            // A down tree's stump offers no strike: the server refuses it, so it is
            // never named here (the stump itself is drawn, and aimed at as ground).
            if c.trees.get(&t.id).is_some_and(|cut| cut.down) {
                continue;
            }
            // Only the grown tree (cached within GROW_NEAR of the camera, far beyond
            // reach): its bowed centreline is the drawn trunk. A straight reference
            // stem would aim beside a bowed trunk, so ungrown trees are not aimed at.
            let Some(stem) = self.grown.get(&t.id) else {
                continue;
            };
            let top = stem.height;
            // Raycast in the tree's actual leaned frame, segment by centreline segment, so
            // aiming matches the visible curved trunk (the skeleton's own rings).
            let lean_turn =
                creeer_sim::trees::spine::mesh_turn(t.turn, t.seed, species.form.trunk_curve)
                    * DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
            let (o, d) = (
                lean_turn.conjugate() * (origin - t.base),
                lean_turn.conjugate() * dir,
            );
            let mut hit: Option<(f64, f64)> = None;
            let mut prev: Option<(DVec3, f64)> = None;
            for (centre, radius) in aim_points(stem) {
                let seg = prev.map(|p| (p.0, centre, p.1, radius));
                prev = Some((centre, radius));
                let Some((a, b, ra, rb)) = seg else { continue };
                if let Some((s, z)) = segment_hit(o, d, a, b, ra, rb)
                    && s <= length
                    && (0.0..top).contains(&z)
                    && hit.is_none_or(|(bs, _)| s < bs)
                {
                    hit = Some((s, z));
                }
            }
            if let Some((s, z)) = hit
                && s >= 0.0
                && best.is_none_or(|b| s < b.2)
            {
                best = Some((*t, z, s));
            }
        }
        best
    }

    /// The standing tree about the camera at least `dbh` thick (m) nearest `p`, if any.
    pub fn nearest(&self, p: DVec3, dbh: f64) -> Option<Standing> {
        (self.cells.values().flatten())
            .filter(|t| t.dbh >= dbh)
            .min_by(|a, b| (a.base - p).length().total_cmp(&(b.base - p).length()))
            .copied()
    }

    /// Standing tree `id`, if its cell is about the camera; and the forest.
    pub fn standing(&self, id: u64) -> Option<(Standing, &Forest)> {
        let t = self.cells.values().flatten().find(|t| t.id == id)?;
        Some((*t, &self.forest))
    }

    /// A word for standing tree `t` (its girth), never its species and never how far it is
    /// cut: the notch is there to be seen, not totalled (LAWS.md law 8, ADR-0053).
    pub fn name(&self, t: &Standing) -> String {
        format!("tree, {:.0} cm thick", t.dbh * 100.0)
    }

    /// The trunks within `radius` of `p` as boxes, the down ones' stumps.
    pub fn trunks(&self, c: &creeer_server::Connection, p: DVec3, radius: f64) -> Vec<StaticShape> {
        let down: BTreeMap<u64, f64> = (c.trees.values())
            .filter(|t| t.down)
            .map(|t| (t.id, t.z))
            .collect();
        let near: BTreeMap<u64, &Standing> = (self.forest.cells_near(p, radius).iter())
            .filter_map(|cell| self.cells.get(cell))
            .flatten()
            .filter(|t| (t.base - p).length() <= radius + 1.0)
            .map(|t| (t.id, t))
            .collect();
        creeer_server::world::trees::trunk_shapes(&self.forest, near.into_values(), &down)
    }
}

/// Emits 1 (or 2 complementary Bayer cross-fading) procedural whole-tree instance(s).
#[allow(clippy::cast_possible_truncation)]
fn emit_standing_tree(
    out: &mut PhysicsSnapshot,
    t: &Standing,
    species: &creeer_sim::trees::Species,
    d: f64,
) {
    let variant = creeer_sim::trees::spine::variant_of(species, t.dbh, t.seed);
    let turn = creeer_sim::trees::spine::mesh_turn(t.turn, t.seed, species.form.trunk_curve);
    let tone = standing_tone(t.seed);
    let variation = crate::tree_draw::tree_variation(species);
    let dbh = t.dbh as f32;
    let height = species.height_at(t.dbh) as f32;

    let mut push = |lod: u8, fade: f32| {
        out.trees.push(TreeInstance {
            base: t.base,
            turn,
            dbh,
            height,
            species: t.species,
            variant,
            lod,
            tone,
            fade,
            variation,
        });
    };

    if d < LOD0_OUT {
        push(0, 1.0);
    } else if d < LOD0_END {
        let u = ((d - LOD0_OUT) / (LOD0_END - LOD0_OUT)) as f32;
        push(0, 0.5 * (1.0 - u));
        push(1, 0.5 + 0.5 * u);
    } else if d < LOD1_OUT {
        push(1, 1.0);
    } else if d < LOD1_END {
        let u = ((d - LOD1_OUT) / (LOD1_END - LOD1_OUT)) as f32;
        push(1, 0.5 * (1.0 - u));
        push(2, 0.5 + 0.5 * u);
    } else if d < FAR_OUT {
        push(2, 1.0);
    } else {
        let u = ((d - FAR_OUT) / (DRAWN - FAR_OUT)).clamp(0.0, 1.0) as f32;
        push(2, 0.5 * (1.0 - u));
    }
}

impl crate::planet_view::PlanetView {
    /// The trees about the camera at `camera`, and the trunks about the avatar for its
    /// prediction, as the server lays them (`world::trees::TRUNKS_NEAR_PLAYER`).
    pub fn update_trees(&mut self, camera: DVec3) {
        let Some(trees) = self.trees.as_mut() else {
            return;
        };
        let c = &self.session.connection;
        trees.update(
            &self.terrain,
            camera,
            (c.edits_generation, c.edits.log().len()),
        );
        if let Some(avatar) = c.avatar() {
            let felled_count = c.trees.values().filter(|t| t.down).count();
            let moved = (avatar.position - trees.trunks_at.0).length_squared() > 4.0;
            if !trees.trunks_at.0.is_finite() || moved || trees.trunks_at.1 != felled_count {
                let near = creeer_server::world::trees::TRUNKS_NEAR_PLAYER;
                let trunks = trees.trunks(c, avatar.position, near);
                self.session.connection.set_statics(trunks);
                if let Some(trees) = self.trees.as_mut() {
                    trees.trunks_at = (avatar.position, felled_count);
                }
            }
        }
    }
}
