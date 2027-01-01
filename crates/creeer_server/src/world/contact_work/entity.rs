//! The one strike handler (GS-5, ADR-0071 D2): resolve the struck solid,
//! lay a marker if the head is a marker (plain solids), size the contact
//! through the one `apply_contact_hot`, lay what came off, charge wear,
//! commit, then the registry's post-commit hook -- a built member
//! re-slices its FEA sections (`after_part_cut`); a plain/compound solid
//! commits through `commit_solid` (the compound remap hook lands with
//! GS-6). No branch reads who struck: `by` only addresses the note.

use super::resolve::{Resolved, Struck};
use super::*;
use creeer_sim::solid::work::{apply_contact_hot, apply_kerf};
use creeer_sim::solid::{FaceSurface, SolidCut};

/// Where a resolved strike commits (GS-6's compound hook joins the
/// `Solid` arm's commit path there).
enum Commit {
    Solid(EntityId),
    Built {
        id: EntityId,
        part: usize,
        element: usize,
        chain: Vec<super::super::building_cut::Link>,
    },
}

const ZERO_DONE: WorkDone = WorkDone {
    removed_m3: 0.0,
    pieces: 1,
    wedge_depth_m: 0.0,
    recenter_shift: DVec3::ZERO,
};

impl ServerWorld {
    /// One contact pass of `locked`'s head on entity `id` at `at` along
    /// `way` (`energy` J, `impulse` N·s), cast per `ray`, its edge the
    /// explicit world `edge_w` where given (a machine head's disc-plane
    /// edge, known world geometry) else the locked head's edge under its
    /// pose at the blow (GS-3), else across the grain. Removed matter
    /// lies per `lay`. See [`Self::work_entity`] for the hand form.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn work_entity_ray(
        &mut self,
        by: Option<EntityId>,
        id: EntityId,
        at: DVec3,
        way: DVec3,
        energy: f64,
        impulse: f64,
        locked: &LockedHead,
        ray: WorkRay,
        edge_w: Option<DVec3>,
        lay: WorkLay,
    ) -> Option<WorkDone> {
        self.mark_compound_dirty(id);
        let struck = match self.resolve_struck(id, at, way, &ray)? {
            Resolved::Struck(s) => *s,
            Resolved::ZeroAim => return Some(ZERO_DONE),
        };
        // Percussion sparks before any refusal: the pair's spark yield of
        // the blow's energy lands on nearby fuel whether or not the cut is
        // sized afterwards (a strike the hardness refuses still sparks).
        {
            let (Struck::Solid {
                solid, frame, hit, ..
            }
            | Struck::Built {
                solid, frame, hit, ..
            }) = &struck;
            let hit_world = frame.world_point(hit.point);
            let normal_world = frame.world_dir(hit.normal).normalize_or(DVec3::Y);
            self.deposit_strike_sparks(&locked.material, &solid.material, energy, hit_world);
            if let Some(d) = self.items.densities.as_ref() {
                let spark_yield = d.spark_yield(&locked.material, &solid.material);
                if spark_yield.is_finite()
                    && spark_yield > 0.0
                    && energy.is_finite()
                    && energy > 0.0
                    && hit_world.is_finite()
                {
                    self.push_spark_burst(by, hit_world, normal_world, energy * spark_yield);
                }
            }
        }
        // A marker point's contact lays a mark and works no matter:
        // before the workpiece law (a mark needs a surface, not a
        // fracture law) and before any cut sizing (`contact_work/mark.rs`).
        // On a built part solid the press keeps the former behaviour (it
        // sizes like any contact there; marks on built members stay
        // deferred, ADR-0089).
        if let Some(style) = locked.mark_style
            && let Struck::Solid {
                piece_id,
                solid,
                frame,
                hit,
                ..
            } = &struck
        {
            let (piece_id, solid, hit, pose) = (*piece_id, solid.clone(), *hit, frame.pose());
            return self
                .mark_contact(by, piece_id, (solid, hit, style), pose, way)
                .map(|_| ZERO_DONE);
        }
        let (mut solid, frame, hit, aim_local, vel, spin, commit) = match struck {
            Struck::Solid {
                piece_id,
                solid,
                frame,
                hit,
                aim_local,
                vel,
                spin,
            } => (
                solid,
                frame,
                hit,
                aim_local,
                vel,
                spin,
                Commit::Solid(piece_id),
            ),
            Struck::Built {
                id,
                part,
                element,
                chain,
                solid,
                frame,
                hit,
                aim_local,
                vel,
                spin,
            } => (
                solid,
                frame,
                hit,
                aim_local,
                vel,
                spin,
                Commit::Built {
                    id,
                    part,
                    element,
                    chain,
                },
            ),
        };
        let built = matches!(commit, Commit::Built { .. });
        let grain = solid.grain.unwrap_or(DVec3::Z);
        // The blow's edge (GS-3): the locked head's edge axis under the
        // held tool's pose, in this body's frame, as the swing brings it
        // (`edge_struck`); rolling turns it along/across grain. No wedge edge (or an explicit machine
        // edge): across grain (a groove-wall normal along the grain
        // degenerates the cross, so the drive across the grain stands
        // in). Sizing projects the edge square to the drive.
        let perp = {
            let across = grain.cross(hit.normal);
            if across.length_squared() > 0.01 {
                across.normalize()
            } else {
                grain
                    .cross(aim_local)
                    .normalize_or(hit.normal.any_orthonormal_vector())
            }
        };
        let edge_local = match edge_w {
            Some(w) => frame.local_dir(w),
            None => self
                .locked_edge_world(locked, frame.world_dir(aim_local))
                .map(|w| frame.local_dir(w))
                .unwrap_or(perp),
        };
        let Some(law) = self.workpiece_law_solid(&solid) else {
            if let Some(by) = by {
                self.note(by, format!("no material data for {}", solid.material));
            }
            return Some(ZERO_DONE);
        };
        let contact =
            self.locked_contact_solid(locked, energy, impulse, &solid, aim_local, edge_local);
        let hot = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.hot_for_solid(&solid));
        // Leaving matter books at PRE-blow density/composition (S7 B1:
        // hot compaction raises both; post-blow values would create mass).
        let (density_before, composition_before, alloy_before) = (
            solid.density,
            self.composition_of(&solid),
            solid.alloy.clone(),
        );
        // A peel that cannot be laid refuses before any mass moves.
        if law.bark_thickness.is_some()
            && let Err(why) = Self::check_peel_layable(
                self.items.densities.as_ref(),
                &solid.material,
                law.bark_thickness,
                density_before,
            )
        {
            if let Some(by) = by {
                self.note(by, why);
            }
            return Some(ZERO_DONE);
        }
        // A turning disc takes the band of fibrous matter its work has paid for; what breaks
        // by flakes is sized by the contact, as any toothed blow on it is.
        let sized = match ray {
            WorkRay::Disc { bite, .. } | WorkRay::Drawn(bite) if solid.grain.is_some() => {
                let bite = KerfBite {
                    start: frame.local_point(bite.start),
                    into: frame.local_dir(bite.into),
                    axis: frame.local_dir(bite.axis),
                    ..bite
                };
                apply_kerf(&mut solid, &contact, &bite)
            }
            _ => apply_contact_hot(&mut solid, &law, hot.as_ref(), hit, &contact),
        };
        let mut outcome = match sized {
            Ok(o) => o,
            Err(why) => {
                if let Some(by) = by {
                    self.note(by, why.into());
                }
                return Some(ZERO_DONE);
            }
        };
        if !outcome.changed {
            return Some(ZERO_DONE);
        }
        if built {
            outcome.removed_m3 += solid.settle_member();
        }
        // Archard wear on the working head (sized in `apply_contact_hot`).
        if let Some(entity) = locked.entity {
            self.wear_head(entity, outcome.wear_m3);
        }
        let removed_mass = outcome.removed_m3 * density_before;
        let hit_world = frame.world_point(hit.point);
        if !outcome.shed.is_empty() {
            self.lay_shed_droplets(&outcome.shed, hit_world, solid.heat.surface_k);
        }
        let mut chip_note = self.lay_removed_matter(
            lay,
            &solid,
            &outcome.cut,
            outcome.removed_m3,
            removed_mass,
            hit_world,
            &frame,
            hit,
            edge_local,
            &law,
            vel,
            spin,
            density_before,
            &composition_before,
            &alloy_before,
        );
        if !outcome.shed.is_empty() && chip_note.is_none() {
            chip_note = Some("slag squeezes out".into());
        }
        // A chip split off after the cut, or a hot compaction beyond it:
        // told as the whole shape (one cut message follows one revision).
        // A compound piece's commit re-tells its whole kind instead.
        let told = (outcome.chips.is_empty() && !outcome.reshaped).then_some(outcome.cut.clone());
        let (pieces, recenter_shift) = match commit {
            Commit::Solid(piece_id) => self.commit_solid_with_shift(piece_id, solid, told),
            Commit::Built {
                id,
                part,
                element,
                chain,
            } => {
                // Commit: the edited part solid stands in the registry,
                // then the built hook re-slices the FEA sections from it
                // (and severs a spent element).
                if let Some(stored) = self
                    .building
                    .part_solids
                    .get_mut(&id)
                    .and_then(|parts| parts.get_mut(part))
                {
                    stored.solid = solid;
                }
                let severed = self.after_part_cut(by, id, part, element, &chain, hit.point.z, &law);
                (if severed { 2 } else { 1 }, DVec3::ZERO)
            }
        };
        if !built {
            // The note tells what is seen — the pieces lying apart, the
            // groove/split/kerf/hole there, the strip that came off — from
            // the applied cut's variant and surface and the piece count,
            // never an activity name (LAWS 7/8, GS-2). No Flaked arm: the
            // flake/grit branch above always sets `chip_note`, which takes
            // precedence; sizing never returns `Sever`, so the wildcard
            // covers any remaining variant with the same seen note.
            let msg = chip_note.unwrap_or_else(|| match (&outcome.cut, pieces) {
                (SolidCut::Peel { .. }, _) => "a bark strip came off".into(),
                (_, n) if n >= 2 => format!("{n} pieces lie apart"),
                (SolidCut::Wedge { .. }, _) => "the groove deepens".into(),
                (
                    SolidCut::Plane {
                        surface: FaceSurface::Split,
                        ..
                    },
                    _,
                ) => "a split runs along the grain".into(),
                (SolidCut::Plane { .. } | SolidCut::Kerf { .. }, _) => "the kerf deepens".into(),
                (SolidCut::Bore { .. }, _) => "a hole runs into it".into(),
                (_, _) => "the pieces lie apart".into(),
            });
            if let Some(by) = by {
                self.note(by, msg);
            }
        }
        Some(WorkDone {
            removed_m3: outcome.removed_m3,
            pieces,
            wedge_depth_m: match &outcome.cut {
                SolidCut::Wedge { depth, .. } => *depth,
                _ => 0.0,
            },
            recenter_shift,
        })
    }
}
