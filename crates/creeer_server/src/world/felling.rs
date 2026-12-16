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
use creeer_sim::trees::{Tree, spine};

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

    /// Tree `tree` goes over at `cut_z`, on its hinge (the middle of its edge in the cut's plane,
    /// and the way it goes; none: nothing was left): the rooted stem piece is severed at
    /// the failing section — stump below (still the rooted compound, clamped, its
    /// branches below the cut still bonded), falling stem above (a new compound:
    /// the severed butt plus every branch piece whose node the sever left above
    /// the plane, transferred with its bond) — both carved exactly as the blows
    /// left them. A blow on any of it afterwards is ordinary contact work on an
    /// ordinary solid.
    pub(super) fn go_over(
        &mut self,
        tree: u64,
        (standing, grown): (&creeer_sim::trees::Standing, &Tree),
        cut_z: f64,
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
        let Some(root) = self.ensure_rooted(tree) else {
            return;
        };
        let Some((porigin, pturn)) = self.piece_world_pose(root) else {
            return;
        };
        let Some(snap) = self.compound_snapshot(root) else {
            return;
        };
        self.trees.log.push(tree);
        self.trees.rooted_cut.remove(&tree);
        // What was fastened to it above the cut lets go (G2.9).
        self.let_go_of_tree(standing, cut_z);
        // The hinge pair arrives in stem-frame coordinates (the frame the
        // section was sliced in); the stem piece frame may have been
        // recentred by a commit, so carry both into the piece frame, where
        // the sever is played.
        let inv = pturn.conjugate();
        let to_piece = |stem_pt: DVec3| inv * ((standing.base + leaned_turn * stem_pt) - porigin);
        let origin_stem = leaned_turn.conjugate() * (porigin - standing.base);

        let mut solid = self.solids.bodies[&root].clone();
        let (pivot2, toward2) = match hinge {
            Some(h) => h,
            None => (
                grown.centreline_at(cut_z).truncate(),
                grown.above(cut_z).1.truncate().normalize_or(DVec2::X),
            ),
        };
        let pivot3_stem = DVec3::new(pivot2.x, pivot2.y, cut_z);
        let toward3_stem = DVec3::new(toward2.x, toward2.y, 0.0).normalize_or(DVec3::X);
        let pivot3 = to_piece(pivot3_stem);
        let toward3 = (inv * (leaned_turn * toward3_stem)).normalize_or(DVec3::X);
        // The sever plane contains the hinge line and rises toward the fall at the notch's
        // own opening (rad), read from the played cells' notch faces — no constant is
        // read (GS-8): the butt's bottom is the ramp the old hull faked, now real faces,
        // so the stem turns on its hinge until the notch closes without clipping the
        // stump. Measured before the sever parts the solid (afterwards the faces are
        // in neither fragment at the cut).
        let opening = if hinge.is_some() {
            super::solids::notch_opening_from_cells(&solid, grown, cut_z, toward3_stem, origin_stem)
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
            let across_stem = DVec3::new(-toward2.y, toward2.x, 0.0);
            self.hinge_strength(&solid, pivot3, inv * (leaned_turn * across_stem))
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
        // The 2 µm kerf sliver can settle-merge into a neighbour and rejoin
        // the stem across the plane (coincident faces bond again — measured
        // on the full-height born stem, GS-9). Mark every bond crossing the
        // sever plane severed (the designed `Sever` mechanism), so the
        // components below are stump and butt by construction.
        {
            let cells = solid.cells().to_vec();
            let crossing: Vec<(u16, u16)> = solid
                .bonds_with_law(law.as_ref())
                .iter()
                .filter_map(|b| {
                    let (creeer_sim::solid::BondEnd::Cell(a), creeer_sim::solid::BondEnd::Cell(b)) =
                        (b.a, b.b)
                    else {
                        return None;
                    };
                    let (ca, cb) = (cells[usize::from(a)].centroid, cells[usize::from(b)].centroid);
                    ((normal.dot(ca - pivot3) < 0.0) != (normal.dot(cb - pivot3) < 0.0))
                        .then_some((a, b))
                })
                .collect();
            for (a, b) in crossing {
                solid.apply(SolidCut::Sever { a, b });
            }
        }
        // The stump is the severed lower component, in the piece frame it
        // was played in (so the client draws it where it stands).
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
            let dtoward = (grown.centreline_at(cut_z).truncate() - pivot2).dot(toward2);
            cut_z + dtoward * creeer_math::det::tan(opening)
        } else {
            cut_z
        };
        self.trees.down.insert(tree, cut_z);
        // The stump stays the rooted compound's stem piece (clamped body,
        // branches below the sever still bonded): only its shape collapsed
        // to the severed lower fragment, in the same piece frame.
        let mut stump =
            SolidBody::from_cells(stump_cells, wood_id.clone(), density, Some(DVec3::Z));
        stump.pith = parent_pith.clone();
        self.solids.bodies.insert(root, stump);
        // The sever kerf's own wood (a 2 µm slab) lies as chips at the stump: severing
        // removes that and nothing more, so the ledger closes blow by blow.
        let stump_at = standing.base + leaned_turn * grown.centreline_at(sever_z);
        self.lay_chips(&wood_id, density, sev.removed_volume * density, stump_at);

        // The falling stem: the played stem piece above the sever plane
        // (full height from materialisation — no born extension), recentred
        // as every falling stem is.
        let mut butt = SolidBody::from_cells(butt_cells, wood_id.clone(), density, Some(DVec3::Z));
        butt.pith = parent_pith;
        let shift = butt.recenter();
        let pos = porigin + pturn * shift;
        // The crown goes over as its own compound: every branch piece whose
        // node the sever left above the plane transfers with its bond
        // (rebased into the butt's recentred frame); the rest stay on the stump.
        let stem_id = self.alloc_id();
        self.solids.bodies.insert(stem_id, butt);
        self.solids.stems.insert(stem_id, tree);
        let above: std::collections::BTreeSet<EntityId> = self
            .solids
            .bonds
            .iter()
            .filter(|b| {
                b.stem == root && normal.dot(b.stem_local - pivot3) >= 0.0
            })
            .map(|b| b.branch)
            .collect();
        for bond in self
            .solids
            .bonds
            .iter_mut()
            .filter(|b| b.stem == root && above.contains(&b.branch))
        {
            bond.stem = stem_id;
            bond.stem_local -= shift;
        }
        for pid in &above {
            if let Some(e) = self.solids.piece_pose.get_mut(pid) {
                e.0 = stem_id;
                e.1 -= shift;
            }
        }
        self.solids.bonds.sort_by_key(|b| (b.stem, b.branch));
        // Re-stand the stump compound on the pose it had (its clamp follows
        // the anchor adjustment in the restand; stem hulls only, as rooted).
        if !self.restand_rooted_body(root, snap) {
            // A stump too light for a body: lay it and its foliage where it
            // stands rather than losing the mass, and drop its rooted record.
            self.lay_compound_residue(root, porigin);
            self.trees.rooted.remove(&tree);
            self.trees.rooted_anchors.remove(&root);
        }
        let Some((body, _centre)) = super::solids::body_for_compound(
            &mut self.solids,
            stem_id,
            pos,
            pturn,
            self.items.densities.as_ref(),
        ) else {
            // Too light for a body (a dust-scale stem): lay every piece and
            // its foliage where it was rather than losing the mass.
            self.lay_compound_residue(stem_id, pos);
            return;
        };
        self.add_unlifted_with_id(body, stem_id);
        self.refresh_compound_cache(stem_id);
        if hinge.is_some() {
            let across_stem = DVec3::new(-toward2.y, toward2.x, 0.0);
            let across_piece = inv * (leaned_turn * across_stem);
            let at = standing.base + leaned_turn * pivot3_stem;
            // The stop is the measured notch opening (closing angle); unmeasured
            // (no notch faces in the cells) the hinge has no angular stop and its
            // fibres tear by load alone.
            let range = (opening > 0.0).then_some((-opening, opening));
            let joint = Joint::new(
                &self.world,
                ((self.index(stem_id).expect("just added"), 0), None),
                (at, pturn * across_piece, pturn * DVec3::Z),
                JointKind::Hinge { range },
            );
            self.world.join(joint);
            self.trees.hinged.insert(stem_id);
            self.trees
                .hinged_pivots
                .insert(stem_id, (pivot3 - shift, across_piece));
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
