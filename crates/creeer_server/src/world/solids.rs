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
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody, SolidCut, StemRing};
use std::collections::BTreeMap;

/// Number of polygon sides used when promoting a round log or standing trunk to `CurvedStem`.
pub(super) const STEM_SIDES: u8 = 10;

/// Server-owned runtime state for editable compound-convex solids.
#[derive(Debug, Default)]
pub(super) struct Solids {
    /// Dynamic rigid bodies whose geometry is an editable [`SolidBody`].
    pub(super) bodies: BTreeMap<EntityId, SolidBody>,
    /// Actively carved standing tree lower trunks (`0..cut_top` m, in tree-leaned frame).
    pub(super) standing: BTreeMap<u64, SolidBody>,
    /// Per-player blade orientation (`false`: across grain, `true`: along grain / cleave).
    pub(super) blade_turned: BTreeMap<String, bool>,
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

    /// Encoded `SolidSpec` and material colour for body `id`, if it is an edited solid.
    pub(super) fn solid_drawn(&self, id: EntityId) -> Option<(Vec<u8>, Option<[u8; 3]>)> {
        let solid = self.solids.bodies.get(&id)?;
        let colour = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.colour(&solid.material));
        Some((encode_solid(solid), colour))
    }

    /// Whether entity `id` is a loose wooden solid, felled log, or wooden item that a spinning
    /// circular sawblade (`MechKind::Saw`) can physically slice.
    pub(super) fn is_sawable_timber(&self, id: EntityId) -> bool {
        if let Some(solid) = self.solids.bodies.get(&id) {
            return solid.grain.is_some();
        }
        if self.trees.parts.contains_key(&id) {
            return true;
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

    /// Lazily promotes entity `id` (felled limbed log or loose solid item) into a [`SolidBody`]
    /// in `self.solids.bodies`, preserving its exact world pose and motion. Returns `(solid, turn)`
    /// where `turn` is the body's current orientation (adjusted if a `+X` rod was aligned to `+Z`).
    pub(super) fn ensure_solid(&mut self, id: EntityId) -> Option<SolidBody> {
        if let Some(existing) = self.solids.bodies.get(&id) {
            return Some(existing.clone());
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
            let bark = self.trees.debarked.get(&id).copied().unwrap_or(0) < 100;
            let len = (part.to - part.from).max(0.05);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let segs = ((len / 0.85).ceil().clamp(1.0, 5.0)) as usize;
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
                    bark,
                },
                species.wood.clone(),
                tree.density,
                Some(DVec3::Z),
            );
            // Convert entity from TreePart to SolidBody in place.
            self.trees.parts.remove(&id);
            self.trees.debarked.remove(&id);
            self.trees.bucks.remove(&id);
            self.trees.limbing.remove(&id);
            self.solids.bodies.insert(id, solid.clone());
            self.changed.push(id);
            return Some(solid);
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
                        sides: 8,
                        bark: is_wood,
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
        if align_rot != DQuat::IDENTITY {
            let b = &mut self.world.bodies[idx];
            b.structure.orientation[0] = (b.structure.orientation[0] * align_rot).normalize();
            b.solver.reset_history(&b.structure);
        }
        self.items.bodies.remove(&id);
        self.solids.bodies.insert(id, solid.clone());
        self.changed.push(id);
        Some(solid)
    }

    /// Commits a mutated `SolidBody` back to the physics world: updates in place if still one
    /// connected piece, or splits into independent rigid bodies if severed (`>= 2` components).
    /// Returns the number of resulting bodies.
    pub(super) fn commit_solid(&mut self, id: EntityId, solid: SolidBody) -> usize {
        let Some(idx) = self.index(id) else {
            return 0;
        };
        let s = &self.world.bodies[idx].structure;
        let (pos, turn) = (s.position[0], s.orientation[0]);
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
                self.solids.bodies.insert(id, single);
                self.changed.push(id);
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

    /// Powered circular sawblade (`MechKind::Saw`) cutting: applies a real planar `SolidCut::Plane`
    /// in the sawblade's exact world plane, splitting off whatever plank/slab thickness is fed past
    /// the blade with conserved sawdust.
    pub(super) fn advance_saw_cuts(&mut self, hits: &[creeer_sim::mech_world::SawHit]) {
        for hit in hits {
            let id = EntityId(hit.entity);
            let Some(saw_part) = self.mech.world.part(hit.saw_id) else {
                continue;
            };
            let (blade_pos, blade_axis) = (
                saw_part.world_pos,
                saw_part.world_axis.normalize_or(DVec3::X),
            );
            let depth = {
                let entry = self.mech.saw_cuts.entry(id).or_default();
                *entry += hit.cut_depth;
                *entry
            };
            if depth < 0.04 {
                continue;
            }
            let Some(mut solid) = self.ensure_solid(id) else {
                continue;
            };
            let Some(idx) = self.index(id) else {
                continue;
            };
            let s = &self.world.bodies[idx].structure;
            let (pos, turn) = (s.position[0], s.orientation[0]);
            let inv = turn.conjugate();
            let plane_pt = inv * (blade_pos - pos);
            let plane_n = (inv * blade_axis).normalize_or(DVec3::X);
            let span = solid.bounds().map_or(0.3, |(lo, hi)| (hi - lo).length());
            let through = depth >= span * 0.45;
            let res = solid.apply(SolidCut::Plane {
                point: plane_pt,
                normal: plane_n,
                kerf: 0.003,
                extent: if through {
                    None
                } else {
                    Some((plane_pt, depth.min(span)))
                },
                surface: FaceSurface::CutWood,
            });
            if !res.changed {
                continue;
            }
            let dust_mass = res.removed_volume * solid.density;
            let mat = solid.material.clone();
            let density = solid.density;
            if dust_mass > 1e-4 {
                self.lay_wood_chips(&mat, density, dust_mass, blade_pos);
            }
            let count = self.commit_solid(id, solid);
            if count >= 2 {
                self.mech.saw_cuts.remove(&id);
                for av in self.avatars() {
                    if let Some(i) = self.index(av)
                        && (self.world.bodies[i].structure.position[0] - blade_pos).length() < 8.0
                    {
                        self.note(av, format!("sawblade: cut into {count} pieces"));
                    }
                }
            }
        }
    }
}
