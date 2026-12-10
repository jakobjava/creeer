//! Unified physical tool-on-matter contact work (`docs/adr/0046-unified-solid-interactions.md`).
//!
//! One authoritative pipeline handles standing trees, felled logs, loose wood, carved solids,
//! brittle rocks, and powered circular saws via [`creeer_sim::solid::work::plan_cut`]:
//! - Zero mode menus; action (notch, cleave, saw, peel, bore, chip) emerges from tool profile,
//!   blade alignment, surface type, and material grain.
//! - Standing trees lazily promote their lower curved trunk (using `trees::spine::mesh_turn` —
//!   zero straightening pop!) and fall naturally when the plastic stress block of what is left
//!   is spent (`CrossSection::utilisation >= 1.0`, ADR-0047).
//! - Consistent Archard tool wear and attenuated binding force across every strike.

use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::items::{Bulk, ContactProfile, Form, Item, Piece};
use creeer_sim::reach;
use creeer_sim::solid::work::{WorkKind, WorkTool, plan_cut};
use creeer_sim::strike::Swing;
use creeer_sim::trees::spine;

/// Minimum Vickers hardness ratio (`tool / rock`) required to chip/knap brittle stone
/// (granite/limestone hammerstones & steel hammers knap chert; soft wood sticks cannot).
pub(super) const HARDNESS_RATIO: f64 = 0.25;

impl ServerWorld {
    /// Pair friction of a head of material `head` on workpiece `workpiece` from
    /// the pack table; 0 (a frictionless edge) only where no pack data loaded.
    fn tool_friction(&self, head: &str, workpiece: &str) -> f64 {
        self.items
            .densities
            .as_ref()
            .and_then(|d| d.friction(head, workpiece))
            .unwrap_or(0.0)
    }

    /// Extracts the active striking tool's [`WorkTool`] (contact profile, hardness,
    /// energy, pair friction on `workpiece`) for avatar `by`. Works identically
    /// for creative catalogue tools and hand-made survival tools. Catalogue heads
    /// are steel (`Tool::to_item` assumes the same; tools-as-items is W3-4's row).
    pub(super) fn work_tool_of(
        &self,
        by: EntityId,
        tool: Option<u8>,
        energy: f64,
        workpiece: &str,
    ) -> WorkTool {
        if let Some(t) = tool
            && let Some(cat) = self.tools.get(usize::from(t))
        {
            return WorkTool {
                profile: cat.contact_profile(),
                hardness: cat.hardness,
                energy,
                friction: self.tool_friction("steel_s235", workpiece),
            };
        }
        if let Some(held) = self.carried(by).and_then(|c| self.items.bodies.get(&c))
            && let Some(head) = held.head()
        {
            let hardness = self
                .items
                .densities
                .as_ref()
                .and_then(|d| d.hardness(&head.material))
                .unwrap_or(0.0);
            return WorkTool {
                profile: head.contact(),
                hardness,
                energy,
                friction: self.tool_friction(&head.material, workpiece),
            };
        }
        // A bare hand: its hardness and edge friction are the `hand` material's
        // data (0 where no densities loaded: it then chips nothing).
        WorkTool {
            profile: ContactProfile::Blunt { tip_radius: 0.03 },
            hardness: self
                .items
                .densities
                .as_ref()
                .and_then(|d| d.hardness("hand"))
                .unwrap_or(0.0),
            energy,
            friction: self.tool_friction("hand", workpiece),
        }
    }

    /// Tags a freshly built `body` of `material` with its pack self friction and
    /// law restitution (the kernel's untagged fallback stays where data is absent).
    pub(crate) fn tag_surface(&self, body: &mut Body, material: &str) {
        if let Some(d) = &self.items.densities {
            d.tag(body, material);
        }
    }

    /// The workpiece law of `material` from pack data, or `None` where the packs
    /// carry none (a loose ground, or no densities loaded): the strike is then
    /// refused with a note, never panicked on (a shipped pack's missing law is
    /// a validator error at load, not a runtime surprise).
    fn workpiece_law(&self, material: &str) -> Option<creeer_materials::MatterLaw> {
        self.items.densities.as_ref().and_then(|d| d.law(material))
    }

    /// Unified strike handler on a standing tree (`tree`) at height `z`: carves a real 3D wedge
    /// or kerf into the curved lower stem (`SolidBody`) at the exact hit point and checks the
    /// plastic stress block along the grain (ADR-0047).
    pub(super) fn contact_standing_tree(
        &mut self,
        by: EntityId,
        tree: u64,
        z: f64,
        (swing, tool): (&Swing, Option<u8>),
    ) -> Option<DVec3> {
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
        let work_tool = self.work_tool_of(by, tool, energy, &species.wood);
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
        let existing = self.trees.cuts.get(&tree).cloned();
        let solid = self.solids.standing.entry(tree).or_insert_with(|| {
            super::spawn::standing_stem_solid(&grown, &species.wood, z, existing.as_ref())
        });
        let ray_origin = DVec3::new(0.0, 0.0, z) + from_dir * (r_z + 0.6);
        let hit = solid.raycast(ray_origin, aim_local, 2.0)?;
        let Some(law) = law else {
            self.note(by, format!("no material data for {}", species.wood));
            return Some(standing.base + leaned_turn * hit.point);
        };
        let plan = match plan_cut(solid, &law, hit, aim_local, edge_local, work_tool) {
            Ok(p) => p,
            Err(why) => {
                self.note(by, why.into());
                return Some(standing.base + leaned_turn * hit.point);
            }
        };
        let prev_sec = solid.slice_section(DVec3::new(0.0, 0.0, z), DVec3::Z);
        // Depth gained along this azimuth, measured on the solid itself: the first hit's
        // projection is the surface reference (the solid's true surface radius — flare
        // included — sits outside the analytic `r_z`, so measuring from `r_z` would bury
        // shallow cuts at zero). The legacy Cut volume still maps depth through `r_z`,
        // which its replay inverts at the same radius.
        let r_surf = grown.surface_radius(z);
        let before_proj = hit.point.dot(from_dir);
        let res = solid.apply(plan.cut);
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
            res.removed_volume,
            (impulse, super::making::CONTACT),
        );
        self.binding_bears(by, force);
        if work_tool.hardness > 0.0 && res.removed_volume > 0.0 {
            let wear = energy * 1e-12 / (work_tool.hardness / 1e9).max(0.1);
            self.wear_head(by, tool, wear);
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
        let g_before = existing
            .as_ref()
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
        let cut_snap = cut_entry.clone();
        self.trees.log.push(tree);

        // Spawn exact mass-conserving chips or bark strip from what was removed.
        if plan.kind == WorkKind::Peel && res.removed_volume > 0.0 {
            self.lay_bark_strip(&species.wood, res.removed_volume * grown.density, hit_world);
            self.note(by, format!("peeled bark from {}", species.name));
            return Some(hit_world);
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
                self.solids.standing.remove(&tree);
                self.fell(tree, (&standing, &grown), &cut_snap, hinge);
                self.note(by, "it goes over".into());
            }
        }
        Some(hit_world)
    }

    /// Unified strike handler on any dynamic body (`SolidBody`, felled log, loose wooden piece,
    /// built member, or brittle stone). Returns `Some(volume_removed)` if handled as matter work.
    pub(super) fn contact_body(
        &mut self,
        by: EntityId,
        id: EntityId,
        (at, way): (DVec3, DVec3),
        (energy, tool): (f64, Option<u8>),
    ) -> Option<f64> {
        // 1. Felled tree part with branches still attached: limb near branches, or buck across
        //    preserving crown biomass on the upper section (clean limbed logs become SolidBody!).
        if let Some(vol) = self.try_limb_or_buck_crowned(by, id, (at, way), (energy, tool)) {
            return Some(vol);
        }
        // 2. Built FEA structure member: cut member cleanly.
        if let Some(vol) = self.cut_member(by, id, at, (energy, tool)) {
            return Some(vol);
        }
        // 3. Workable solid (already a SolidBody, felled limbed log, or loose wooden Item::Piece).
        let is_wood_workable = self
            .solids
            .bodies
            .get(&id)
            .is_some_and(|s| s.grain.is_some())
            || self.trees.parts.contains_key(&id)
            || self.items.bodies.get(&id).is_some_and(|item| {
                matches!(item, Item::Piece(p, inside) if inside.is_empty() && p.wall == 0.0
                    && self.items.densities.as_ref().is_some_and(|d| d.is_wood(&p.material)))
            });
        if !is_wood_workable {
            return None;
        }

        // Staged promotion (C6): transform with the effective orientation
        // (`body * align`); nothing persists unless a changed cut commits.
        let (mut solid, align) = self.ensure_solid(id)?;
        let idx = self.index(id)?;
        let s = &self.world.bodies[idx].structure;
        let (pos, turn) = (s.position[0], (s.orientation[0] * align).normalize());
        let inv = turn.conjugate();
        let aim_local = (inv * way).normalize_or(DVec3::NEG_Z);
        let at_local = inv * (at - pos);
        let hit = solid
            .raycast(at_local - aim_local * 0.45, aim_local, 1.5)
            .or_else(|| solid.raycast(at_local - aim_local * 0.8, aim_local, 2.5))?;

        let grain = solid.grain.unwrap_or(DVec3::Z);
        let turned = self.blade_turned(by);
        // Compute natural blade orientation in body-local space:
        // turned == false -> across grain; turned == true -> along grain (cleave / rip planks!).
        let perp_grain = grain
            .cross(hit.normal)
            .normalize_or(hit.normal.any_orthonormal_vector());
        let edge_local = if turned { grain } else { perp_grain };

        let Some(law) = self.workpiece_law(&solid.material) else {
            self.note(by, format!("no material data for {}", solid.material));
            return Some(0.0);
        };
        let work_tool = self.work_tool_of(by, tool, energy, &solid.material);
        let plan = match plan_cut(&solid, &law, hit, aim_local, edge_local, work_tool) {
            Ok(p) => p,
            Err(why) => {
                self.note(by, why.into());
                return Some(0.0);
            }
        };
        let cut_msg = plan.cut.clone();
        let res = solid.apply(plan.cut);
        if !res.changed {
            return Some(0.0);
        }
        let material_name = solid.material.clone();
        let density = solid.density;
        let removed_mass = res.removed_volume * density;

        // Archard wear on the working head.
        if work_tool.hardness > 0.0 {
            let wear = energy * 1e-12 / (work_tool.hardness / 1e9).max(0.1);
            self.wear_head(by, tool, wear);
        }

        // Spawn conserved wood chips / sawdust or peeled bark strip.
        let hit_world = pos + turn * hit.point;
        if plan.kind == WorkKind::Peel {
            self.lay_bark_strip(&material_name, removed_mass, hit_world);
        } else if removed_mass > 1e-4 {
            self.lay_wood_chips(&material_name, density, removed_mass, hit_world);
        }

        let count = self.commit_solid(id, solid, Some(cut_msg));
        let msg = match (plan.kind, count) {
            (WorkKind::Cleave, n) if n >= 2 => format!("cleaved along grain into {n} pieces"),
            (WorkKind::Cleave, _) => "split deepening along grain".into(),
            (WorkKind::Saw, n) if n >= 2 => format!("sawn through into {n} pieces"),
            (WorkKind::Saw, _) => "saw kerf deepened".into(),
            (WorkKind::Peel, _) => "peeled bark".into(),
            (WorkKind::Notch, n) if n >= 2 => format!("cut through into {n} pieces"),
            (WorkKind::Notch, _) => "notch carved".into(),
            (WorkKind::Bore, _) => "hole bored".into(),
            (WorkKind::Chip, _) => "chipped".into(),
        };
        self.note(by, msg);
        Some(res.removed_volume)
    }

    /// Lays `mass` kg of wood chips/sawdust of `material` at `at`.
    pub(super) fn lay_wood_chips(&mut self, material: &str, density: f64, mass: f64, at: DVec3) {
        if mass <= 0.0 {
            return;
        }
        let chips = Item::Bulk(Bulk {
            mass,
            composition: vec![(material.to_owned(), 1.0)],
            temperature: 288.15,
            specific_heat: 2700.0,
            grain: 0.03,
            bulk_density: 0.35 * density,
        });
        let up = character::plumb(&self.world, at);
        self.lay(chips, at, DQuat::from_rotation_arc(DVec3::Z, up));
    }

    /// Lays a real mass-conserving bark strip peeled from wood at `at`.
    pub(super) fn lay_bark_strip(&mut self, _wood: &str, mass: f64, at: DVec3) {
        let bast_name = "spruce_bast";
        let rho = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.of(bast_name))
            .unwrap_or(450.0);
        let vol = (mass / rho).max(1e-5);
        let width = 0.07;
        let thick = creeer_sim::making::BARK;
        let length = (vol / (width * thick)).clamp(0.25, 1.10);
        let strip = Item::Piece(
            Piece::solid(
                bast_name,
                rho,
                Form::Block {
                    size: DVec3::new(length, width, thick),
                },
            ),
            Vec::new(),
        );
        let up = character::plumb(&self.world, at);
        let (side, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        self.lay(
            strip,
            at + side * 0.18 + up * 0.08,
            DQuat::from_rotation_arc(DVec3::Z, up),
        );
    }
}
