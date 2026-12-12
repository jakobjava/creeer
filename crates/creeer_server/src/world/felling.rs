//! Felling (G1.7, ADR-0031 decisions 5 and 6): a player swings at a standing tree; each blow
//! takes out the wood its energy and its edge can (`creeer_sim::trees::chop`), deepening a notch
//! on the side the player stands; when what is left of the stem no longer carries the tree above
//! it (`Tree::at_cut`), that part becomes a rigid body on a hinge where the cut went over, and
//! falls. The hinge lets go when the tree has leant through the notch's opening.

use super::strikes::Aim;
use super::*;
use creeer_math::glam::{DQuat, DVec2};
use creeer_physics::world::hull::Hull;
use creeer_physics::world::joint::{Joint, Kind as JointKind};
use creeer_sim::items::{Bulk, Edge, Item};
use creeer_sim::reach;
use creeer_sim::trees::{Cut, Part, Tree, chop, spine};

/// Wood chips lie loose, about a third solid; their pieces are a few centimetres.
const CHIPS_SOLID: f64 = 0.35;
const CHIP: f64 = 0.03;

impl ServerWorld {
    /// Avatar `by` strikes standing tree `tree` at the aimed point `target.at`, along
    /// their look `look` (its swing begun at the world's tick `started`): the point and
    /// the way are locked with the swing, as `Aim::Body` locks a body's point, so the
    /// blow lands where the crosshair pointed (the user, 2026-12-11). Reach is judged at
    /// that point by the one law the client offers by (`reach::within`); whether the
    /// point is on the stem, the blow's own cast against the stem solid decides.
    pub(super) fn strike_tree(
        &mut self,
        by: EntityId,
        tree: u64,
        target: &creeer_net::message::Target,
        look: DVec3,
        started: f64,
    ) -> Result<(), String> {
        let ready = self.ready_to_swing(by, started, false)?;
        if !target.at.is_finite() || !look.is_finite() || look.length_squared() <= 0.0 {
            return Err("an aim that is not finite".into());
        }
        let (standing, grown) = self.standing(tree).ok_or("no tree stands there")?;
        let species = &self
            .trees
            .forest
            .as_ref()
            .ok_or("no tree stands there")?
            .species[usize::from(standing.species)];
        let leaned =
            spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
        let local = leaned.conjugate() * (target.at - standing.base);
        // The stem solid starts at the ground (0 m) and the client names from there too:
        // the flared foot is on the stem, as it is offered.
        if !(0.0..grown.height).contains(&local.z) {
            return Err("not on its stem".into());
        }
        let i = self.index(by).ok_or("no such avatar")?;
        let centre = self.world.bodies[i].structure.position[0];
        let up = character::plumb(&self.world, centre);
        if !reach::within(centre, up, target.at) {
            let far = (target.at - reach::hands(centre, up)).length();
            return Err(format!("{far:.1} m away: out of reach"));
        }
        self.begin_swing(
            by,
            ready,
            Aim::Tree(tree, target.at, look.normalize()),
            target.at,
        );
        Ok(())
    }

    /// The cutting edge of a swing's locked head (W3-4: the held entity's head
    /// piece, locked at the swing's start), if it has one.
    pub(super) fn held_edge(&self, locked: &super::locked_head::LockedHead) -> Option<Edge> {
        locked.edge()
    }

    /// Tree `tree` goes over at `cut`, on its hinge (the middle of its edge in the cut's plane,
    /// and the way it goes; none: nothing was left): the part above a body, held there by a
    /// hinge joint across the way it goes, as hinge wood guides a falling tree. The notch's wood
    /// lies as chips beside the stump (it came out of the standing tree, scenery).
    pub(super) fn fell(
        &mut self,
        tree: u64,
        (standing, grown): (&creeer_sim::trees::Standing, &Tree),
        cut: &Cut,
        hinge: Option<(DVec2, DVec2)>,
    ) {
        let part = Part {
            species: standing.species,
            seed: standing.seed,
            dbh: standing.dbh,
            from: cut.z,
            to: grown.height,
            cut: Vec::new(),
        };
        let (_, centre) = grown.above(cut.z);
        let (pivot, toward) =
            hinge.unwrap_or((DVec2::ZERO, centre.truncate().normalize_or(DVec2::X)));
        let hull = grown.notched_hull(&part, pivot, toward);
        self.trees.cuts.remove(&tree);
        self.trees.felled.insert(tree, cut.z);
        self.trees.log.push(tree);
        // What was fastened to it above the cut lets go (G2.9).
        self.let_go_of_tree(standing, cut.z);
        let wood = cut.removed() * grown.density;
        let stump = standing.base + standing.turn * DVec3::new(0.0, 0.0, cut.z);
        self.lay_chips(&part, wood, stump);
        let wood_id = self.trees.forest.as_ref().map_or_else(String::new, |f| {
            f.species[usize::from(standing.species)].wood.clone()
        });
        let Some(body) = part_body(
            grown,
            &part,
            &hull,
            (standing.base, standing.turn),
            &wood_id,
            self.items.densities.as_ref(),
        ) else {
            return;
        };
        let id = self.add_unlifted(body);
        self.trees.parts.insert(id, part);
        // The fallen trunk's own box goes; its stump's stays.
        self.lay_trunks();
        if hinge.is_none() {
            return;
        }
        let i = self.index(id).expect("just added");
        let at = stump + standing.turn * pivot.extend(0.0);
        let across = DVec3::new(-toward.y, toward.x, 0.0);
        let (axis, reference) = (standing.turn * across, standing.turn * DVec3::Z);
        let joint = Joint::new(
            &self.world,
            ((i, 0), None),
            (at, axis, reference),
            JointKind::Hinge { range: None },
        );
        self.world.join(joint);
        self.trees.hinged.insert(id);
    }

    /// `wood` kg of chips of `part`'s wood laid at `at`.
    pub(super) fn lay_chips(&mut self, part: &Part, wood: f64, at: DVec3) {
        let Some(forest) = self.trees.forest.as_ref() else {
            return;
        };
        let species = &forest.species[usize::from(part.species)];
        if wood <= 0.0 {
            return;
        }
        let chips = Item::Bulk(Bulk {
            mass: wood,
            composition: vec![(species.wood.clone(), 1.0)],
            temperature: 288.15,
            specific_heat: 2700.0,
            grain: CHIP,
            bulk_density: CHIPS_SOLID * species.density,
            phase_fraction_solid: 1.0,
        });
        let up = character::plumb(&self.world, at);
        self.lay(chips, at, DQuat::from_rotation_arc(DVec3::Z, up));
    }

    /// Handles blows on a felled `TreePart` that still carries branches: limbs nearby branches,
    /// or bucks the stem preserving crown biomass on the branch-bearing upper piece (once all
    /// branches are limbed, returns `None` so unified `ContactWork` promotes the clean log to a
    /// full editable `SolidBody`!).
    pub(super) fn try_limb_or_buck_crowned(
        &mut self,
        by: EntityId,
        id: EntityId,
        (at, way): (DVec3, DVec3),
        (energy, locked): (f64, &super::locked_head::LockedHead),
    ) -> Option<f64> {
        let part = self.trees.parts.get(&id)?.clone();
        let forest = self.trees.forest.clone()?;
        let tree = forest.grow_part(&part)?;
        if tree.kept(&part).is_empty() {
            return None;
        }
        let species = &forest.species[usize::from(part.species)];
        let i = self.index(id)?;
        let s = &self.world.bodies[i].structure;
        let (position, turn) = (s.position[0], s.orientation[0]);
        let (_, centre, _) = tree.part_mass(&part);
        let local = centre + turn.conjugate() * (at - position);
        let z = local.z.clamp(part.from, part.to);
        let spacing = species.branching.spacing;
        let volume = chop::chopped(energy, self.held_edge(locked), species.across);
        if volume <= 0.0 {
            self.note(by, "it only bruised the bark: nothing sharp".into());
            return Some(0.0);
        }
        let node_idx = (0..tree.nodes.len())
            .filter(|&k| {
                let n = &tree.nodes[k];
                n.z >= part.from
                    && n.z < part.to
                    && part.off(k) < n.branches.len()
                    && (n.z - z).abs() <= spacing
            })
            .min_by(|a, b| {
                let d = |k: usize| (tree.nodes[k].z - z).abs();
                d(*a).total_cmp(&d(*b))
            });
        let Some(node_idx) = node_idx else {
            // Bucking below/away from remaining branches: accumulate cut and split cleanly,
            // preserving exact crown mass on the upper piece!
            let from_dir = turn.conjugate() * -way;
            let azimuth = creeer_math::det::atan2(from_dir.y, from_dir.x);
            let cut = self.trees.bucks.entry(id).or_insert_with(|| Cut::at(z));
            cut.chop(azimuth, volume);
            let cut = cut.clone();
            let r = tree.radius(cut.z);
            let whole = std::f64::consts::PI * r * r;
            let left = creeer_sim::trees::section::Section::cut(r, &cut.notches(r))
                .map_or(0.0, |s| s.area);
            if left > 0.02 * whole {
                // Not through yet: no note totals the cut (LAWS 8: no percentages —
                // the kerf deepening is what is seen).
                return Some(volume);
            }
            let kerf_mass = cut.removed() * tree.density;
            let (start, width) = crown_kerf(&tree, &part, cut.z, kerf_mass);
            let mut chips = tree.stem_exact(start, start + width).0;
            let mut pieces = Vec::new();
            for (from, to) in [(part.from, start), (start + width, part.to)] {
                let p = Part {
                    from,
                    to,
                    ..part.clone()
                };
                if to - from >= 0.02 {
                    pieces.push(p);
                } else {
                    chips += tree.part_mass(&p).0;
                }
            }
            let chip_at = position + turn * (DVec3::new(0.0, 0.0, start + 0.5 * width) - centre);
            self.lay_chips(&part, chips, chip_at);
            self.replace_tree_part(id, &part, &tree, pieces);
            self.note(by, "cut through".into());
            return Some(volume);
        };
        let progress = self.trees.limbing.entry(id).or_insert((node_idx, 0.0));
        if progress.0 != node_idx {
            *progress = (node_idx, 0.0);
        }
        progress.1 += volume;
        let node = &tree.nodes[node_idx];
        let order = Tree::cut_order(node);
        let mut off = part.off(node_idx);
        let mut came = Vec::new();
        while let Some(&b) = order.get(off) {
            let branch = &node.branches[b];
            let need = chop::notch_volume(branch.radius, 2.0 * branch.radius);
            if progress.1 < need {
                break;
            }
            progress.1 -= need;
            off += 1;
            came.push(*branch);
        }
        if came.is_empty() {
            self.note(by, "a cut into a branch".into());
            return Some(volume);
        }
        let mut limbed = part.clone();
        limbed.cut.resize(tree.nodes.len(), 0);
        limbed.cut[node_idx] = u8::try_from(off).unwrap_or(u8::MAX);
        let density = tree.density;
        for b in &came {
            let radius = (b.mass() / (density * std::f64::consts::PI * b.length)).sqrt();
            let piece = creeer_sim::items::Piece::solid(
                &species.wood,
                density,
                creeer_sim::items::Form::Rod {
                    radius,
                    length: b.length,
                },
            );
            let middle = DVec3::new(0.0, 0.0, node.z) + b.direction() * (0.5 * b.length);
            let world_at = position + turn * (middle - centre);
            let up = character::plumb(&self.world, world_at);
            let along = turn * b.direction();
            let flat = (along - up * along.dot(up)).normalize_or(up.any_orthonormal_vector());
            let frame = DQuat::from_mat3(&creeer_math::glam::DMat3::from_cols(
                flat,
                up.cross(flat),
                up,
            ));
            self.lay(Item::Piece(piece, Vec::new()), world_at, frame);
        }
        self.trees.limbing.remove(&id);
        self.replace_tree_part(id, &part, &tree, vec![limbed]);
        let n = came.len();
        self.note(
            by,
            if n == 1 {
                "a branch came off".into()
            } else {
                format!("{n} branches came off")
            },
        );
        Some(volume)
    }

    fn replace_tree_part(&mut self, id: EntityId, part: &Part, tree: &Tree, pieces: Vec<Part>) {
        let (_, centre, _) = tree.part_mass(part);
        let Some(old) = self.remove_entity(id) else {
            return;
        };
        let os = &old.structure;
        let (opos, oturn) = (os.position[0], os.orientation[0]);
        let (ovel, ospin) = (os.velocity[0], os.angular_velocity[0]);
        let origin = opos - oturn * centre;
        for piece in pieces {
            let hull = tree.part_hull(&piece);
            let wood_id = self.trees.forest.as_ref().map_or_else(String::new, |f| {
                f.species[usize::from(piece.species)].wood.clone()
            });
            if let Some(mut body) = part_body(
                tree,
                &piece,
                &hull,
                (origin, oturn),
                &wood_id,
                self.items.densities.as_ref(),
            ) {
                let bat = body.structure.position[0];
                body.structure.velocity[0] = ovel + ospin.cross(bat - opos);
                body.structure.angular_velocity[0] = ospin;
                body.solver.reset_history(&body.structure);
                let new = self.add_unlifted(body);
                self.trees.parts.insert(new, piece);
            }
        }
    }
}

fn crown_kerf(tree: &Tree, part: &Part, z: f64, mass: f64) -> (f64, f64) {
    let width = |s: f64| {
        let (mut lo, mut hi) = (0.0, (part.to - s).max(0.0));
        if tree.stem_exact(s, part.to).0 <= mass {
            return hi;
        }
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if tree.stem_exact(s, s + mid).0 < mass {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        hi
    };
    let mut start = z.clamp(part.from, part.to);
    for _ in 0..4 {
        let w = width(start);
        match tree
            .nodes
            .iter()
            .enumerate()
            .find(|(k, n)| n.z >= start && n.z < start + w && part.off(*k) < n.branches.len())
        {
            Some((_, n)) => start = n.z + 1e-6,
            None => return (start, w),
        }
    }
    (start, width(start))
}

/// `part` of `tree` as a rigid body: `hull` its stem's (tree frame), its node at its centre of
/// mass, the tree's frame at `origin` turned by `turn`. Its surface friction and
/// restitution are `material`'s self pair and law values from pack data.
pub(super) fn part_body(
    tree: &Tree,
    part: &Part,
    hull: &[DVec3],
    (origin, turn): (DVec3, DQuat),
    material: &str,
    densities: Option<&creeer_sim::items::kit::Densities>,
) -> Option<Body> {
    let (mass, centre, inertia) = tree.part_mass(part);
    let (shape, centroid) = Hull::new(hull).ok()?;
    let shape = shape.about(centre - centroid);
    let mut body = Body::rigid_with(
        Shape::Hull(Arc::new(shape)),
        mass,
        inertia,
        origin + turn * centre,
        DT,
    );
    body.structure.orientation[0] = turn;
    if let Some(d) = densities {
        d.tag(&mut body, material);
    }
    body.solver.reset_history(&body.structure);
    Some(body)
}
