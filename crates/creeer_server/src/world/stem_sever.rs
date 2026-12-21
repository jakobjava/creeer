//! The fall itself (GS-9): severing the rooted stem piece into stump and
//! butt, transferring its branches, and hinging the crown.

use super::*;
use creeer_math::glam::DVec2;
use creeer_physics::world::joint::{Joint, Kind as JointKind};
use creeer_sim::solid::{FaceSurface, SolidBody, SolidCut};
use creeer_sim::trees::{Tree, spine};

impl ServerWorld {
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
                    let (ca, cb) = (
                        cells[usize::from(a)].centroid,
                        cells[usize::from(b)].centroid,
                    );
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
            .filter(|b| b.stem == root && normal.dot(b.stem_local - pivot3) >= 0.0)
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
        // The severed pair let pass: their conjugate faces would otherwise
        // block the butt's rotation on its hinge (face contact digging in
        // where statics' flat top let it tip) — the same letting-pass a
        // severed branch piece gets (`spawn_severed_piece`).
        if let (Some(a), Some(b)) = (self.index(stem_id), self.index(root)) {
            self.world.let_pass(a, b);
            self.trees.severed_pairs.insert((stem_id, root), self.tick);
        }
        // Fastenings to the tree follow the fragment holding their anchor (GS-12): above the
        // sever plane they ride the falling compound, below it they stay held on the stump.
        self.rider_tree_fastenings(standing, porigin, pturn, pivot3, normal, stem_id);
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
}

impl ServerWorld {
    /// Fastenings anchored in standing tree `tree`'s stem follow the fragment holding their
    /// anchor through the sever plane (`pivot3`, `normal` in the root piece frame, GS-12):
    /// above it each joint's ground node is freed from the world and tied to the falling
    /// compound `butt`'s body, so what it held rides the fall; below it the world anchor
    /// holds on the clamped stump emergently. The old height rule (`let_go_of_tree`) is gone.
    fn rider_tree_fastenings(
        &mut self,
        standing: &creeer_sim::trees::Standing,
        porigin: DVec3,
        pturn: creeer_math::glam::DQuat,
        pivot3: DVec3,
        normal: DVec3,
        butt: EntityId,
    ) {
        let plane_at = porigin + pturn * pivot3;
        let plane_n = pturn * normal;
        let Some(butt_i) = self.index(butt) else {
            return;
        };
        let root = match self.trees.rooted.get(&standing.id) {
            Some(&r) => r,
            None => return,
        };
        let root_i = match self.index(root) {
            Some(i) => i,
            None => return,
        };
        let count = self.world.joints().len();
        let mut above: Vec<(usize, bool, DVec3, usize)> = Vec::new();
        for k in 0..count {
            let j = &self.world.joints()[k];
            let root_side_a = j.a.0 == root_i;
            let root_side_b = j.b.is_some_and(|(b, _)| b == root_i);
            if !root_side_a && !root_side_b {
                continue;
            }
            let (part_i, part_node, at_side_a) = if root_side_a {
                match j.b {
                    Some((i, n)) => (i, n, false),
                    None => continue,
                }
            } else {
                (j.a.0, j.a.1, true)
            };
            let Some(body) = self.world.bodies.get(part_i) else {
                continue;
            };
            let s = &body.structure;
            let q = s.orientation[part_node];
            let local = if at_side_a { j.at_a } else { j.at_b };
            let anchor = s.position[part_node] + q * local;
            if plane_n.dot(anchor - plane_at) < 0.0 {
                continue;
            }
            above.push((k, root_side_a, anchor, part_i));
        }
        let parts: Vec<usize> = above.iter().map(|a| a.3).collect();
        for (k, root_side_a, world_at, _part_i) in above {
            let butt_node = {
                let j = &self.world.joints()[k];
                if root_side_a {
                    j.a.1
                } else {
                    j.b.map_or(0, |(_, n)| n)
                }
            };
            let (butt_pos, butt_q) = {
                let s = &self.world.bodies[butt_i].structure;
                (s.position[butt_node], s.orientation[butt_node])
            };
            let local = butt_q.conjugate() * (world_at - butt_pos);
            let frame = butt_q.conjugate();
            let j = self.world.joint_mut(k);
            if root_side_a {
                j.a = (butt_i, butt_node);
                j.at_a = local;
                j.frame_a = frame;
            } else {
                j.b = Some((butt_i, butt_node));
                j.at_b = local;
                j.frame_b = frame;
            }
            j.multipliers = creeer_physics::world::joint::Multipliers::default();
            j.applied = creeer_physics::world::joint::Applied(DVec3::ZERO);
        }
        let mut woken: Vec<usize> = Vec::new();
        for part_i in parts {
            if !woken.contains(&part_i) {
                woken.push(part_i);
            }
        }
        for i in woken {
            if let Some(body) = self.world.bodies.get_mut(i) {
                body.wake();
            }
        }
    }
}
