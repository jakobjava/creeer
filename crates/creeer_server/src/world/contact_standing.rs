//! Standing-tree contact work, split from `contact_work.rs` (400-line limit): one strike
//! handler on the rooted stem piece (GS-9) checking the plastic stress block (ADR-0047).
//! The solid is the only record: no summary mirrors a blow into a second bookkeeping
//! map — what a save keeps is the stem piece's own shape.

use super::locked_head::LockedHead;
use super::*;
use creeer_math::glam::DVec3;
use creeer_sim::reach;
use creeer_sim::solid::SolidCut;
use creeer_sim::solid::work::{Contact, apply_contact_hot};
use creeer_sim::strike::Swing;
use creeer_sim::trees::spine;

impl ServerWorld {
    /// Unified strike handler on a standing tree (`tree`) at the aimed point `at`, along
    /// the player's look `way` (both locked with the swing): the tree is materialised
    /// as its rooted compound on demand, then the curved stem piece
    /// (`solids.bodies[root]`, full height from birth) is cast from behind that point
    /// along that way — the solid knows its own bowed shape, so the blow lands on the
    /// aimed face at the aimed height — carves the wedge or kerf there, commits it
    /// back onto the stem piece in its own frame, and checks the plastic stress
    /// block along the grain (ADR-0047); what is left too little lets the handler
    /// call `go_over` on the section and hinge that blow left.
    pub(super) fn contact_standing_tree(
        &mut self,
        by: EntityId,
        tree: u64,
        at: DVec3,
        way: DVec3,
        (swing, locked): (&Swing, &LockedHead),
    ) -> Option<(DVec3, creeer_net::message::StruckMember)> {
        let root = self.ensure_rooted(tree)?;
        let (standing, grown) = self.standing(tree)?;
        let forest = Arc::clone(self.trees.forest.as_ref()?);
        let species = &forest.species[usize::from(standing.species)];
        let centre = self.world.bodies[self.index(by)?].structure.position[0];
        let leaned_turn =
            spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
        let (porigin, pturn) = self.piece_world_pose(root)?;
        let inv_piece = pturn.conjugate();
        // Stem-frame <-> stem-piece conversions (the piece frame is the stem
        // frame carried by its world pose; commits may have recentred it).
        let to_piece =
            |stem_pt: DVec3| inv_piece * ((standing.base + leaned_turn * stem_pt) - porigin);
        let to_stem = |piece_pt: DVec3| {
            leaned_turn.conjugate() * ((porigin + pturn * piece_pt) - standing.base)
        };
        let up = character::plumb(&self.world, centre);
        // Reach at the aimed point, by the one law (`reach::within`): the same predicate
        // the client offered by and the server accepted by.
        if !reach::within(centre, up, at) {
            return None;
        }
        let aimed_stem_local = leaned_turn.conjugate() * (at - standing.base);
        let z = aimed_stem_local.z;
        let aimed_piece = inv_piece * (at - porigin);
        let way_piece = (inv_piece * way).normalize_or(DVec3::X);
        let energy = swing.energy;

        // Resolved before the stem piece is borrowed mutably below.
        let law = self.workpiece_law(&species.wood);
        let friction = self.tool_friction(&locked.material, &species.wood);
        let edge_world = self.locked_edge_world(locked);
        let mut solid = self.solids.bodies.get(&root)?.clone();
        // The drive azimuth: the look's horizontal component in the stem frame, falling
        // back to squarely into the aimed face when the look is near-vertical. The cast
        // and the wedge both follow it (see the cast below).
        let facing = (aimed_piece - to_piece(grown.centreline_at(z)))
            .reject_from(DVec3::Z)
            .normalize_or(DVec3::X);
        let drive_dir = way_piece.reject_from(DVec3::Z).normalize_or(-facing);
        // From behind the aimed point, along the look's azimuth at the aimed height: a
        // point a hand's breadth inside the solid's true surface still casts from clear
        // air outside it. (The look's full pitch would migrate the entry point down the
        // ray blow by blow as the groove deepens, and the groove would dive below the
        // aimed height instead of deepening there — measured: the section at the aimed
        // height froze at 98% after five blows. The swing's azimuth is what finds the
        // face; its pitch is the arm's arc, not the groove's direction.)
        let ray_origin = aimed_piece - drive_dir * 0.6;
        let Some(hit) = solid.raycast(ray_origin, drive_dir, 2.0) else {
            // Reached, but no wood along the look: say so, never silently nothing.
            eprintln!("DBG miss ray_origin {:?} drive {:?} z {} solidbounds {:?} aimed_piece {:?} way_piece {:?} at {:?} way {:?}", ray_origin, drive_dir, z, solid.bounds(), aimed_piece, way_piece, at, way);
            self.note(by, "no wood there: the swing missed the stem".into());
            return None;
        };
        // The wedge drives along the same azimuth the cast followed: the penetration
        // the contact law sizes is the edge driving into the face, along its azimuth
        // (a grazing azimuth still glances or peels, as `apply_contact` judges it
        // against the hit's normal).
        let horiz = DVec3::Z.cross(drive_dir).normalize_or(DVec3::Y);
        // GS-3 round 1: a derived edge parallel to the drive degenerates
        // under sizing's projection (it would substitute an arbitrary
        // orthonormal azimuth) — take the across-grain fallback here, at
        // the caller, exactly as a no-edge head does. 1e-9 is the
        // unit-edge degeneracy threshold (the edge is unit-length).
        let edge_local = edge_world.map_or(horiz, |w| {
            let e = inv_piece * w;
            let projected = e - drive_dir * e.dot(drive_dir);
            if projected.length_squared() <= 1e-18 {
                horiz
            } else {
                e
            }
        });
        // The member struck, told with the blow so it sounds on its wood (the stem about
        // the blow on its centreline, 0.8 m each way, at the solid's surface radius).
        let member = creeer_net::message::StruckMember {
            material: species.wood.clone(),
            a: standing.base + leaned_turn * grown.centreline_at((z - 0.8).max(0.0)),
            b: standing.base + leaned_turn * grown.centreline_at(z + 0.8),
            radius: grown.surface_radius(z),
        };
        let Some(law) = law else {
            self.note(by, format!("no material data for {}", species.wood));
            return Some((porigin + pturn * hit.point, member));
        };
        // A peel that cannot be laid refuses before any mass moves.
        if law.bark_thickness.is_some()
            && let Err(why) = Self::check_peel_layable(
                self.items.densities.as_ref(),
                &species.wood,
                law.bark_thickness,
                grown.density,
            )
        {
            self.note(by, why);
            return Some((standing.base + leaned_turn * hit.point, member));
        }
        let contact = Contact {
            profile: locked.profile,
            hardness_pa: locked.hardness_pa,
            friction,
            aim_dir: drive_dir,
            edge_dir: edge_local,
            energy_j: energy,
            impulse_n_s: swing.mass * swing.speed,
        };
        let slice_at = to_piece(DVec3::new(0.0, 0.0, z));
        let prev_sec = solid.slice_section(slice_at, DVec3::Z);
        // No hot data on this path, by construction: a standing stem's heat
        // state has no contact callers yet (the solid spec carries heat since
        // save v26, but a hot-working blow on a living tree is future work —
        // `docs/future-improvements.md`, Heat); until then this path never
        // dents or sheds, whatever the pack states.
        let outcome = match apply_contact_hot(&mut solid, &law, None, hit, &contact) {
            Ok(o) => o,
            Err(why) => {
                self.note(by, why.into());
                return Some((porigin + pturn * hit.point, member));
            }
        };
        let sec = solid.slice_section(slice_at, DVec3::Z);
        let hit_world = porigin + pturn * hit.point;

        // Archard wear & attenuated binding load (consistent across all work).
        let impulse = swing.mass * swing.speed;
        let force = creeer_sim::dig::peak_force(
            energy,
            outcome.removed_m3,
            (impulse, super::making::CONTACT),
        );
        if let Some(entity) = locked.entity {
            self.binding_bears(by, entity, force);
            self.wear_head(entity, outcome.wear_m3);
        }

        // The blow commits onto the stem piece itself (the only record): in
        // its own frame while it stays one piece, through the compound commit
        // when the groove parts it. The last blow's height is kept for the
        // telling (`TreeCut.z`); no summary volume is mirrored anywhere.
        if outcome.changed {
            if solid.components_with_law(Some(&law)).len() > 1 {
                self.commit_solid(root, solid.clone(), Some(outcome.cut.clone()));
            } else {
                self.replace_stem_piece(root, solid.clone());
            }
        }
        self.trees.rooted_cut.insert(tree, z);
        self.trees.log.push(tree);

        // Spawn exact mass-conserving chips or bark strip from what was removed: per blow,
        // from the volume this blow actually took (the fall lays no summary chips any more).
        if let SolidCut::Peel { radius, .. } = &outcome.cut
            && outcome.removed_m3 > 0.0
        {
            match self.lay_bark_strips(
                &species.wood,
                outcome.removed_m3 * grown.density,
                hit_world,
                *radius,
                law.bark_thickness,
                Some(grown.density),
            ) {
                Ok(()) => self.note(by, "a strip of bark came off".into()),
                Err(why) => self.note(by, why),
            }
            return Some((hit_world, member));
        }
        if outcome.removed_m3 > 0.0 {
            self.lay_wood_chips(
                &species.wood,
                grown.density,
                outcome.removed_m3 * grown.density,
                hit_world,
            );
        }

        // Check the plastic stress block of what is left (ADR-0047): the load is the tree's
        // own weight through its lean, bow and crown (stem-local, the frame this section is
        // sliced in), moved by the world's wind turned into that same frame.
        let wind_world = self
            .surroundings
            .sky
            .as_ref()
            .map_or(DVec3::ZERO, |s| s.wind);
        let (weight, load_at) = grown.load_at(species, z, leaned_turn.conjugate() * wind_world);
        match sec {
            Some(s)
                if s.utilisation(weight, load_at, species.bending, species.compression) < 1.0 =>
            {
                // Still standing: no note totals the cut (LAWS 8: no percentages — the
                // notch deepening and the chips on the ground are what is seen).
            }
            held => {
                let to_standing = standing.turn.conjugate() * leaned_turn;
                let hinge = held.or(prev_sec).map(|s| {
                    let (p2, w2) = s.hinge(load_at);
                    let p_piece = slice_at + DVec3::new(p2.x, p2.y, 0.0);
                    let w_piece = DVec3::new(w2.x, w2.y, 0.0);
                    let p_stem = to_stem(p_piece);
                    let w_stem = leaned_turn.conjugate() * (pturn * w_piece);
                    let p3 = to_standing * DVec3::new(p_stem.x, p_stem.y, 0.0);
                    let w3 = (to_standing * DVec3::new(w_stem.x, w_stem.y, 0.0))
                        .truncate()
                        .normalize_or(w2);
                    (p3.truncate(), w3)
                });
                // The played solid goes over itself: `go_over` severs the
                // rooted stem piece at the failing section, stump and butt
                // notch faces and all (no rebuild from any summary).
                self.go_over(tree, (&standing, &grown), z, hinge);
                self.note(by, "it goes over".into());
            }
        }
        Some((hit_world, member))
    }
}
