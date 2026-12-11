//! Standing-tree contact work, split from `contact_work.rs` (400-line limit): one strike
//! handler promoting the lower stem and checking the plastic stress block (ADR-0047).

use super::locked_head::LockedHead;
use super::*;
use creeer_math::glam::DVec3;
use creeer_sim::reach;
use creeer_sim::solid::work::{Contact, WorkKind, apply_contact};
use creeer_sim::strike::Swing;
use creeer_sim::trees::spine;

impl ServerWorld {
    /// Unified strike handler on a standing tree (`tree`) at height `z`: carves a real 3D wedge
    /// or kerf into the curved lower stem (`SolidBody`) at the exact hit point and checks the
    /// plastic stress block along the grain (ADR-0047).
    pub(super) fn contact_standing_tree(
        &mut self,
        by: EntityId,
        tree: u64,
        z: f64,
        (swing, locked): (&Swing, &LockedHead),
    ) -> Option<(DVec3, creeer_net::message::StruckMember)> {
        let (standing, grown) = self.standing(tree)?;
        let forest = Arc::clone(self.trees.forest.as_ref()?);
        let species = &forest.species[usize::from(standing.species)];
        let centre = self.world.bodies[self.index(by)?].structure.position[0];
        let leaned_turn =
            spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
        let axis = standing.base + leaned_turn * DVec3::new(0.0, 0.0, z);
        let up = character::plumb(&self.world, centre);
        let hands = reach::hands(centre, up);
        let r_z = grown.radius(z);
        if (axis - hands).length() - r_z > reach::REACH {
            return None;
        }
        let energy = swing.energy;
        let inv = leaned_turn.conjugate();
        let striker_local = inv * (centre - standing.base);
        let from_dir = DVec3::new(striker_local.x, striker_local.y, 0.0).normalize_or(DVec3::X);
        let aim_local = -from_dir;
        let turned = self.blade_turned(by);
        // Edge tangent on the stem: horizontal (across grain) by default, vertical if turned.
        let horiz = DVec3::Z.cross(from_dir).normalize_or(DVec3::Y);
        let edge_local = if turned { DVec3::Z } else { horiz };

        // Resolved before the standing entry borrows `self` mutably below.
        let law = self.workpiece_law(&species.wood);
        let friction = self.tool_friction(&locked.material, &species.wood);
        let existing = self.trees.cuts.get(&tree).cloned();
        let solid = self.solids.standing.entry(tree).or_insert_with(|| {
            super::spawn::standing_stem_solid(&grown, &species.wood, z, existing.as_ref())
        });
        let ray_origin = DVec3::new(0.0, 0.0, z) + from_dir * (r_z + 0.6);
        let hit = solid.raycast(ray_origin, aim_local, 2.0)?;
        // The member struck, told with the blow so it sounds on its wood (stem about the blow, 0.8 m each way).
        let member = creeer_net::message::StruckMember {
            material: species.wood.clone(),
            a: standing.base + leaned_turn * DVec3::new(0.0, 0.0, (z - 0.8).max(0.0)),
            b: standing.base + leaned_turn * DVec3::new(0.0, 0.0, z + 0.8),
            radius: r_z,
        };
        let Some(law) = law else {
            self.note(by, format!("no material data for {}", species.wood));
            return Some((standing.base + leaned_turn * hit.point, member));
        };
        let contact = Contact {
            profile: locked.profile,
            hardness_pa: locked.hardness_pa,
            friction,
            aim_dir: aim_local,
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
        let before_proj = hit.point.dot(from_dir);
        let outcome = match apply_contact(solid, &law, hit, &contact) {
            Ok(o) => o,
            Err(why) => {
                self.note(by, why.into());
                return Some((standing.base + leaned_turn * hit.point, member));
            }
        };
        let depth_after = solid
            .raycast(ray_origin, aim_local, 2.0)
            .map_or(2.0 * r_surf, |h| {
                (before_proj - h.point.dot(from_dir)).clamp(0.0, 2.0 * r_surf)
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
        if outcome.kind == WorkKind::Peel && outcome.removed_m3 > 0.0 {
            self.lay_bark_strip(&species.wood, outcome.removed_m3 * grown.density, hit_world);
            self.note(by, format!("peeled bark from {}", species.name));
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
                // The played solid goes to `fell` itself: it severs it into stump and
                // butt, notch faces and all (no rebuild from the summary).
                self.fell(tree, (&standing, &grown), &cut_snap, hinge);
                self.note(by, "it goes over".into());
            }
        }
        Some((hit_world, member))
    }
}
