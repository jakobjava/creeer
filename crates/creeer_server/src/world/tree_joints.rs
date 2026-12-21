//! Fastened to standing trees (G2.9, ADR-0033): a part (or a built structure) touching a
//! standing tree's trunk is lashed, pegged or nailed to it as to another part. The tree is the
//! other member: its wood the species' living wood, as thick as its stem there, its axis where
//! the joint runs to. It does not bend (a limit): the joint is held fast to the world on the
//! tree's axis (`Structure::fix_to`), as a post's soil springs are to the ground beside it.
//!
//! So nothing about it is kept beyond the structure: a node held fast on a tree's axis is a
//! joint to that tree, through saves, pieces falling apart and nodes put in. When the tree is
//! down its joints above the cut let go, and what they held falls.

use super::building::{NEAR, TOUCHING};
use super::*;
use creeer_building::fasteners::{Fastener, side};
use creeer_building::law::Placement;
use creeer_math::glam::DQuat;
use creeer_physics::structure::{ImplicitSolver, Scheme};
use creeer_sim::trees::{Forest, Standing, Tree};

/// How far back of the contact station the stem chord's entry cast starts (m), and how far it
/// may run: past any trunk's far side.
const CHORD_BACK: f64 = 10.0;
const CHORD_MAX: f64 = 20.0;
/// The least sliced chord a fastener may meet (m): below it there is no stem there.
const CHORD_MIN: f64 = 1e-6;

/// How near a tree's axis a node held fast must lie to be fixed to it (m): it is put there and
/// never moves, so only rounding stands between.
const ON_AXIS: f64 = 1e-4;
/// How far beyond its round stem's radius a point may lie and be on a trunk (m).
const SLACK: f64 = 0.02;
/// A touch on a trunk is across it: its normal within 60° of level in the tree's frame (the
/// ground's is along the stem).
const ACROSS: f64 = 0.5;
/// How far about a point the trees whose trunks may reach it are looked for (m): the cells go
/// by direction from the planet's centre, and a stem leans a little.
const ABOUT: f64 = 2.0;

/// What a part touches to be fastened to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Touched {
    Part(EntityId),
    Stem(creeer_net::entity::EntityId),
}

/// The points of segments `a` and `b` nearest each other (Ericson, *Real-Time Collision
/// Detection*, 5.1.9).
fn nearest(a: (DVec3, DVec3), b: (DVec3, DVec3)) -> (DVec3, DVec3) {
    let (d1, d2) = (a.1 - a.0, b.1 - b.0);
    let r = a.0 - b.0;
    let (aa, ee, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    let (c, bb) = (d1.dot(r), d1.dot(d2));
    let denominator = aa * ee - bb * bb;
    // Parallel: any point of a will do; its first.
    let mut s = if denominator > 1e-12 * aa * ee {
        ((bb * f - c * ee) / denominator).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = (bb * s + f) / ee;
    if t < 0.0 {
        t = 0.0;
        s = (-c / aa).clamp(0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = ((bb - c) / aa).clamp(0.0, 1.0);
    }
    (a.0 + d1 * s, b.0 + d2 * t)
}

/// Tree `t`'s leaned stem turn in `forest`: the one transform its rooted stem
/// piece stands at (GS-9), so fastenings measure to the trunk that is walked
/// into, aimed at and struck.
pub(super) fn leaned_of(forest: &Forest, t: &Standing) -> DQuat {
    let species = &forest.species[usize::from(t.species)];
    creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve)
}

/// The point of standing tree `t`'s grown centreline at height `z` (m up the stem), in
/// the world: the skeleton centreline the render draws and the rooted stem stands on,
/// in its leaned frame at `t.base`.
pub(super) fn axis_at(t: &Standing, stem: &Tree, z: f64, leaned: DQuat) -> DVec3 {
    t.base + leaned * stem.centreline_at(z)
}

/// The height up standing tree `t`'s axis of point `p`, if `p` lies on it.
pub(super) fn on_axis(forest: &Forest, t: &Standing, p: DVec3) -> Option<f64> {
    let stem = forest.grow(t);
    let local = leaned_of(forest, t).conjugate() * (p - t.base);
    let aside = (local.truncate() - stem.centreline_at(local.z).truncate()).length();
    (aside < ON_AXIS && local.z > 0.0).then_some(local.z)
}

impl ServerWorld {
    /// How thick standing tree `root`'s stem piece is along `way` at the contact station
    /// `station` (m): the chord of the stem solid itself sliced along the fastener axis
    /// there (GS-12), read from its cells, never a fixed trunk thickness.
    pub(super) fn stem_thickness_along(
        &self,
        solid: &creeer_sim::solid::SolidBody,
        root: EntityId,
        station: DVec3,
        way: DVec3,
    ) -> Result<f64, String> {
        let Some((origin, turn)) = self.piece_world_pose(root) else {
            return Err("its stem piece is gone".into());
        };
        let inv = turn.conjugate();
        let w = way.normalize_or(DVec3::Z);
        let local_w = inv * w;
        let s = inv * (station - origin);
        let back = s - local_w * CHORD_BACK;
        let forth = s + local_w * CHORD_BACK;
        let Some(enter) = solid.raycast(back, local_w, CHORD_MAX) else {
            return Err("not beside its stem".into());
        };
        let Some(exit) = solid.raycast(forth, -local_w, CHORD_MAX) else {
            return Err("not beside its stem".into());
        };
        let along = (exit.point - enter.point).dot(local_w);
        if along <= CHORD_MIN {
            return Err("not beside its stem".into());
        }
        Ok(along)
    }
}

impl ServerWorld {
    /// The trees (standing or down to their stumps) whose cells lie about `p`.
    fn trees_about(&self, p: DVec3) -> Vec<Standing> {
        let Some(forest) = self.trees.forest.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for cell in forest.cells_near(p, ABOUT) {
            match self.trees.cells.get(&cell) {
                Some(trees) => out.extend_from_slice(trees),
                None => out.extend(forest.in_cell(&self.terrain, cell)),
            }
        }
        out
    }

    /// The standing tree whose trunk point `p` is on (its round segments as laid, on its
    /// skeleton centreline as drawn), above its foot: the tree and its grown stem.
    pub(super) fn trunk_at(&self, p: DVec3) -> Option<(Standing, Tree)> {
        let forest = self.trees.forest.as_ref()?;
        (self.trees_about(p).into_iter())
            .filter(|t| !self.trees.down.contains_key(&t.id))
            .filter_map(|t| {
                let stem = forest.grow(&t);
                let local = leaned_of(forest, &t).conjugate() * (p - t.base);
                if !(0.05..stem.height).contains(&local.z) {
                    return None;
                }
                let across = (local - stem.centreline_at(local.z)).length();
                let r = stem.surface_radius(local.z);
                (across <= r + SLACK).then_some((t, stem, across))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(t, stem, _)| (t, stem))
    }

    /// The standing tree's trunk part `part` touches nearest `at`, and where: the point of the
    /// round stem facing the part's axis where it comes nearest the stem's. (A touch's own point
    /// is no guide: a pole's side face leaning on a trunk's box presses at its patch's middle,
    /// found 0.8 m down from the pole's top that touched.)
    pub(super) fn touching_tree(
        &self,
        part: EntityId,
        at: DVec3,
    ) -> Result<(creeer_net::entity::EntityId, DVec3), String> {
        let i = self.index(part).ok_or("that part is gone")?;
        let axes = self.part_axes(part)?;
        if self.trees.forest.is_none() {
            return Err("nothing touches it there to fasten to".into());
        }
        let mut trees: Vec<(Standing, Tree)> = Vec::new();
        for t in self.world.touching(i, TOUCHING).iter().filter(|t| {
            // Fixed geometry, or the rooted compound body the trunk is now (GS-9).
            t.other
                .is_none_or(|(o, _)| self.is_rooted_root(self.ids[o]))
        }) {
            if let Some((tree, stem)) = self.trunk_at(t.point)
                && t.normal.dot(tree.turn * DVec3::Z).abs() < ACROSS
                && trees.iter().all(|(s, _)| s.id != tree.id)
            {
                trees.push((tree, stem));
            }
        }
        let mut best: Option<(creeer_net::entity::EntityId, DVec3, f64)> = None;
        let forest = self.trees.forest.as_ref().expect("trees checked above");
        for (tree, stem) in &trees {
            let leaned = leaned_of(forest, tree);
            // The stem's axis as its centreline polyline (sampled every half metre): a
            // crooked trunk's chord can stand decimetres off its mid-height centreline,
            // and the touch point must be taken from the trunk as drawn.
            let mut spans: Vec<(f64, f64)> = Vec::new();
            let mut z0 = 0.05;
            while z0 < stem.height {
                let z1 = (z0 + 0.5).min(stem.height);
                spans.push((z0, z1));
                z0 = z1;
            }
            for &part_axis in &axes {
                for &(za, zb) in &spans {
                    let stem_axis = (
                        axis_at(tree, stem, za, leaned),
                        axis_at(tree, stem, zb, leaned),
                    );
                    let (p, q) = nearest(part_axis, stem_axis);
                    let z = (leaned.conjugate() * (q - tree.base)).z;
                    let on_axis = axis_at(tree, stem, z, leaned);
                    let r = stem.surface_radius(z);
                    let on = on_axis + (p - on_axis).normalize_or_zero() * r;
                    let far = (on - at).length();
                    if far < NEAR && best.is_none_or(|b| far < b.2) {
                        let root = self.trees.rooted.get(&tree.id).copied();
                        if let Some(root) = root {
                            best = Some((root, on, far));
                        }
                    }
                }
            }
        }
        best.map(|(id, on, _)| (id, on))
            .ok_or_else(|| "nothing touches it there to fasten to".into())
    }

    /// The axes of part `part`'s members (one, if it is not built yet).
    fn part_axes(&self, part: EntityId) -> Result<Vec<(DVec3, DVec3)>, String> {
        if let Some(g) = self.part_geometry(part)? {
            return Ok(vec![(g.part.start, g.part.end)]);
        }
        let s = &self.world.bodies[self.index(part).ok_or("it is gone")?].structure;
        Ok((0..s.element_count())
            .filter_map(|e| s.member(e))
            .map(|(a, b, _)| (s.position[a], s.position[b]))
            .collect())
    }

    /// What part `part` touches nearest `at` to be fastened to (another part or a standing
    /// tree), and the point between them.
    pub(super) fn touching_any(
        &self,
        part: EntityId,
        at: DVec3,
    ) -> Result<(Touched, DVec3), String> {
        let near = |p: DVec3| (p - at).length();
        match (self.touching_part(part, at), self.touching_tree(part, at)) {
            (Ok((_, p)), Ok((tree, q))) if near(q) < near(p) => Ok((Touched::Stem(tree), q)),
            (Ok((id, p)), _) => Ok((Touched::Part(id), p)),
            (Err(_), Ok((tree, q))) => Ok((Touched::Stem(tree), q)),
            (Err(e), Err(_)) => Err(e),
        }
    }

    /// The part touching the standing tree's trunk at `at` nearest it (G2.9: the crosshair on
    /// the trunk, not the part).
    pub(super) fn part_at_trunk(&self, at: DVec3) -> Result<EntityId, String> {
        let (tree, _) = self.trunk_at(at).ok_or("no tree's trunk there")?;
        (self.world.bodies.iter().enumerate())
            .filter(|(i, b)| {
                self.players[*i].is_none()
                    && (b.shapes.iter()).any(|(n, sh)| {
                        (b.structure.position[*n] - at).length() < sh.bounding_radius() + NEAR
                    })
            })
            .filter_map(|(i, _)| {
                let id = self.ids[i];
                let (t, q) = self.touching_tree(id, at).ok()?;
                (self.trees.rooted.get(&tree.id) == Some(&t)).then(|| (id, (q - at).length()))
            })
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(id, _)| id)
            .ok_or_else(|| "nothing touches the trunk there to fasten".into())
    }

    /// Fastens part `part` to standing tree `tree` where it touches it at `point`, with one of
    /// `fastener` driven through the part into the tree (or a lashing round both): the joint
    /// from the part's member there to the tree's axis, held fast to the world.
    pub(super) fn fasten_to_stem(
        &mut self,
        part: EntityId,
        root: creeer_net::entity::EntityId,
        point: DVec3,
        fastener: &Fastener,
    ) -> Result<(), String> {
        // Its solver made anew whether the joint is made or refused: the node put in where it
        // touches changes the structure (refused after it, the next step fell over, G2.10).
        let tree = self
            .solids
            .stems
            .get(&root)
            .copied()
            .ok_or("that tree is gone")?;
        let rooted = self
            .ensure_rooted(tree)
            .ok_or("that tree is not materialised")?;
        self.make_built(part)?;
        let c = self.crossing(
            None,
            part,
            super::building::crossing::Against::Stem(root),
            point,
        )?;
        let law = self.crossing_law(&c, fastener, (1, 0.0))?;
        let i = self.index(part).ok_or("it is gone")?;
        let root_i = self.index(rooted).expect("rooted");
        let count = self.world.bodies[i].structure.element_count();
        let (node, _, _) = self.node_at(part, point, 0..count)?;
        let p = self.world.bodies[i].structure.position[node];
        let (standing2, stem2) = self.standing(tree).ok_or("that tree is down")?;
        let forest2 = Arc::clone(self.trees.forest.as_ref().ok_or("no trees")?);
        let leaned2 = leaned_of(&forest2, &standing2);
        let z2 = (leaned2.conjugate() * (p - standing2.base)).z;
        let axis = axis_at(
            &standing2,
            &stem2,
            z2.clamp(0.05, stem2.height - 1e-9),
            leaned2,
        );
        let ground = {
            let body = &mut self.world.bodies[i];
            let ground = body.structure.ground_node(axis);
            body.structure.join(ground, node, &law);
            body.structure
                .set_support(ground, creeer_physics::structure::Support::Free);
            ground
        };
        {
            let body = &mut self.world.bodies[i];
            body.solver = ImplicitSolver::new(&body.structure, Scheme::Newmark, DT, 1);
            body.wake();
        }
        let tie = creeer_physics::world::joint::Joint::new(
            &self.world,
            ((i, ground), Some((root_i, 0))),
            (axis, DVec3::X, DVec3::Y),
            creeer_physics::world::joint::Kind::Fixed,
        );
        let mut tie = tie;
        tie.collide = true;
        self.world.join(tie);
        if let Some(r) = self.building.built.get_mut(&part) {
            r.woods
                .resize(self.world.bodies[i].structure.element_count(), None);
        }
        Ok(())
    }

    /// Where a joint of `fastener` from part `part` (made a structure) to standing tree `tree`
    /// at `point` goes: the part's node there, the point on the tree's axis it runs to, its law.
    pub(super) fn tree_joint(
        &mut self,
        part: EntityId,
        tree: u64,
        point: DVec3,
        fastener: &Fastener,
    ) -> Result<(usize, DVec3, creeer_physics::structure::JointLaw), String> {
        let (standing, stem) = self.standing(tree).ok_or("that tree is down")?;
        let forest = Arc::clone(self.trees.forest.as_ref().ok_or("no trees")?);
        let root = self
            .ensure_rooted(tree)
            .ok_or("that tree is not materialised")?;
        let solid = self
            .solids
            .bodies
            .get(&root)
            .cloned()
            .ok_or("its stem piece is gone")?;
        self.make_built(part)?;
        let i = self.index(part).ok_or("it is gone")?;
        let count = self.world.bodies[i].structure.element_count();
        let (node, e, thick) = self.node_at(part, point, 0..count)?;
        let p = self.world.bodies[i].structure.position[node];
        let leaned = leaned_of(&forest, &standing);
        let z = (leaned.conjugate() * (p - standing.base)).z;
        if !(0.05..stem.height).contains(&z) {
            return Err("not beside its stem".into());
        }
        let axis = axis_at(&standing, &stem, z, leaned);
        let between = (p - axis).length();
        let record = self.building.built.get(&part).ok_or("no record")?;
        let mine = (record.woods.get(e).cloned().flatten()).ok_or("a joint is no part")?;
        let sa = side(self.wood(&mine)?, thick)?;
        // The stem piece's own material, as thick as it is along the fastener at the contact
        // station: sliced from the stem solid itself (GS-12), never a fixed trunk thickness.
        let way = (axis - p).normalize_or(DVec3::Z);
        let station = point;
        let thick_stem = self.stem_thickness_along(&solid, root, station, way)?;
        let sb = side(self.wood(&solid.material)?, thick_stem)?;
        let at = Placement {
            count: 1,
            spread: 0.0,
            contact: thick.min(thick_stem) * thick.min(thick_stem),
        };
        let materials = self.building.materials.as_ref().ok_or("no materials")?;
        let law = fastener.law(materials, (&sa, &sb), &at, between)?;
        Ok((node, axis, law))
    }

    /// The tree (standing or a stump) a node held fast at `p` is fixed to, if any.
    pub(super) fn tree_holding(&self, p: DVec3) -> Option<u64> {
        let forest = self.trees.forest.as_ref()?;
        (self.trees_about(p).iter())
            .find(|t| on_axis(forest, t, p).is_some())
            .map(|t| t.id)
    }

    /// The built structure with a joint fixed to the standing tree whose trunk `at` is on, the
    /// part's end of that joint nearest `at`.
    pub(super) fn joint_to_tree_near(&self, at: DVec3) -> Result<EntityId, String> {
        let (tree, _) = self.trunk_at(at).ok_or("no tree's trunk there")?;
        let forest = self.trees.forest.as_ref().expect("trees");
        (self.building.built.keys())
            .filter_map(|&id| {
                let i = self.index(id)?;
                let s = &self.world.bodies[i].structure;
                (0..s.element_count())
                    .filter_map(|e| s.joint_ends(e))
                    .filter(|(a, _)| {
                        (s.held_fast(*a) || self.tied_tree(i, *a).is_some())
                            && on_axis(forest, &tree, s.position[*a]).is_some()
                    })
                    .map(|(_, b)| (s.position[b] - at).length())
                    .fold(None, |m: Option<f64>, d| Some(m.map_or(d, |m| m.min(d))))
                    .map(|d| (id, d))
            })
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(id, _)| id)
            .ok_or_else(|| "nothing is fastened to the tree there".into())
    }
}

impl ServerWorld {
    /// The standing tree body `index`'s node `node` is fastened to, if its ground end is tied
    /// to that tree's rooted stem (GS-12): the tie a fastener's Fixed joint makes.
    pub(super) fn tied_tree(
        &self,
        index: usize,
        node: usize,
    ) -> Option<creeer_net::entity::EntityId> {
        for j in self.world.joints() {
            let side = if j.a == (index, node) {
                j.b
            } else if j.b == Some((index, node)) {
                Some(j.a)
            } else {
                continue;
            };
            let Some((bi, _)) = side else { continue };
            let root = self.ids[bi];
            if self.trees.rooted_anchors.contains_key(&root) {
                return Some(root);
            }
        }
        None
    }
}
