//! Server-owned editable compound-convex solids (`creeer_sim::solid`, ADR-0046).
//!
//! Manages lazy promotion of felled logs and loose pieces into [`SolidBody`], strict physics
//! collision-hull budgeting (`<= MAX_PHYSICS_HULLS`), connected-component fragment splitting,
//! and network serialization of `SolidSpec`.

use super::*;
use creeer_math::codec::Writer;
use creeer_math::glam::{DQuat, DVec3};
use creeer_physics::world::shape::Shape;
use creeer_sim::items::{Form, Item};
use creeer_sim::solid::{
    FaceSurface, STEM_GEN, STEM_SIDES, SolidBase, SolidBody, SolidCut, StemRing,
};
use std::collections::BTreeMap;

/// Server-owned runtime state for editable compound-convex solids.
#[derive(Debug, Default)]
pub(super) struct Solids {
    /// Dynamic rigid bodies whose geometry is an editable [`SolidBody`].
    pub(super) bodies: BTreeMap<EntityId, SolidBody>,
    /// Actively carved standing tree lower trunks (`0..cut_top` m, in tree-leaned frame).
    pub(super) standing: BTreeMap<u64, SolidBody>,
    /// Per-player blade orientation (`false`: across grain, `true`: along grain / cleave).
    pub(super) blade_turned: BTreeMap<String, bool>,
    /// Promotions staged by `ensure_solid` but not yet committed by a cut:
    /// the built solid and the frame alignment (`+X` rod -> `+Z` stem) to
    /// apply at commit. Nothing in the world changes while an entry sits
    /// here, however many strikes fail to bite (C6).
    pub(super) pending: BTreeMap<EntityId, (SolidBody, DQuat)>,
    /// Solid changes to tell as per-cut messages (rule e): (entity,
    /// revision after the cut, encoded `SolidCut`), in commit order.
    /// Drained by the send round; empty for whole-shape re-tells.
    pub(super) cut_notes: Vec<(EntityId, u32, Vec<u8>)>,
}

impl Solids {
    /// Drops the derived recipe-cells cache of every solid no client has
    /// in view (rule d: the cache is droppable when far; it rebuilds on
    /// the next touch). `near` is the union of entities clients hold.
    pub(super) fn drop_far_caches(&mut self, near: &std::collections::HashSet<EntityId>) {
        for (id, solid) in &mut self.bodies {
            if !near.contains(id) {
                solid.drop_cache();
            }
        }
    }
}

impl ServerWorld {
    /// Drops far solids' derived caches (see `Solids::drop_far_caches`).
    pub fn drop_far_solid_caches(&mut self, near: &std::collections::HashSet<EntityId>) {
        self.solids.drop_far_caches(near);
    }
}

/// Builds a physics [`Body`] for `solid` at world pose `(pos, turn)` with compound hulls capped
/// strictly to [`creeer_sim::solid::MAX_PHYSICS_HULLS`].
pub(super) fn body_for_solid(solid: &SolidBody, pos: DVec3, turn: DQuat) -> Option<Body> {
    let (mass, centroid, inertia) = solid.mass_properties();
    if mass <= 1e-4 || !mass.is_finite() {
        return None;
    }
    let hulls = solid.physics_hulls(centroid);
    let mut iter = hulls.into_iter();
    let first = iter.next()?;
    let mut body = Body::rigid_with(Shape::Hull(Arc::new(first)), mass, inertia, pos, DT);
    for hull in iter {
        body.shapes.push((0, Shape::Hull(Arc::new(hull))));
    }
    body.structure.orientation[0] = turn;
    body.friction = 0.6;
    body.restitution = 0.1;
    body.solver.reset_history(&body.structure);
    Some(body)
}

/// Encodes `solid.spec()` into compact deterministic bytes for network replication.
pub(super) fn encode_solid(solid: &SolidBody) -> Vec<u8> {
    let mut w = Writer::new();
    w.put(&solid.spec());
    w.finish()
}

/// Encodes one `SolidCut` change message (rule e).
pub(super) fn encode_cut(cut: &SolidCut) -> Vec<u8> {
    let mut w = Writer::new();
    w.put(cut);
    w.finish()
}

impl ServerWorld {
    /// Sets player `player`'s wrist/blade orientation (`false`: cross-cut/notch, `true`: cleave/rip).
    pub(super) fn set_blade_turned(&mut self, player: &str, turned: bool) {
        self.solids.blade_turned.insert(player.to_owned(), turned);
    }

    /// Whether avatar `by`'s blade is currently turned 90° along the grain.
    pub(super) fn blade_turned(&self, by: EntityId) -> bool {
        let Some(i) = self.index(by) else {
            return false;
        };
        let Some(player) = self.players[i].as_deref() else {
            return false;
        };
        self.solids
            .blade_turned
            .get(player)
            .copied()
            .unwrap_or(false)
    }

    /// Encoded `SolidSpec`, its revision and material colour for body `id`,
    /// if it is an edited solid.
    pub(super) fn solid_drawn(&self, id: EntityId) -> Option<(Vec<u8>, u32, Option<[u8; 3]>)> {
        let solid = self.solids.bodies.get(&id)?;
        let colour = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.colour(&solid.material));
        Some((encode_solid(solid), solid.revision, colour))
    }

    /// Whether felled part `id` still carries branches (its crown mass is not in the stem
    /// `ensure_solid` would promote). The hand path guards this (`try_limb_or_buck_crowned`);
    /// the powered saw must guard it too, or promoting the part deletes the crown.
    pub(super) fn has_kept_branches(&self, id: EntityId) -> bool {
        let Some(part) = self.trees.parts.get(&id) else {
            return false;
        };
        let Some(forest) = self.trees.forest.as_ref() else {
            return false;
        };
        forest
            .grow_part(part)
            .is_some_and(|tree| !tree.kept(part).is_empty())
    }

    /// Whether entity `id` is a loose wooden solid, felled log, or wooden item that a spinning
    /// circular sawblade (`MechKind::Saw`) can physically slice. A felled part still carrying
    /// branches is not sawable: limbing or bucking it (the hand path) comes first, exactly as
    /// for hand work.
    pub(super) fn is_sawable_timber(&self, id: EntityId) -> bool {
        if let Some(solid) = self.solids.bodies.get(&id) {
            return solid.grain.is_some();
        }
        if self.trees.parts.contains_key(&id) {
            return !self.has_kept_branches(id);
        }
        if let Some(Item::Piece(piece, inside)) = self.items.bodies.get(&id)
            && inside.is_empty()
            && piece.wall == 0.0
            && self
                .items
                .densities
                .as_ref()
                .is_some_and(|d| d.is_wood(&piece.material))
        {
            return true;
        }
        false
    }

    /// The `align` rotation taking a staged solid's frame onto its body's
    /// current frame at commit (`IDENTITY` except `+X` rod -> `+Z` stem).
    /// Removes the source registry entries (tree part, loose item) that
    /// promotion supersedes; called only from `commit_solid`.
    fn finish_promotion(&mut self, id: EntityId) {
        self.trees.parts.remove(&id);
        self.trees.bucks.remove(&id);
        self.trees.limbing.remove(&id);
        self.items.bodies.remove(&id);
    }

    /// Lazily builds the [`SolidBody`] for entity `id` (felled limbed log or
    /// loose solid item) **without touching the world**: no pose rotation,
    /// no registry moves, no replication. The promotion is staged in
    /// `solids.pending` and only `commit_solid` (called after a cut
    /// actually changed the geometry) applies it — an uncommitted strike
    /// (raycast miss, blunt tool, dust cut) leaves the body exactly as it
    /// was (C6). Returns `(solid, align)`: the caller transforms
    /// world -> solid-local with the body's orientation times `align`.
    pub(super) fn ensure_solid(&mut self, id: EntityId) -> Option<(SolidBody, DQuat)> {
        if let Some(existing) = self.solids.bodies.get(&id) {
            return Some((existing.clone(), DQuat::IDENTITY));
        }
        if let Some((staged, align)) = self.solids.pending.get(&id) {
            if self.index(id).is_some() {
                return Some((staged.clone(), *align));
            }
            self.solids.pending.remove(&id);
            return None;
        }
        let idx = self.index(id)?;
        if self.world.bodies[idx].structure.is_anchored() {
            return None;
        }
        // Case 1: Felled tree log (`TreePart`).
        if let Some(part) = self.trees.parts.get(&id).cloned() {
            let forest = self.trees.forest.as_ref()?;
            let tree = forest.grow_part(&part)?;
            let species = &forest.species[usize::from(part.species)];
            let (_, centre, _) = tree.part_mass(&part);
            let len = (part.to - part.from).max(0.05);
            // Rings at most ~0.6 m apart: the frustum's linear taper then
            // tracks the analytic pi r(z)^2 integral to well under 1% of
            // the part mass, instead of 2 m chords on a long log (H8).
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let segs = ((len / 0.6).ceil().clamp(1.0, 16.0)) as usize;
            let mut rings = Vec::with_capacity(segs + 1);
            for k in 0..=segs {
                #[allow(clippy::cast_precision_loss)]
                let z = part.from + len * (k as f64 / segs as f64);
                rings.push(StemRing {
                    center: DVec3::new(0.0, 0.0, z) - centre,
                    radius: tree.radius(z).max(0.015),
                });
            }
            let solid = SolidBody::from_base(
                SolidBase::CurvedStem {
                    rings,
                    sides: STEM_SIDES,
                    // A felled log's bark is still on it: stripping bark is a peel cut on
                    // the solid, not a percentage carried beside the part.
                    bark: true,
                    r#gen: STEM_GEN,
                },
                species.wood.clone(),
                tree.density,
                Some(DVec3::Z),
            );
            self.solids
                .pending
                .insert(id, (solid.clone(), DQuat::IDENTITY));
            return Some((solid, DQuat::IDENTITY));
        }
        // Case 2: Loose `Item::Piece` (wooden block/rod or rock lump).
        let Item::Piece(piece, inside) = self.items.bodies.get(&id)? else {
            return None;
        };
        if !inside.is_empty() || piece.wall > 0.0 {
            return None;
        }
        let is_wood = self
            .items
            .densities
            .as_ref()
            .is_some_and(|d| d.is_wood(&piece.material));
        let (base, grain, align_rot) = match piece.form {
            Form::Block { size } => {
                let g = if is_wood {
                    if size.x >= size.y && size.x >= size.z {
                        Some(DVec3::X)
                    } else if size.y >= size.z {
                        Some(DVec3::Y)
                    } else {
                        Some(DVec3::Z)
                    }
                } else {
                    None
                };
                (
                    SolidBase::Box {
                        half: size * 0.5,
                        surface: if is_wood {
                            FaceSurface::CutWood
                        } else {
                            FaceSurface::Natural
                        },
                    },
                    g,
                    DQuat::IDENTITY,
                )
            }
            Form::Rod { radius, length } => {
                let half_l = 0.5 * length;
                (
                    SolidBase::CurvedStem {
                        rings: vec![
                            StemRing {
                                center: DVec3::new(0.0, 0.0, -half_l),
                                radius: radius.max(0.01),
                            },
                            StemRing {
                                center: DVec3::new(0.0, 0.0, half_l),
                                radius: radius.max(0.01),
                            },
                        ],
                        sides: STEM_SIDES,
                        bark: is_wood,
                        r#gen: STEM_GEN,
                    },
                    is_wood.then_some(DVec3::Z),
                    // Form::Rod runs along +X; CurvedStem runs along +Z.
                    DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2),
                )
            }
            Form::Lump { size } => (
                SolidBase::Lump {
                    half: size * 0.5,
                    surface: FaceSurface::Natural,
                },
                None,
                DQuat::IDENTITY,
            ),
            Form::Ball { radius } => (
                SolidBase::Lump {
                    half: DVec3::splat(radius),
                    surface: FaceSurface::Natural,
                },
                None,
                DQuat::IDENTITY,
            ),
        };
        let solid = SolidBody::from_base(base, piece.material.clone(), piece.density, grain);
        // Stage only (C6): the rod keeps its item registry entry, pose and
        // physics hull until a committed cut rotates it into stem frame.
        self.solids.pending.insert(id, (solid.clone(), align_rot));
        Some((solid, align_rot))
    }

    /// The per-cut messages queued since the last send round (rule e).
    pub fn take_cut_notes(&mut self) -> Vec<(EntityId, u32, Vec<u8>)> {
        std::mem::take(&mut self.solids.cut_notes)
    }

    /// Commits a mutated `SolidBody` back to the physics world: updates in place if still one
    /// connected piece, or splits into independent rigid bodies if severed (`>= 2` components).
    /// `cut` is the change that produced `solid` (already applied by the
    /// caller): when the entity was already a solid, clients are told it
    /// as one `SolidCut` message (rule e) instead of the whole shape; a
    /// first promotion or a sever still re-tells whole shapes.
    /// Returns the number of resulting bodies.
    pub(super) fn commit_solid(
        &mut self,
        id: EntityId,
        solid: SolidBody,
        cut: Option<SolidCut>,
    ) -> usize {
        let Some(idx) = self.index(id) else {
            return 0;
        };
        let was_solid = self.solids.bodies.contains_key(&id);
        // Committing is the one moment a staged promotion becomes real:
        // apply its frame alignment about the body origin (position and
        // world spin are untouched by a right-multiplied rotation) and
        // drop the superseded registry entries (C6).
        let align = self
            .solids
            .pending
            .remove(&id)
            .map_or(DQuat::IDENTITY, |(_, align)| align);
        self.finish_promotion(id);
        let s = &self.world.bodies[idx].structure;
        let (pos, turn) = (s.position[0], (s.orientation[0] * align).normalize());
        let (vel, spin) = (s.velocity[0], s.angular_velocity[0]);

        let mut parts = solid.connected_components();
        if parts.is_empty() {
            self.remove_entity(id);
            return 0;
        }
        if parts.len() == 1 {
            let mut single = parts.pop().unwrap();
            let shift = single.recenter();
            let new_pos = pos + turn * shift;
            if let Some(mut body) = body_for_solid(&single, new_pos, turn) {
                body.structure.velocity[0] = vel + spin.cross(new_pos - pos);
                body.structure.angular_velocity[0] = spin;
                body.solver.reset_history(&body.structure);
                self.world.bodies[idx] = body;
                match cut {
                    Some(c) if was_solid => {
                        let revision = single.revision;
                        self.solids.bodies.insert(id, single);
                        self.solids.cut_notes.push((id, revision, encode_cut(&c)));
                    }
                    _ => {
                        self.solids.bodies.insert(id, single);
                        self.changed.push(id);
                    }
                }
                self.world.wake_near(new_pos, 1.2);
                return 1;
            }
            self.remove_entity(id);
            return 0;
        }

        // Severed into >= 2 independent fragments!
        let holders: Vec<EntityId> = self
            .carrying
            .iter()
            .filter(|(_, c)| c.load == id)
            .map(|(&av, _)| av)
            .collect();
        for av in holders {
            self.let_go(av);
        }
        self.remove_entity(id);
        let mut spawned = 0usize;
        for mut frag in parts {
            let shift = frag.recenter();
            let frag_pos = pos + turn * shift;
            let Some(mut body) = body_for_solid(&frag, frag_pos, turn) else {
                continue;
            };
            body.structure.velocity[0] = vel + spin.cross(frag_pos - pos);
            body.structure.angular_velocity[0] = spin;
            body.solver.reset_history(&body.structure);
            let new_id = self.add_unlifted(body);
            self.solids.bodies.insert(new_id, frag);
            spawned += 1;
        }
        self.world.wake_near(pos, 2.0);
        spawned
    }
}
