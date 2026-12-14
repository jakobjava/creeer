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
use creeer_sim::solid::{SolidBody, SolidHit};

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

    /// The one strike handler on any dynamic body, grained or grainless
    /// alike: the struck material's law decides what the contact does
    /// (wood notch/cleave/saw/peel, stone chip, bore) through the one
    /// sizing in `apply_contact`. `by` is the striker told of the outcome
    /// (none for a machine blow, which tells nobody and takes no
    /// crowned/member pre-emptions). Returns the volume removed.
    pub(super) fn work_body(
        &mut self,
        by: Option<EntityId>,
        id: EntityId,
        (at, way): (DVec3, DVec3),
        (energy, impulse, locked): (f64, f64, &LockedHead),
    ) -> Option<f64> {
        // Hand strikes only: a built FEA member pre-empts the generic path
        // (re-sliced from its part solid, W3-10). A felled crown needs no
        // pre-emption: its stem and branches are born solids, struck like
        // any solid (W3-7).
        if let Some(by) = by {
            if let Some(vol) =
                self.strike_built_member(by, id, (at, way), (energy, impulse, locked))
            {
                return Some(vol);
            }
        }
        // Workable matter (already a SolidBody - a felled stem or branch
        // included - or a loose solid piece): any material. Containers
        // (hollow pieces) stay unworked.
        let workable = self.solids.bodies.contains_key(&id)
            || self.items.bodies.get(&id).is_some_and(
                |item| matches!(item, Item::Piece(p, inside) if inside.is_empty() && p.wall == 0.0),
            );
        if !workable {
            return None;
        }

        // The piece struck and its world pose. A compound crown is one entity
        // of several solids: the piece is whichever solid's surface the aimed
        // point lies on (its own cast, as the single solid's below), scored by
        // how close its cast lands to the aimed point.
        let (mut solid, piece_id, pos, turn, hit) = if self.is_compound(id) {
            let mut best: Option<(f64, EntityId, SolidBody, DVec3, DQuat, SolidHit)> = None;
            for (pid, _, _) in super::solids::compound_pieces(&self.solids, id) {
                let (Some(sol), Some((ppos, pturn))) = (
                    self.solids.bodies.get(&pid).cloned(),
                    self.piece_world_pose(pid),
                ) else {
                    continue;
                };
                let pinv = pturn.conjugate();
                let p_aim = (pinv * way).normalize_or(DVec3::NEG_Z);
                let p_at = pinv * (at - ppos);
                let Some(h) = sol
                    .raycast(p_at - p_aim * 0.45, p_aim, 1.5)
                    .or_else(|| sol.raycast(p_at - p_aim * 0.8, p_aim, 2.5))
                else {
                    continue;
                };
                let score = (ppos + pturn * h.point - at).length();
                if best.as_ref().is_none_or(|(s, _, _, _, _, _)| score < *s) {
                    best = Some((score, pid, sol, ppos, pturn, h));
                }
            }
            let (_, pid, sol, ppos, pturn, h) = best?;
            (sol, pid, ppos, pturn, h)
        } else {
            // Staged promotion (C6): transform with the effective orientation
            // (`body * align`); nothing persists unless a changed cut commits.
            let (sol, align) = self.ensure_solid(id)?;
            let idx = self.index(id)?;
            let s = &self.world.bodies[idx].structure;
            let (pos, turn) = (s.position[0], (s.orientation[0] * align).normalize());
            let inv = turn.conjugate();
            let aim_local = (inv * way).normalize_or(DVec3::NEG_Z);
            let at_local = inv * (at - pos);
            let hit = sol
                .raycast(at_local - aim_local * 0.45, aim_local, 1.5)
                .or_else(|| sol.raycast(at_local - aim_local * 0.8, aim_local, 2.5))?;
            (sol, id, pos, turn, hit)
        };
        // The struck body's velocity at the piece's origin (a flake split
        // off below inherits its parent's motion there, LAWS 3).
        let (vel, spin) = match self.index(id) {
            Some(idx) => {
                let s = &self.world.bodies[idx].structure;
                let spin = s.angular_velocity[0];
                (s.velocity[0] + spin.cross(pos - s.position[0]), spin)
            }
            None => (DVec3::ZERO, DVec3::ZERO),
        };
        let inv = turn.conjugate();
        let aim_local = (inv * way).normalize_or(DVec3::NEG_Z);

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
            let patch_radius = match &outcome.cut {
                creeer_sim::solid::SolidCut::Peel { radius, .. } => *radius,
                _ => 0.0,
            };
            self.lay_bark_strips(
                &material_name,
                removed_mass,
                hit_world,
                patch_radius,
                Some(density),
            );
        } else if outcome.kind == WorkKind::Chip {
            // The removed mass whole, at the hit in the (edge, across,
            // normal) frame: a flake solid of exactly the removed volume
            // where the stone's grains hold its margin, else grit.
            use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};
            let n_w = (turn * hit.normal).normalize_or(DVec3::Z);
            let e0 = turn * edge_local;
            let e_w = (e0 - n_w * e0.dot(n_w)).normalize_or(n_w.any_orthonormal_vector());
            let a_w = n_w.cross(e_w);
            let grain = law.grain_size.unwrap_or(0.0);
            // The flake the removed volume was, L × 0.8L × 0.2L: ellipsoid
            // volume (π/6)·0.16·L³, and a lump cell measures its
            // ellipsoid's volume, so a lump of these proportions has
            // exactly the removed mass.
            let flake_len =
                creeer_math::det::cbrt(outcome.removed_m3 / (std::f64::consts::PI / 6.0 * 0.16));
            let crumbles = grain > 0.1 * 0.2 * flake_len
                || outcome.removed_m3 < creeer_sim::solid::clip::MIN_CELL_VOL;
            let mut note = None;
            if !crumbles {
                let half = DVec3::new(flake_len * 0.5, flake_len * 0.4, flake_len * 0.1);
                let mut flake = SolidBody::from_base(
                    SolidBase::Lump {
                        half,
                        surface: FaceSurface::Natural,
                    },
                    &material_name,
                    density,
                    None,
                );
                // The flake is the parent's own matter severed (the cut
                // above already removed its mass from the parent): heat
                // state is intensive, so inheriting it unchanged scales
                // the carried enthalpy by the flake's mass share exactly
                // as `heat_state::enthalpy_joules` books severed matter
                // (G3.2 step 2; a cold-born flake invented the removal).
                flake.heat = solid.heat;
                let spot = hit_world + n_w * (flake_len * 0.1 + 0.01) + a_w * 0.05;
                let fturn = DQuat::from_mat3(&creeer_math::glam::DMat3::from_cols(e_w, a_w, n_w))
                    .normalize();
                if let Some(mut body) = super::solids::body_for_solid(
                    &flake,
                    spot,
                    fturn,
                    self.items.densities.as_ref(),
                ) {
                    body.structure.velocity[0] = vel + spin.cross(spot - pos);
                    body.structure.angular_velocity[0] = spin;
                    body.solver.reset_history(&body.structure);
                    let piece = creeer_sim::making::piece_of(&flake, grain);
                    let fid = self.add_unlifted(body);
                    self.solids.bodies.insert(fid, flake);
                    note = Some(format!(
                        "a flake came off: {}",
                        creeer_sim::items::kit::describe(&Item::Piece(piece, Vec::new()))
                    ));
                }
            }
            chip_note = Some(note.unwrap_or_else(|| {
                self.lay_bulk(
                    &material_name,
                    density,
                    removed_mass,
                    hit_world,
                    grain,
                    0.6,
                    800.0,
                    0.12,
                );
                format!(
                    "it crumbled: {:.0} g of grit came off",
                    removed_mass * 1000.0
                )
            }));
        } else if removed_mass > 0.0 {
            // Any removal lays its matter whole, however small: the solid
            // has lost the volume either way (LAWS 3).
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
        // revision). A compound piece's commit re-tells its whole kind instead.
        // A stone chip's own note (a flake/grit laid above) takes precedence.
        let told = outcome.chips.is_empty().then_some(cut_msg);
        let count = self.commit_solid(piece_id, solid, told);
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

    /// Lays `mass` kg of wood chips/sawdust of `material` at `at`.
    pub(super) fn lay_wood_chips(&mut self, material: &str, density: f64, mass: f64, at: DVec3) {
        self.lay_bulk(material, density, mass, at, 0.03, 0.35, 2700.0, 0.0);
    }

    /// Lays `mass` kg of loose `material` at `at` (offset `side_m` along
    /// the ground's tangent): wood chips or stone grit, removed mass whole.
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
            phase_fraction_solid: 1.0,
        });
        let up = character::plumb(&self.world, at);
        let (side, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        self.lay(
            bulk,
            at + side * side_m,
            DQuat::from_rotation_arc(DVec3::Z, up),
        );
    }

    /// [`Self::lay_bark_strips`] at the sizing clamp's floor patch (0.10 m).
    pub(super) fn lay_bark_strip(&mut self, wood: &str, mass: f64, at: DVec3) {
        let density = self.items.densities.as_ref().and_then(|d| d.of(wood));
        self.lay_bark_strips(wood, mass, at, 0.10, density);
    }

    /// Bounded bast strips (≤ patch diameter, total = removed mass whole);
    /// no bast row ⇒ bulk chips of the wood (`lay_bulk` mirror).
    pub(super) fn lay_bark_strips(
        &mut self,
        wood: &str,
        mass: f64,
        at: DVec3,
        radius: f64,
        density: Option<f64>,
    ) {
        if mass.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return;
        }
        let bast = self.items.densities.as_ref().and_then(|d| {
            let bast = d.material(wood)?.bark_material.as_deref()?;
            Some((bast.to_owned(), d.of(bast)?))
        });
        let Some((bast_name, rho)) = bast else {
            let rho = density
                .or_else(|| self.items.densities.as_ref().and_then(|d| d.of(wood)))
                .unwrap_or(450.0);
            self.lay_wood_chips(wood, rho, mass, at);
            return;
        };
        let width = 0.07;
        let thick = creeer_sim::making::BARK;
        // Patch diameter; radius is sizing-clamped [0.10, 0.28] at the
        // call sites, the clamp's floor covers the wrapper's default.
        let max_len = (2.0 * radius).clamp(0.20, 0.56);
        let total_len = mass / rho / (width * thick);
        let mut count = 1.0;
        while count * max_len < total_len {
            count += 1.0;
        }
        let length = (mass / count) / rho / (width * thick);
        let up = character::plumb(&self.world, at);
        let (side, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        let mut i = 0.0;
        while i < count {
            let offset = 0.18 + i * (width + 0.015);
            let strip = Item::Piece(
                Piece::solid(
                    &bast_name,
                    rho,
                    Form::Block {
                        size: DVec3::new(length, width, thick),
                    },
                ),
                Vec::new(),
            );
            self.lay(
                strip,
                at + side * offset + up * 0.08,
                DQuat::from_rotation_arc(DVec3::Z, up),
            );
            i += 1.0;
        }
    }
}
