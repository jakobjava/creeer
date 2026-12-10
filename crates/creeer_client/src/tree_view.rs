//! The trees about the player, as this client grows them (G1.7, G3.1, ADR-0031):
//! standing trees render as 100% data-driven procedural whole-tree GPU instances (continuous
//! fluted trunks, surface roots, multi-level curved branches, and alpha-cutout botanical
//! leaf-spray cards) with silky-smooth complementary Bayer 4×4 dithered LOD cross-fades.
//! Felled stumps, actively notched stems, and felled/debarked logs render seamlessly in place.

use crate::physics_sandbox::PhysicsSnapshot;
use crate::tree_draw::{
    Placing, TreeInstance, branches, felled_stem, standing_cut_stem, standing_tone,
};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::Kind;
use creeer_physics::world::shape::StaticShape;
use creeer_sim::scatter::Cell;
use creeer_sim::trees::{Forest, Part, Standing, Tree};
use creeer_terrain::Terrain;
use std::collections::BTreeMap;
use std::sync::Arc;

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

/// The trees near the camera.
#[derive(Debug)]
pub struct TreeView {
    forest: Arc<Forest>,
    cells: BTreeMap<Cell, Vec<Standing>>,
    centre: DVec3,
    edits: (u64, usize),
    grown: BTreeMap<u64, Tree>,
    felled: BTreeMap<(u16, u64, u64), Tree>,
    eye: DVec3,
    /// Last `(avatar_pos, felled_count)` at which static trunk collision boxes were pushed.
    trunks_at: (DVec3, usize),
}

fn felled_key(p: &creeer_net::entity::TreePart) -> (u16, u64, u64) {
    (p.species, p.seed, p.dbh.to_bits())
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
            felled: BTreeMap::new(),
            eye: DVec3::ZERO,
            trunks_at: (DVec3::splat(f64::NAN), usize::MAX),
        })
    }

    /// Keeps grown the trees of the felled parts `c` knows, and only those.
    pub fn keep_felled(&mut self, c: &creeer_server::Connection) {
        let parts: Vec<&creeer_net::entity::TreePart> = (c.kinds.values())
            .filter_map(|k| match k {
                Kind::Tree(p) => Some(p),
                _ => None,
            })
            .collect();
        let keys: std::collections::BTreeSet<_> = parts.iter().map(|p| felled_key(p)).collect();
        self.felled.retain(|k, _| keys.contains(k));
        for p in parts {
            if let Some(species) = self.forest.species.get(usize::from(p.species)) {
                (self.felled.entry(felled_key(p)))
                    .or_insert_with(|| Tree::grow(species, p.seed, p.dbh));
            }
        }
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

    /// The forest definition (species, placement).
    pub fn forest(&self) -> &Forest {
        &self.forest
    }

    /// Looks up standing tree `id` among currently loaded cells and returns `(Standing, Tree)`.
    pub fn find_standing(&self, id: u64) -> Option<(Standing, Tree)> {
        let standing = self
            .cells
            .values()
            .flatten()
            .find(|t| t.id == id)
            .copied()?;
        let tree = self
            .grown
            .get(&id)
            .cloned()
            .unwrap_or_else(|| self.forest.grow(&standing));
        Some((standing, tree))
    }

    /// Draws standing procedural trees with smooth Bayer LOD cross-fades, plus notched/felled
    /// stems and felled log parts.
    pub fn draw(&self, out: &mut PhysicsSnapshot, c: &creeer_server::Connection) {
        let eye = self.eye;
        for t in self.cells.values().flatten() {
            let d = (t.base - eye).length();
            if d > DRAWN {
                continue;
            }
            let species = &self.forest.species[usize::from(t.species)];
            let cut_info = c.trees.get(&t.id);
            let felled = cut_info.filter(|cut| cut.felled).map(|cut| cut.z);
            let has_solid_notch = cut_info.is_some_and(|cut| !cut.felled && !cut.solid.is_empty());
            if felled.is_none() && !has_solid_notch {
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

            let stem = Tree::stem_only(species, t.dbh);
            let tree = self.grown.get(&t.id).unwrap_or(&stem);
            let to = felled.unwrap_or(tree.height);
            let lean_turn =
                creeer_sim::trees::spine::mesh_turn(t.turn, t.seed, species.form.trunk_curve)
                    * DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
            let at = Placing {
                place: |p: DVec3| t.base + lean_turn * p,
                turn: lean_turn,
                species: t.species,
                key: t.id,
            };
            standing_cut_stem(out, tree, to, &at);
        }
        let poses = c.poses();
        for (id, kind) in &c.kinds {
            let (Kind::Tree(p), Some(pose)) = (kind, poses.get(id).copied()) else {
                continue;
            };
            let Some(species) = self.forest.species.get(usize::from(p.species)) else {
                continue;
            };
            let part = Part {
                species: p.species,
                seed: p.seed,
                dbh: p.dbh,
                from: p.from,
                to: p.to,
                cut: p.cut.clone(),
            };
            let grown;
            let tree = match self.felled.get(&felled_key(p)) {
                Some(t) => t,
                None => {
                    grown = Tree::grow(species, p.seed, p.dbh);
                    &grown
                }
            };
            let (centre, turn) = (p.centre, pose.orientation);
            let at = Placing {
                place: |q: DVec3| pose.position + turn * (q - centre),
                turn,
                species: p.species,
                key: u64::from(id.0) << 20,
            };
            felled_stem(out, tree, (p.from, p.to), &at, 0.0);
            branches(out, tree, &part, &at, species, true, eye);
        }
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
            // The grown tree when cached (within GROW_NEAR, where aiming happens), else the
            // straight reference stem: both carry centreline rings to aim along.
            let grown;
            let tree: &Tree = match self.grown.get(&t.id) {
                Some(g) => g,
                None => {
                    grown = Tree::stem_only(species, t.dbh);
                    &grown
                }
            };
            let stem = tree;
            let top =
                (c.trees.get(&t.id).filter(|cut| cut.felled)).map_or(stem.height, |cut| cut.z);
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
            for &(a, b, ra, rb) in &stem_segments(stem) {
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

    /// The trunks within `radius` of `p` as boxes, the felled ones' stumps.
    pub fn trunks(&self, c: &creeer_server::Connection, p: DVec3, radius: f64) -> Vec<StaticShape> {
        let felled: BTreeMap<u64, f64> = (c.trees.values())
            .filter(|t| t.felled)
            .map(|t| (t.id, t.z))
            .collect();
        let near: BTreeMap<u64, &Standing> = (self.forest.cells_near(p, radius).iter())
            .filter_map(|cell| self.cells.get(cell))
            .flatten()
            .filter(|t| (t.base - p).length() <= radius + 1.0)
            .map(|t| (t.id, t))
            .collect();
        creeer_server::world::trees::trunk_shapes(&self.forest, near.into_values(), &felled)
    }
}

/// A tree's aim segments: consecutive centreline rings (centre, end radii), extended above
/// the trunk limb on its spine samples (analytic taper there, past a crown split).
fn stem_segments(tree: &Tree) -> Vec<(DVec3, DVec3, f64, f64)> {
    let mut pts: Vec<(DVec3, f64)> = tree
        .stem_rings
        .iter()
        .map(|r| (r.centre, r.radius))
        .collect();
    let last_z = pts.last().map_or(f64::NEG_INFINITY, |(c, _)| c.z);
    for &p in &tree.spine_points {
        if p.z > last_z && p.z <= tree.height {
            pts.push((p, tree.radius(p.z).max(0.008)));
        }
    }
    if pts.len() < 2 {
        pts.push((DVec3::new(0.0, 0.0, tree.height), 0.008));
    }
    pts.windows(2)
        .map(|w| (w[0].0, w[1].0, w[0].1, w[1].1))
        .collect()
}

/// Ray `o + t·d` (unit `d`, tree frame) against one tapered centreline segment `a → b`:
/// the infinite-cylinder quadratic at the mean radius, refined once at the hit's radius.
/// Returns `(t, height)` with the height at the clamped axial point.
fn segment_hit(o: DVec3, d: DVec3, a: DVec3, b: DVec3, ra: f64, rb: f64) -> Option<(f64, f64)> {
    let axis = b - a;
    let len = axis.length();
    if len < 1e-9 {
        return None;
    }
    let u = axis / len;
    let w0 = o - a;
    let dv = d - u * d.dot(u);
    let wv = w0 - u * w0.dot(u);
    let solve = |r: f64| -> Option<f64> {
        let (qa, qb, qc) = (dv.dot(dv), 2.0 * dv.dot(wv), wv.dot(wv) - r * r);
        if qa < 1e-12 {
            return None;
        }
        let disc = qb * qb - 4.0 * qa * qc;
        if disc < 0.0 {
            return None;
        }
        let t = (-qb - disc.sqrt()) / (2.0 * qa);
        (t >= 0.0).then_some(t)
    };
    let t0 = solve(0.5 * (ra + rb))?;
    let s0 = ((o + d * t0 - a).dot(u)).clamp(0.0, len);
    let t = solve(ra + (rb - ra) * (s0 / len)).unwrap_or(t0);
    let s = ((o + d * t - a).dot(u)).clamp(0.0, len);
    // The hit must land on the segment (a hair of slack for the radius refinement).
    if ((o + d * t - a).dot(u) - s).abs() > 0.05 * len + 0.02 {
        return None;
    }
    Some((t, (a + u * s).z))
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
    let variation = species.form.color_variation.clamp(0.0, 0.35) as f32;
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
        trees.keep_felled(c);
        if let Some(avatar) = c.avatar() {
            let felled_count = c.trees.values().filter(|t| t.felled).count();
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
