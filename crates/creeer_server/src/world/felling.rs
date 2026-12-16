//! Felling (G1.7, ADR-0031 decisions 5 and 6): a player swings at a standing tree; each blow
//! takes out the wood its energy and its edge can (`creeer_sim::trees::chop`), deepening a notch
//! on the side the player stands; when what is left of the stem no longer carries the tree above
//! it (`Tree::at_cut`), the played solid is severed at the failing section and the part above
//! becomes one born compound (stem piece + branch pieces, GS-8) on a hinge where the cut went
//! over, and falls. The hinge tears by load on its remaining fibres; its angular stop and the
//! sever plane's incline are the notch opening the played cells themselves carry.

use super::strikes::Aim;
use super::*;
use creeer_math::glam::{DQuat, DVec2};
use creeer_physics::world::joint::{Joint, Kind as JointKind};
use creeer_sim::items::{Bulk, Item};
use creeer_sim::reach;
use creeer_sim::solid::{FaceSurface, SolidBody, SolidCut};
use creeer_sim::trees::{Cut, Tree, spine};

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

    /// Tree `tree` goes over at `cut`, on its hinge (the middle of its edge in the cut's plane,
    /// and the way it goes; none: nothing was left): the played standing solid is severed at
    /// the failing section — stump solid below, falling stem above, both carved exactly as
    /// the blows left them — the stem above the promoted top is born from the skeleton, and
    /// every kept branch is born a solid bonded at its node. A blow on any of it afterwards
    /// is ordinary contact work on an ordinary solid.
    pub(super) fn go_over(
        &mut self,
        tree: u64,
        (standing, grown): (&creeer_sim::trees::Standing, &Tree),
        cut: &Cut,
        hinge: Option<(DVec2, DVec2)>,
    ) {
        let Some(forest) = self.trees.forest.clone() else {
            return;
        };
        let species = &forest.species[usize::from(standing.species)];
        let wood_id = species.wood.clone();
        let density = grown.density;
        let leaned_turn =
            spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
        self.trees.cuts.remove(&tree);
        self.trees.log.push(tree);
        // What was fastened to it above the cut lets go (G2.9).
        self.let_go_of_tree(standing, cut.z);

        // The played solid (or the same stem rebuilt from the cut summary where none was
        // ever promoted, as in a test's direct call).
        let mut solid = self.solids.standing.remove(&tree).unwrap_or_else(|| {
            super::spawn::standing_stem_solid(grown, &wood_id, cut.z, Some(cut))
        });
        let top_z = solid
            .bounds()
            .map_or(cut.z, |(_, hi)| hi.z)
            .min(grown.height);
        let (pivot2, toward2) = match hinge {
            Some(h) => h,
            None => (
                grown.centreline_at(cut.z).truncate(),
                grown.above(cut.z).1.truncate().normalize_or(DVec2::X),
            ),
        };
        let pivot3 = DVec3::new(pivot2.x, pivot2.y, cut.z);
        let toward3 = DVec3::new(toward2.x, toward2.y, 0.0).normalize_or(DVec3::X);
        // The sever plane contains the hinge line and rises toward the fall at the notch's
        // own opening (rad), read from the played cells' notch faces — no constant is
        // read (GS-8): the butt's bottom is the ramp the old hull faked, now real faces,
        // so the stem turns on its hinge until the notch closes without clipping the
        // stump. Measured before the sever parts the solid (afterwards the faces are
        // in neither fragment at the cut).
        let opening = if hinge.is_some() {
            super::solids::notch_opening_from_cells(&solid, grown, cut.z, toward3)
        } else {
            0.0
        };
        let normal = if hinge.is_some() {
            DVec3::Z * creeer_math::det::cos(opening) - toward3 * creeer_math::det::sin(opening)
        } else {
            DVec3::Z
        };
        // Hinge wood strength measured where it physically is: the standing
        // solid's horizontal section through the pivot (the back cut's
        // height), before the sever plane parts it — after the sever the
        // strip is in neither solid and the joint stands for it.
        let hinge_strength = if hinge.is_some() {
            self.hinge_strength(&solid, pivot3, DVec3::new(-toward2.y, toward2.x, 0.0))
        } else {
            None
        };
        let parent_pith = solid.pith.clone();
        let law = self.workpiece_law(&wood_id);
        let sev = solid.apply(SolidCut::Plane {
            point: pivot3,
            normal,
            kerf: 0.0,
            extent: None,
            surface: FaceSurface::CutWood,
        });
        // The stump is the severed lower component, still standing in its leaned frame
        // (untouched local coordinates, so the client draws it where it stands).
        let mut stump_cells: Vec<creeer_sim::solid::ConvexCell> = Vec::new();
        let mut butt_cells: Vec<creeer_sim::solid::ConvexCell> = Vec::new();
        for frag in solid.components_with_law(law.as_ref()) {
            let (_, cen, _) = frag.mass_properties();
            let cells = frag.cells();
            if normal.dot(cen - pivot3) < 0.0 {
                stump_cells.extend(cells.iter().cloned());
            } else {
                butt_cells.extend(cells.iter().cloned());
            }
        }
        let sever_z = if hinge.is_some() {
            let dtoward = (grown.centreline_at(cut.z).truncate() - pivot2).dot(toward2);
            cut.z + dtoward * creeer_math::det::tan(opening)
        } else {
            cut.z
        };
        // The stump's fixed collision (trunk statics) tops out at the plane's lowest
        // point — the hinge line at `cut.z` — so the flat-topped cylinders never poke
        // through the inclined sever face and hold the butt up. (The drawn stump's
        // front edge stands above that flat top by the ramp's rise; recorded limit.)
        self.trees.down.insert(tree, cut.z);
        let mut stump =
            SolidBody::from_cells(stump_cells, wood_id.clone(), density, Some(DVec3::Z));
        stump.pith = parent_pith.clone();
        self.solids.standing.insert(tree, stump);
        // The sever kerf's own wood (a 2 µm slab) lies as chips at the stump: severing
        // removes that and nothing more, so the ledger closes blow by blow.
        let stump_at = standing.base + leaned_turn * grown.centreline_at(sever_z);
        self.lay_chips(&wood_id, density, sev.removed_volume * density, stump_at);

        // The falling stem: the severed butt plus the born skeleton stem above the
        // promoted top (its first ring is the standing solid's top ring, so the seam
        // faces coincide and bond).
        let mut butt = SolidBody::from_cells(butt_cells, wood_id.clone(), density, Some(DVec3::Z));
        butt.pith = parent_pith.clone();
        if top_z < grown.height - 1e-9 {
            let ext = grown.stem_solid(top_z, grown.height, &wood_id);
            let mut cells: Vec<creeer_sim::solid::ConvexCell> =
                butt.cells().iter().cloned().collect();
            cells.extend(ext.cells().iter().cloned());
            butt = SolidBody::from_cells(cells, wood_id.clone(), density, Some(DVec3::Z));
            butt.pith = parent_pith;
            butt.pith.extend(ext.pith.iter().copied());
        }
        let shift = butt.recenter();
        let pos = standing.base + leaned_turn * shift;
        // The crown is born one compound body: the stem piece is its root
        // (solid id == entity id), every kept branch a piece in its frame,
        // one physics body built from all of them (no joints between pieces:
        // bonded matter is one rigid body until a bond severs).
        let stem_id = self.alloc_id();
        self.solids.bodies.insert(stem_id, butt);
        self.solids.stems.insert(stem_id, tree);
        // Born attached: every branch of every node at or above the cut (the stem
        // span enumeration, GS-8 — no saved-part record decides attachment; the node
        // bonds created here do, and a blow severing one parts that piece).
        let born = grown.branches_between(cut.z, grown.height);
        self.attach_branches(
            grown,
            standing.species,
            stem_id,
            pos,
            leaned_turn,
            (standing.base, leaned_turn, standing.seed),
            &born,
        );
        let Some((body, _centre)) = super::solids::body_for_compound(
            &mut self.solids,
            stem_id,
            pos,
            leaned_turn,
            self.items.densities.as_ref(),
        ) else {
            // Too light for a body (a dust-scale stem): lay every piece and
            // its foliage where it was rather than losing the mass.
            self.lay_compound_residue(stem_id, pos);
            return;
        };
        self.add_unlifted_with_id(body, stem_id);
        self.refresh_compound_cache(stem_id);
        // The fallen trunk's own box goes; its stump's stays.
        self.lay_trunks();
        if hinge.is_some() {
            let across = DVec3::new(-toward2.y, toward2.x, 0.0);
            let at = standing.base + leaned_turn * pivot3;
            // The stop is the measured notch opening (closing angle); unmeasured
            // (no notch faces in the cells) the hinge has no angular stop and its
            // fibres tear by load alone.
            let range = (opening > 0.0).then_some((-opening, opening));
            let joint = Joint::new(
                &self.world,
                ((self.index(stem_id).expect("just added"), 0), None),
                (at, leaned_turn * across, leaned_turn * DVec3::Z),
                JointKind::Hinge { range },
            );
            self.world.join(joint);
            self.trees.hinged.insert(stem_id);
            self.trees
                .hinged_pivots
                .insert(stem_id, (pivot3 - shift, across));
            if let Some(strength) = hinge_strength {
                self.trees.hinged_strength.insert(stem_id, strength);
            }
        }
    }

    /// Lays every piece of compound `root` (wood and bonded foliage) as loose
    /// matter at `at` and drops the compound: the fall path for a stem too
    /// light to be a body, so nothing vanishes unlaid.
    pub(super) fn lay_compound_residue(&mut self, root: EntityId, at: DVec3) {
        let pieces: Vec<EntityId> = super::solids::compound_pieces(&self.solids, root)
            .iter()
            .map(|(pid, _, _)| *pid)
            .collect();
        let bonds: Vec<super::solids::NodeBond> = self
            .solids
            .bonds
            .iter()
            .filter(|b| b.stem == root)
            .cloned()
            .collect();
        for bond in &bonds {
            let (material, density) = self
                .solids
                .bodies
                .get(&bond.branch)
                .map_or_else(|| (String::new(), 0.0), |s| (s.material.clone(), s.density));
            self.lay_foliage(&material, density, bond.foliage_kg, at);
        }
        for pid in pieces {
            if let Some(solid) = self.solids.bodies.remove(&pid) {
                self.lay_chips(&solid.material, solid.density, solid.mass(), at);
            }
            self.solids.piece_pose.remove(&pid);
            self.solids.piece_hulls.remove(&pid);
            self.solids.foliage.remove(&pid);
            self.solids.stems.remove(&pid);
        }
        self.solids.bonds.retain(|b| b.stem != root);
    }

    /// The branches in `kept` — (node, branch) pairs the caller enumerated (the
    /// fall-birth span, or a legacy save's still-kept list at load migration) —
    /// each born a solid piece of compound `root_id` bonded at its node and posed
    /// in the root piece's frame (`root_origin`/`root_turn` place that frame in
    /// the world; `placement` places the tree frame). This fn decides nothing
    /// about attachment: the caller lists the pairs, the bonds created here are
    /// the attachment (GS-8). A branch that cannot be born a solid (no tube, no
    /// wood) lays its wood and foliage where it hung: matter only changes form.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn attach_branches(
        &mut self,
        grown: &Tree,
        species_idx: u16,
        root_id: EntityId,
        root_origin: DVec3,
        root_turn: DQuat,
        placement: (DVec3, DQuat, u64),
        kept: &[(usize, usize)],
    ) {
        let (origin, turn_world, seed) = placement;
        let Some(forest) = self.trees.forest.clone() else {
            return;
        };
        let species = &forest.species[usize::from(species_idx)];
        let law = self.workpiece_law(&species.wood);
        let back = root_turn.conjugate();
        for &(k, b) in kept {
            let branch = &grown.nodes[k].branches[b];
            let base_world = origin + turn_world * grown.centreline_at(grown.nodes[k].z);
            let Some((mut bsolid, base_tree, turn_local, r_base)) =
                grown.branch_solid(species, k, b, &species.wood)
            else {
                self.lay_chips(&species.wood, grown.density, branch.wood, base_world);
                self.lay_foliage(&species.wood, grown.density, branch.foliage, base_world);
                continue;
            };
            let bshift = bsolid.recenter();
            let bturn = turn_world * turn_local;
            let base_world = origin + turn_world * base_tree;
            let bpos = base_world + bturn * bshift;
            let branch_id = self.alloc_id();
            let rel_pos = back * (bpos - root_origin);
            let rel_turn = (back * bturn).normalize();
            self.solids.bodies.insert(branch_id, bsolid);
            self.solids.foliage.insert(branch_id, seed);
            self.solids
                .piece_pose
                .insert(branch_id, (root_id, rel_pos, rel_turn));
            // Junction break stress: the branch wood's bending strength along its own
            // grain, from the material law (no constant in code).
            let break_stress = law.as_ref().map_or(f64::INFINITY, |law| law.f_m_par);
            let bond = super::solids::NodeBond {
                stem: root_id,
                branch: branch_id,
                foliage_kg: branch.foliage,
                stem_local: back * (base_world - root_origin),
                branch_local: -bshift,
                break_stress,
                over_ticks: 0,
                base_radius: r_base,
            };
            self.solids.bonds.push(bond);
        }
        self.solids.bonds.sort_by_key(|b| (b.stem, b.branch));
    }

    /// `kg` of chips of `material` (density `density` kg/m³) laid at `at`.
    pub(super) fn lay_chips(&mut self, material: &str, density: f64, kg: f64, at: DVec3) {
        self.lay_chips_composition(&[(material.to_owned(), 1.0)], density, kg, at);
    }

    /// [`Self::lay_chips`] at an explicit composition (a casting's dust
    /// fragments, round-1 item 3: `composition_of` on the fragment).
    pub(super) fn lay_chips_composition(
        &mut self,
        composition: &[(String, f64)],
        density: f64,
        kg: f64,
        at: DVec3,
    ) {
        if kg <= 0.0 || kg.is_nan() {
            return;
        }
        let chips = Item::Bulk(Bulk {
            mass: kg,
            composition: composition.to_vec(),
            temperature: 288.15,
            specific_heat: 2700.0,
            grain: CHIP,
            bulk_density: CHIPS_SOLID * density,
            phase_fraction_solid: 1.0,
        });
        let up = character::plumb(&self.world, at);
        self.lay(chips, at, DQuat::from_rotation_arc(DVec3::Z, up));
    }
}
