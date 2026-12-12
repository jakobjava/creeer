//! Unified physical tool-on-matter contact work (`docs/adr/0046-unified-solid-interactions.md`).
//!
//! One authoritative pipeline handles standing trees, felled logs, loose wood, carved solids,
//! brittle rocks, and powered circular saws via [`creeer_sim::solid::work::apply_contact`]:
//! - Zero mode menus; action (notch, cleave, saw, peel, bore, chip) emerges from tool profile,
//!   blade alignment, surface type, and material grain.
//! - Standing trees lazily promote their lower curved trunk (using `trees::spine::mesh_turn` —
//!   zero straightening pop!) and fall naturally when the plastic stress block of what is left
//!   is spent (`CrossSection::utilisation >= 1.0`, ADR-0047).
//! - Consistent Archard tool wear and attenuated binding force across every strike.

use super::locked_head::LockedHead;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::items::{Bulk, Form, Item, Piece};
use creeer_sim::solid::work::{Contact, WorkKind, apply_contact};

impl ServerWorld {
    /// Pair friction of a head of material `head` on workpiece `workpiece` from
    /// the pack table; 0 (a frictionless edge) only where no pack data loaded.
    pub(super) fn tool_friction(&self, head: &str, workpiece: &str) -> f64 {
        self.items
            .densities
            .as_ref()
            .and_then(|d| d.friction(head, workpiece))
            .unwrap_or(0.0)
    }

    /// The [`Contact`] of a swing's locked head (W3-4) at `energy` (J) on
    /// `workpiece`, travelling `aim` with edge `edge`: profile and hardness
    /// locked at the swing's start, pair friction resolved here on the
    /// workpiece it actually meets. The one striking source: the held
    /// entity's head piece, never a catalogue row.
    pub(super) fn locked_contact(
        &self,
        locked: &LockedHead,
        energy: f64,
        impulse: f64,
        workpiece: &str,
        aim: DVec3,
        edge: DVec3,
    ) -> Contact {
        Contact {
            profile: locked.profile,
            hardness_pa: locked.hardness_pa,
            friction: self.tool_friction(&locked.material, workpiece),
            aim_dir: aim,
            edge_dir: edge,
            energy_j: energy,
            impulse_n_s: impulse,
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
    pub(super) fn workpiece_law(&self, material: &str) -> Option<creeer_materials::MatterLaw> {
        self.items.densities.as_ref().and_then(|d| d.law(material))
    }

    /// The grain size (m) of `material`: its law's grain where the pack
    /// law carries one, else its geology entry's (the shipped rock laws
    /// state neither consistently; both tables agree where both speak).
    pub(super) fn grain_of(&self, material: &str, law: &creeer_materials::MatterLaw) -> f64 {
        law.grain_size.unwrap_or_else(|| {
            self.items
                .densities
                .as_ref()
                .and_then(|d| d.breaks(material))
                .map_or(0.0, |b| b.grain)
        })
    }

    /// Unified strike handler on any dynamic body (`SolidBody`, felled log, loose wooden piece,
    /// built member, or brittle stone). Returns `Some(volume_removed)` if handled as matter work.
    pub(super) fn contact_body(
        &mut self,
        by: EntityId,
        id: EntityId,
        (at, way): (DVec3, DVec3),
        (energy, impulse, locked): (f64, f64, &LockedHead),
    ) -> Option<f64> {
        // 1. Felled tree part with branches still attached: limb near branches, or buck across
        //    preserving crown biomass on the upper section (clean limbed logs become SolidBody!).
        if let Some(vol) = self.try_limb_or_buck_crowned(by, id, (at, way), (energy, locked)) {
            return Some(vol);
        }
        // 2. Built FEA structure member: cut member cleanly.
        if let Some(vol) = self.cut_member(by, id, at, (energy, locked)) {
            return Some(vol);
        }
        self.work_body(Some(by), id, (at, way), (energy, impulse, locked))
    }

    /// A machine hammer blow (the trip cam) through the generic path:
    /// its own point, impulse way and energy, told to nobody (W3-5).
    pub(super) fn cam_contact(&mut self, target: EntityId, at: DVec3, impulse: DVec3, energy: f64) {
        let way = impulse.normalize_or_zero();
        if way == DVec3::ZERO {
            return;
        }
        let head = super::locked_head::LockedHead::cam();
        self.work_body(None, target, (at, way), (energy, impulse.length(), &head));
    }

    /// The generic contact path itself, grained or grainless alike: the
    /// struck material's law decides what the contact does (wood
    /// notch/cleave/saw/peel, stone chip, bore) through the one sizing in
    /// `apply_contact`. `by` is the striker told of the outcome (none for
    /// a machine blow, which tells nobody). Returns the volume removed.
    pub(super) fn work_body(
        &mut self,
        by: Option<EntityId>,
        id: EntityId,
        (at, way): (DVec3, DVec3),
        (energy, impulse, locked): (f64, f64, &LockedHead),
    ) -> Option<f64> {
        // 3. Workable matter (already a SolidBody, a felled part, or a
        //    loose solid piece): any material. Containers (hollow
        //    pieces) stay unworked.
        let workable = self.solids.bodies.contains_key(&id)
            || self.trees.parts.contains_key(&id)
            || self.items.bodies.get(&id).is_some_and(
                |item| matches!(item, Item::Piece(p, inside) if inside.is_empty() && p.wall == 0.0),
            );
        if !workable {
            return None;
        }

        // Staged promotion (C6): transform with the effective orientation
        // (`body * align`); nothing persists unless a changed cut commits.
        let (mut solid, align) = self.ensure_solid(id)?;
        let idx = self.index(id)?;
        let s = &self.world.bodies[idx].structure;
        let (pos, turn) = (s.position[0], (s.orientation[0] * align).normalize());
        let (vel, spin) = (s.velocity[0], s.angular_velocity[0]);
        let inv = turn.conjugate();
        let aim_local = (inv * way).normalize_or(DVec3::NEG_Z);
        let at_local = inv * (at - pos);
        let hit = solid
            .raycast(at_local - aim_local * 0.45, aim_local, 1.5)
            .or_else(|| solid.raycast(at_local - aim_local * 0.8, aim_local, 2.5))?;

        let grain = solid.grain.unwrap_or(DVec3::Z);
        let turned = by.is_some_and(|b| self.blade_turned(b));
        // Compute natural blade orientation in body-local space:
        // turned == false -> across grain; turned == true -> along grain (cleave / rip planks!).
        let perp_grain = grain
            .cross(hit.normal)
            .normalize_or(hit.normal.any_orthonormal_vector());
        let edge_local = if turned { grain } else { perp_grain };

        let Some(law) = self.workpiece_law(&solid.material) else {
            if let Some(by) = by {
                self.note(by, format!("no material data for {}", solid.material));
            }
            return Some(0.0);
        };
        let contact = self.locked_contact(
            locked,
            energy,
            impulse,
            &solid.material,
            aim_local,
            edge_local,
        );
        let outcome = match apply_contact(&mut solid, &law, hit, &contact) {
            Ok(o) => o,
            Err(why) => {
                if let Some(by) = by {
                    self.note(by, why.into());
                }
                return Some(0.0);
            }
        };
        if !outcome.changed {
            return Some(0.0);
        }
        let cut_msg = outcome.cut.clone();
        let material_name = solid.material.clone();
        let density = solid.density;
        let removed_mass = outcome.removed_m3 * density;

        // Archard wear on the working head (sized in `apply_contact`).
        if let Some(entity) = locked.entity {
            self.wear_head(entity, outcome.wear_m3);
        }

        // What came off, conserved whole: peeled bark, a stone flake or
        // grit, or wood chips/sawdust.
        let hit_world = pos + turn * hit.point;
        let mut chip_note: Option<String> = None;
        if outcome.kind == WorkKind::Peel {
            self.lay_bark_strip(&material_name, removed_mass, hit_world);
        } else if outcome.kind == WorkKind::Chip {
            let n_w = (turn * hit.normal).normalize_or(DVec3::Z);
            let e0 = turn * edge_local;
            let e_w = (e0 - n_w * e0.dot(n_w)).normalize_or(n_w.any_orthonormal_vector());
            let a_w = n_w.cross(e_w);
            chip_note = Some(self.lay_chip_outcome(
                &material_name,
                density,
                self.grain_of(&material_name, &law),
                outcome.removed_m3,
                hit_world,
                (e_w, a_w, n_w),
                vel,
                spin,
                pos,
            ));
        } else if removed_mass > 1e-4 {
            self.lay_bulk(
                &material_name,
                density,
                removed_mass,
                hit_world,
                0.03,
                0.35,
                2700.0,
                0.0,
            );
        }

        // A chip split off after the cut: told as the whole shape (one cut message follows one
        // revision). A stone chip's own note (a flake/grit laid above) takes precedence.
        let told = outcome.chips.is_empty().then_some(cut_msg);
        let count = self.commit_solid(id, solid, told);
        let msg = chip_note.unwrap_or_else(|| match (outcome.kind, count) {
            (WorkKind::Cleave, n) if n >= 2 => format!("cleaved along grain into {n} pieces"),
            (WorkKind::Cleave, _) => "split deepening along grain".into(),
            (WorkKind::Saw, n) if n >= 2 => format!("sawn through into {n} pieces"),
            (WorkKind::Saw, _) => "saw kerf deepened".into(),
            (WorkKind::Peel, _) => "peeled bark".into(),
            (WorkKind::Notch, n) if n >= 2 => format!("cut through into {n} pieces"),
            (WorkKind::Notch, _) => "notch carved".into(),
            (WorkKind::Bore, _) => "hole bored".into(),
            (WorkKind::Chip, _) => "chipped".into(),
        });
        if let Some(by) = by {
            self.note(by, msg);
        }
        Some(outcome.removed_m3)
    }

    /// Lays `mass` kg of loose `material` at `at` (offset `side_m` along
    /// the ground's tangent): wood chips (grain 0.03 m, packing to 35 %
    /// solid, wood's specific heat) or stone grit (the rock's grain,
    /// packing to 60 % solid) — the removed mass whole either way.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lay_bulk(
        &mut self,
        material: &str,
        density: f64,
        mass: f64,
        at: DVec3,
        grain: f64,
        pack: f64,
        specific_heat: f64,
        side_m: f64,
    ) {
        if mass <= 0.0 {
            return;
        }
        let bulk = Item::Bulk(Bulk {
            mass,
            composition: vec![(material.to_owned(), 1.0)],
            temperature: 288.15,
            specific_heat,
            grain,
            bulk_density: pack * density,
        });
        let up = character::plumb(&self.world, at);
        let (side, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        self.lay(
            bulk,
            at + side * side_m,
            DQuat::from_rotation_arc(DVec3::Z, up),
        );
    }

    /// What a chip took off `removed_m3` (m³) of `material`, laid at the
    /// hit in the frame `(edge, across, normal)` (world, orthonormal),
    /// moving as the struck body moved at `origin`: the removed mass
    /// whole — a flake solid of exactly the removed volume where the
    /// stone's grains are fine enough to hold its margin, else grit
    /// (the stone crumbled, or the chip is dust under one lump cell).
    /// Returns the note told to the striker.
    #[allow(clippy::too_many_arguments)]
    fn lay_chip_outcome(
        &mut self,
        material: &str,
        density: f64,
        grain: f64,
        removed_m3: f64,
        at: DVec3,
        (edge_w, across_w, normal_w): (DVec3, DVec3, DVec3),
        vel: DVec3,
        spin: DVec3,
        origin: DVec3,
    ) -> String {
        use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};
        let mass = removed_m3 * density;
        // The flake the removed volume was: L × 0.8L × 0.2L (ellipsoid
        // volume (π/6)·0.8·0.2·L³); grains coarser than a tenth of its
        // thickness cannot hold the margin, so it crumbles instead.
        let flake_len =
            creeer_math::det::cbrt(removed_m3 / (std::f64::consts::PI / 6.0 * 0.8 * 0.2));
        let crumbles =
            grain > 0.1 * 0.2 * flake_len || removed_m3 < creeer_sim::solid::clip::MIN_CELL_VOL;
        if !crumbles {
            // A unit lump scaled so its measured cell volume is the
            // removed volume exactly (a lump's volume scales with the
            // cube of its linear scale), mass exact by construction.
            let lump = |half: DVec3| {
                SolidBody::from_base(
                    SolidBase::Lump {
                        half,
                        surface: FaceSurface::Natural,
                    },
                    material,
                    density,
                    None,
                )
            };
            let unit_half = DVec3::new(0.5, 0.4, 0.1);
            let s = creeer_math::det::cbrt(removed_m3 / lump(unit_half).volume());
            let flake = lump(unit_half * s);
            let spot = at + normal_w * (0.1 * s + 0.01) + across_w * 0.05;
            let turn = DQuat::from_mat3(&creeer_math::glam::DMat3::from_cols(
                edge_w, across_w, normal_w,
            ))
            .normalize();
            if let Some(mut body) =
                super::solids::body_for_solid(&flake, spot, turn, self.items.densities.as_ref())
            {
                body.structure.velocity[0] = vel + spin.cross(spot - origin);
                body.structure.angular_velocity[0] = spin;
                body.solver.reset_history(&body.structure);
                let piece = creeer_sim::making::piece_of(&flake, grain);
                let id = self.add_unlifted(body);
                self.solids.bodies.insert(id, flake);
                return format!(
                    "a flake came off: {}",
                    creeer_sim::items::kit::describe(&Item::Piece(piece, Vec::new()))
                );
            }
        }
        // Grit: the removed mass as loose stone (it packs to 60 % solid).
        self.lay_bulk(material, density, mass, at, grain, 0.6, 800.0, 0.12);
        format!("it crumbled: {:.0} g of grit came off", mass * 1000.0)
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
