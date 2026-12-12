//! Felling (G1.7, ADR-0031 decisions 5 and 6): a player swings at a standing tree; each blow
//! takes out the wood its energy and its edge can (`creeer_sim::trees::chop`), deepening a notch
//! on the side the player stands; when what is left of the stem no longer carries the tree above
//! it (`Tree::at_cut`), that part becomes a rigid body on a hinge where the cut went over, and
//! falls. The hinge lets go when the tree has leant through the notch's opening.

use super::solids::body_for_solid;
use super::strikes::Aim;
use super::*;
use creeer_math::glam::{DQuat, DVec2};
use creeer_physics::world::joint::{Joint, Kind as JointKind};
use creeer_sim::items::{Bulk, Edge, Item};
use creeer_sim::reach;
use creeer_sim::solid::{FaceSurface, SolidBody, SolidCut};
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
    /// and the way it goes; none: nothing was left): the played standing solid is severed at
    /// the failing section — stump solid below, falling stem above, both carved exactly as
    /// the blows left them — the stem above the promoted top is born from the skeleton, and
    /// every kept branch is born a solid bonded at its node. A blow on any of it afterwards
    /// is ordinary contact work on an ordinary solid.
    pub(super) fn fell(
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
        // opening — the butt's bottom is the ramp the old hull faked, now real faces, so the
        // stem turns on its hinge until the notch closes without clipping the stump.
        let normal = if hinge.is_some() {
            DVec3::Z * creeer_math::det::cos(chop::OPENING)
                - toward3 * creeer_math::det::sin(chop::OPENING)
        } else {
            DVec3::Z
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
            cut.z + dtoward * creeer_math::det::tan(chop::OPENING)
        } else {
            cut.z
        };
        // The stump's fixed collision (trunk statics) tops out at the plane's lowest
        // point — the hinge line at `cut.z` — so the flat-topped cylinders never poke
        // through the inclined sever face and hold the butt up. (The drawn stump's
        // front edge stands above that flat top by the ramp's rise; recorded limit.)
        self.trees.felled.insert(tree, cut.z);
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
        let Some(body) = body_for_solid(&butt, pos, leaned_turn, self.items.densities.as_ref())
        else {
            return;
        };
        let stem_id = self.add_unlifted(body);
        self.solids.bodies.insert(stem_id, butt);
        self.solids.stems.insert(stem_id, tree);
        // The fallen trunk's own box goes; its stump's stays.
        self.lay_trunks();
        if hinge.is_some() {
            let across = DVec3::new(-toward2.y, toward2.x, 0.0);
            let at = standing.base + leaned_turn * pivot3;
            let joint = Joint::new(
                &self.world,
                ((self.index(stem_id).expect("just added"), 0), None),
                (at, leaned_turn * across, leaned_turn * DVec3::Z),
                JointKind::Hinge { range: None },
            );
            self.world.join(joint);
            self.trees.hinged.insert(stem_id);
            self.trees
                .hinged_pivots
                .insert(stem_id, (pivot3 - shift, across));
        }
        self.spawn_branches(
            grown,
            standing.species,
            stem_id,
            shift,
            (standing.base, leaned_turn, standing.seed),
            cut.z,
        );
    }

    /// The kept branches above `above` (m, tree frame) of a born stem, each a solid bonded
    /// at its node: `origin`/`turn_world` place the tree frame in the world, `stem_shift`
    /// is the stem solid's recentring (its local anchors subtract it). Shared by the fall
    /// and by save migration of a legacy part.
    pub(super) fn spawn_branches(
        &mut self,
        grown: &Tree,
        species_idx: u16,
        stem_id: EntityId,
        stem_shift: DVec3,
        placement: (DVec3, DQuat, u64),
        above: f64,
    ) {
        let (origin, turn_world, seed) = placement;
        let Some(forest) = self.trees.forest.clone() else {
            return;
        };
        let species = &forest.species[usize::from(species_idx)];
        // `kept` reads only the span and the off-counts (none off here).
        let span = Part {
            species: 0,
            seed: 0,
            dbh: grown.dbh,
            from: above,
            to: grown.height,
            cut: Vec::new(),
        };
        let law = self.workpiece_law(&species.wood);
        // Branches of one bonded crown do not collide with each other (their tubes
        // overlap at the whorl by construction, and a rigid assembly's internal
        // contacts would fight its bonds forever — the same rule as a joint's
        // `collide: false`, extended over the crown). Severance lets them collide again.
        let mut siblings: Vec<EntityId> = self
            .solids
            .bonds
            .iter()
            .filter(|bond| bond.stem == stem_id)
            .map(|bond| bond.branch)
            .collect();
        for (k, b) in grown.kept(&span) {
            let Some((mut bsolid, base_tree, turn_local, r_base)) =
                grown.branch_solid(species, k, b, &species.wood)
            else {
                continue;
            };
            let branch = &grown.nodes[k].branches[b];
            let bshift = bsolid.recenter();
            let bturn = turn_world * turn_local;
            let base_world = origin + turn_world * base_tree;
            let bpos = base_world + bturn * bshift;
            let Some(mut body) =
                body_for_solid(&bsolid, bpos, bturn, self.items.densities.as_ref())
            else {
                continue;
            };
            let wood_mass = bsolid.mass();
            if branch.foliage > 0.0 {
                body.solver
                    .set_mass(&mut body.structure, 0, wood_mass + branch.foliage);
            }
            let branch_id = self.add_unlifted(body);
            self.solids.bodies.insert(branch_id, bsolid);
            self.solids.foliage.insert(branch_id, seed);
            if let Some(bi) = self.index(branch_id) {
                for sib in &siblings {
                    if let Some(si) = self.index(*sib) {
                        self.world.let_pass(bi, si);
                    }
                }
            }
            siblings.push(branch_id);
            // Junction break stress: the branch wood's bending strength along its own
            // grain, from the material law (no constant in code).
            let break_stress = law.as_ref().map_or(f64::INFINITY, |law| law.f_m_par);
            let bond = super::solids::NodeBond {
                stem: stem_id,
                branch: branch_id,
                foliage_kg: branch.foliage,
                stem_local: base_tree - stem_shift,
                branch_local: -bshift,
                break_stress,
                over_ticks: 0,
                base_radius: r_base,
            };
            self.rejoin_bond(&bond);
            self.solids.bonds.push(bond);
        }
        self.solids.bonds.sort_by_key(|b| (b.stem, b.branch));
    }

    /// `kg` of chips of `material` (density `density` kg/m³) laid at `at`.
    pub(super) fn lay_chips(&mut self, material: &str, density: f64, kg: f64, at: DVec3) {
        if kg <= 0.0 || kg.is_nan() {
            return;
        }
        let chips = Item::Bulk(Bulk {
            mass: kg,
            composition: vec![(material.to_owned(), 1.0)],
            temperature: 288.15,
            specific_heat: 2700.0,
            grain: CHIP,
            bulk_density: CHIPS_SOLID * density,
        });
        let up = character::plumb(&self.world, at);
        self.lay(chips, at, DQuat::from_rotation_arc(DVec3::Z, up));
    }
}
