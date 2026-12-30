//! Felling (G1.7, ADR-0031 decisions 5 and 6): a player swings at a standing tree; each blow
//! takes out the wood its energy and its edge can (`creeer_sim::trees::chop`), deepening a notch
//! on the side the player stands; when what is left of the stem no longer carries the tree above
//! it (`Tree::at_cut`), the played solid is severed at the failing section and the part above
//! becomes one born compound (stem piece + branch pieces, GS-8) on a hinge where the cut went
//! over, and falls. The hinge tears by load on its remaining fibres; its angular stop and the
//! sever plane's incline are the notch opening the played cells themselves carry.

use super::strikes::Aim;
use super::*;
use creeer_math::glam::DQuat;
use creeer_sim::items::{Bulk, Item};
use creeer_sim::reach;
use creeer_sim::trees::{Tree, spine};

/// Wood chips lie loose, about a third solid; their pieces are a few centimetres.
const CHIPS_SOLID: f64 = 0.35;
const CHIP: f64 = 0.03;
/// The sim's fixed wind drag coefficient (creeer_sim::solid::bonds_load
/// `WIND_DRAG_COEFF`, private there; restated here with its value so the
/// bond drag areas fold the species' crown drag onto it, LAWS 12 mirror).
const SIM_WIND_DRAG_COEFF: f64 = 0.35;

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
        // Wind drag (GS-10): each branch bond carries its foliage share of the
        // species crown's still-air outline area times the species' crown drag
        // (trees.rs `wind_on_crown`: F = ½·AIR·drag·outline·length·widest·|v|·v
        // at crown_base + length/2), scaled onto the sim's fixed drag
        // coefficient so `compound_load`'s F = ½·AIR·C_d·drag_area·|v|² equals
        // `wind_on_crown`'s species for species (no new wind constant, LAWS 2).
        let crown = species.crown;
        let outline = match crown.outline {
            creeer_sim::trees::species::Outline::Cone => 1.0,
            creeer_sim::trees::species::Outline::Paraboloid => 4.0 / 3.0,
            creeer_sim::trees::species::Outline::Ellipsoid => std::f64::consts::FRAC_PI_2,
        };
        let widest = crown.radius.0 + crown.radius.1 * grown.dbh;
        let length = (grown.height - grown.crown_base).max(0.0);
        let crown_area = crown.drag * outline * length * widest / SIM_WIND_DRAG_COEFF;
        let tree_foliage: f64 = grown
            .nodes
            .iter()
            .flat_map(|n| n.branches.iter())
            .map(|b| b.foliage)
            .sum();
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
            super::solids::piece_measures_of(&mut self.solids, branch_id);
            self.solids.foliage.insert(branch_id, seed);
            self.solids
                .piece_pose
                .insert(branch_id, (root_id, rel_pos, rel_turn));
            // Junction break stress: the branch wood's bending strength along its own
            // grain, from the material law (no constant in code).
            let break_stress = law.as_ref().map_or(f64::INFINITY, |law| law.f_m_par);
            // The bond's drag area: its foliage share of the crown's outline area
            // (pipe-model foliage share, grow.rs) folded onto the sim coefficient.
            let share = if tree_foliage > 0.0 {
                (branch.foliage / tree_foliage).max(0.0)
            } else {
                0.0
            };
            let drag_area = if crown_area.is_finite() && crown_area >= 0.0 {
                crown_area * share
            } else {
                0.0
            };
            let bond = super::solids::NodeBond {
                stem: root_id,
                branch: branch_id,
                foliage_kg: branch.foliage,
                stem_local: back * (base_world - root_origin),
                branch_local: -bshift,
                break_stress,
                over_ticks: 0,
                base_radius: r_base,
                drag_area,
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
