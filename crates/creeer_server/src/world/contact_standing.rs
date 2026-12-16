//! Standing-tree contact work, split from `contact_work.rs` (400-line limit): one strike
//! handler promoting the lower stem and checking the plastic stress block (ADR-0047).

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
    /// the player's look `way` (both locked with the swing): casts the curved lower stem
    /// (`SolidBody`) from behind that point along that way — the solid knows its own bowed
    /// shape, so the blow lands on the aimed face at the aimed height — carves the wedge
    /// or kerf there, and checks the plastic stress block along the grain (ADR-0047).
    pub(super) fn contact_standing_tree(
        &mut self,
        by: EntityId,
        tree: u64,
        at: DVec3,
        way: DVec3,
        (swing, locked): (&Swing, &LockedHead),
    ) -> Option<(DVec3, creeer_net::message::StruckMember)> {
        let (standing, grown) = self.standing(tree)?;
        let forest = Arc::clone(self.trees.forest.as_ref()?);
        let species = &forest.species[usize::from(standing.species)];
        let centre = self.world.bodies[self.index(by)?].structure.position[0];
        let leaned_turn =
            spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
        let up = character::plumb(&self.world, centre);
        // Reach at the aimed point, by the one law (`reach::within`): the same predicate
        // the client offered by and the server accepted by.
        if !reach::within(centre, up, at) {
            return None;
        }
        let inv = leaned_turn.conjugate();
        let aimed_local = inv * (at - standing.base);
        let z = aimed_local.z;
        let way_local = (inv * way).normalize_or(DVec3::X);
        let energy = swing.energy;

        // Resolved before the standing entry borrows `self` mutably below.
        let law = self.workpiece_law(&species.wood);
        let friction = self.tool_friction(&locked.material, &species.wood);
        let edge_world = self.locked_edge_world(locked);
        let existing = self.trees.cuts.get(&tree).cloned();
        let solid = self.solids.standing.entry(tree).or_insert_with(|| {
            super::spawn::standing_stem_solid(&grown, &species.wood, z, existing.as_ref())
        });
        // The drive azimuth: the look's horizontal component in the stem frame, falling
        // back to squarely into the aimed face when the look is near-vertical. The cast
        // and the wedge both follow it (see the cast below).
        let facing = (aimed_local - grown.centreline_at(z))
            .reject_from(DVec3::Z)
            .normalize_or(DVec3::X);
        let drive_dir = way_local.reject_from(DVec3::Z).normalize_or(-facing);
        // From behind the aimed point, along the look's azimuth at the aimed height: a
        // point a hand's breadth inside the solid's true surface still casts from clear
        // air outside it. (The look's full pitch would migrate the entry point down the
        // ray blow by blow as the groove deepens, and the groove would dive below the
        // aimed height instead of deepening there — measured: the section at the aimed
        // height froze at 98% after five blows. The swing's azimuth is what finds the
        // face; its pitch is the arm's arc, not the groove's direction.)
        let ray_origin = aimed_local - drive_dir * 0.6;
        let Some(hit) = solid.raycast(ray_origin, drive_dir, 2.0) else {
            // Reached, but no wood along the look: say so, never silently nothing.
            self.note(by, "no wood there: the swing missed the stem".into());
            return None;
        };
        // The face struck: from the stem's own centreline at the hit's height toward the
        // hit (solid frame), horizontal. The edge runs across it, unless the
        // held tool's pose at the blow turns it along the grain (GS-3).
        let centre_pt = grown.centreline_at(hit.point.z);
        let from_dir = (hit.point - centre_pt)
            .reject_from(DVec3::Z)
            .normalize_or(-way_local.reject_from(DVec3::Z).normalize_or(DVec3::X));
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
            let e = inv * w;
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
            return Some((standing.base + leaned_turn * hit.point, member));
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
        let prev_sec = solid.slice_section(DVec3::new(0.0, 0.0, z), DVec3::Z);
        // Depth gained along this azimuth, measured on the solid itself: the first hit's
        // projection is the surface reference (the solid's true surface radius — flare
        // included — sits outside the analytic `r_z`, so measuring from `r_z` would bury
        // shallow cuts at zero). The legacy Cut volume still maps depth through `r_z`,
        // which its replay inverts at the same radius.
        let r_surf = grown.surface_radius(z);
        // The analytic radius only maps the gained depth into the legacy Cut summary
        // below, whose replay inverts at that same radius (`spawn::standing_stem_solid`).
        let r_z = grown.radius(z);
        // Projection from the centreline (the bowed axis the solid is built on), not
        // from the straight axis: depth on the aimed face from its true surface.
        let before_proj = (hit.point - centre_pt).dot(from_dir);
        // No hot data on this path, by construction (round-1 minor 5):
        // a standing stem persists as a Cut summary of notch depths,
        // which cannot carry compaction density/alloy — hot-working it
        // here would shed mass in-session and recreate it on reload
        // (LAWS 3/4). Grained hot standing matter needs save support
        // first (future-improvements, Heat); until then this path
        // never dents or sheds, whatever the pack states.
        let outcome = match apply_contact_hot(solid, &law, None, hit, &contact) {
            Ok(o) => o,
            Err(why) => {
                self.note(by, why.into());
                return Some((standing.base + leaned_turn * hit.point, member));
            }
        };
        // Depth gained along the struck face's azimuth, cast squarely at it from the
        // hit (outside the groove mouth, through it to its back wall).
        let depth_after = solid
            .raycast(hit.point + from_dir * 0.6, -from_dir, 2.0)
            .map_or(2.0 * r_surf, |h| {
                let after_proj = (h.point - grown.centreline_at(h.point.z)).dot(from_dir);
                (before_proj - after_proj).clamp(0.0, 2.0 * r_surf)
            });
        let sec = solid.slice_section(DVec3::new(0.0, 0.0, z), DVec3::Z);
        let hit_world = standing.base + leaned_turn * hit.point;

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

        // Keep the Cut summary (what a save keeps, LAWS 4/10) in step with
        // the solid actually played: store the legacy notch volume of the
        // depth gained on this azimuth (measured above, before/after). Replay
        // (`depth_of` in `standing_stem_solid`) inverts exactly that
        // volume, so a saved-and-loaded notch replays at the played depth
        // — accumulating the blow's raw removed volume instead would
        // replay ~33 mm for a ~240 mm played notch (ADR-0048).
        let azimuth = creeer_math::det::atan2(from_dir.y, from_dir.x);
        let cut_entry = self
            .trees
            .cuts
            .entry(tree)
            .or_insert_with(|| creeer_sim::trees::Cut::at(z));
        // Cumulative gained depth on this azimuth (the Cut summary stores its volume):
        // the delta is the segment-volume difference, so replay inverts it at `r_z`.
        // Only a notch at this blow's height counts: a blow elsewhere on the stem begins its own.
        let g_before = existing
            .as_ref()
            .filter(|c| (c.z - z).abs() < r_z)
            .map(|c| {
                c.notches(r_z)
                    .iter()
                    .filter(|n| {
                        creeer_sim::trees::chop::angle_between(n.azimuth, azimuth)
                            <= std::f64::consts::FRAC_PI_4
                    })
                    .map(|n| n.depth)
                    .fold(0.0, f64::max)
            })
            .unwrap_or(0.0);
        let vol_delta = creeer_sim::trees::chop::notch_volume(r_z, g_before + depth_after)
            - creeer_sim::trees::chop::notch_volume(r_z, g_before);
        if vol_delta > 0.0 {
            cut_entry.chop(azimuth, vol_delta);
        }
        // It goes over where this blow left too little wood, whichever notch that is.
        let mut cut_snap = cut_entry.clone();
        cut_snap.z = z;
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
                    let p3 = to_standing * DVec3::new(p2.x, p2.y, 0.0);
                    let w3 = (to_standing * DVec3::new(w2.x, w2.y, 0.0))
                        .truncate()
                        .normalize_or(w2);
                    (p3.truncate(), w3)
                });
                // The played solid goes to `down` itself: it severs it into stump and
                // butt, notch faces and all (no rebuild from the summary).
                self.go_over(tree, (&standing, &grown), &cut_snap, hinge);
                self.note(by, "it goes over".into());
            }
        }
        Some((hit_world, member))
    }
}
