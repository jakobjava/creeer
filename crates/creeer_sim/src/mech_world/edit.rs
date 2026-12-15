//! Edit operations on a [`super::solver::MechWorld`]: mounting axles, attaching parts,
//! linking belts, hooking winches, brakes and removal. Each edit marks the islands dirty
//! for the next step's rebuild.

use super::solver::MechWorld;
use super::types::{BeltLink, MechId, MechKind, MechPart, MountHost};
use super::validate::{finite_or_clamp, validated_kind};
use creeer_math::glam::DVec3;
use std::collections::BTreeSet;

impl MechWorld {
    /// Mounts a new bearing/axle on `host` at `(local_pos, local_axis)`.
    pub fn mount_axle(
        &mut self,
        host: MountHost,
        local_pos: DVec3,
        local_axis: DVec3,
        radius: f64,
        length: f64,
    ) -> MechId {
        let id = self.next_id;
        self.next_id += 1;
        let axis = local_axis.normalize_or(DVec3::X);
        let local_pos = if local_pos.is_finite() {
            local_pos
        } else {
            DVec3::ZERO
        };
        self.parts.insert(
            id,
            MechPart {
                id,
                kind: MechKind::Axle {
                    radius: finite_or_clamp(radius, 0.02, 0.25, 0.04),
                    length: finite_or_clamp(length, 0.2, 4.0, 0.8),
                },
                host,
                axle: None,
                local_pos,
                local_axis: axis,
                along: 0.0,
                world_pos: local_pos,
                world_axis: axis,
                angle: 0.0,
                speed: 0.0,
                torque: 0.0,
                brake: false,
                rope_out: 0.0,
                hooked: None,
                tension: 0.0,
                cam_lift: 0.0,
                cam_peak: 0.0,
            },
        );
        self.dirty = true;
        self.revision += 1;
        id
    }

    /// Mounts a prismatic node on `host` at `(local_pos, local_axis)`:
    /// `local_pos` is the slider pin's datum point (mid-stroke), `local_axis`
    /// the guide direction, `mass` (kg) the riding frame and
    /// `pitman_len` (m) the built pitman's pin-to-pin datum (g3-gate-mount).
    pub fn mount_slider(
        &mut self,
        host: MountHost,
        local_pos: DVec3,
        local_axis: DVec3,
        mass: f64,
        pitman_len: f64,
    ) -> MechId {
        let id = self.next_id;
        self.next_id += 1;
        let axis = local_axis.normalize_or(DVec3::Y);
        let local_pos = if local_pos.is_finite() {
            local_pos
        } else {
            DVec3::ZERO
        };
        self.parts.insert(
            id,
            MechPart {
                id,
                kind: MechKind::Slider {
                    mass: finite_or_clamp(mass, 0.1, 1000.0, 45.0),
                    pitman_len: finite_or_clamp(pitman_len, 0.05, 5.0, 1.2),
                },
                host,
                axle: None,
                local_pos,
                local_axis: axis,
                along: 0.0,
                world_pos: local_pos,
                world_axis: axis,
                angle: 0.0,
                speed: 0.0,
                torque: 0.0,
                brake: false,
                rope_out: 0.0,
                hooked: None,
                tension: 0.0,
                cam_lift: 0.0,
                cam_peak: 0.0,
            },
        );
        self.dirty = true;
        self.revision += 1;
        id
    }

    /// Attaches a gear, pulley, crank, blades, winch, cam, or saw onto an existing `axle_id` at
    /// axial offset `along` (m). Returns `None` if `axle_id` is not an axle or `kind` is an axle.
    pub fn attach_to_axle(
        &mut self,
        axle_id: MechId,
        kind: MechKind,
        along: f64,
    ) -> Option<MechId> {
        self.attach_impl(axle_id, kind, along, false)
    }

    /// [`Self::attach_to_axle`] with the candidate's measured status: a
    /// measured candidate meshes to the tight measured tolerance (see
    /// `gear_measure::MEASURED_MESH_TOL_M`), so the duplicate-mesh refusal
    /// below judges the same geometry discovery will.
    pub(super) fn attach_impl(
        &mut self,
        axle_id: MechId,
        kind: MechKind,
        along: f64,
        candidate_measured: bool,
    ) -> Option<MechId> {
        if kind.is_axle() || !along.is_finite() {
            return None;
        }
        // Every field finite and sane, or refused (mech #2); a saw kerf keeps its real
        // 2.2–6 mm steel-blade range inside `validated_kind`.
        let kind = validated_kind(kind)?;
        let parent = self.parts.get(&axle_id)?.clone();
        let MechKind::Axle { length, .. } = parent.kind else {
            return None;
        };
        let half = (0.5 * length).max(0.0);
        let along = along.clamp(-half, half);
        // A second gear mesh between the same two shafts is refused here, at
        // attach, where the caller sees the refusal (audit m3): discovery
        // keeps one mesh per axle pair, so a second pair would otherwise be
        // mounted, visibly interpenetrate, and silently do nothing (or, with
        // a consistent ratio, pretend to constrain twice). One mesh per pair
        // is the model; the second gear never enters it.
        if let MechKind::Gear { radius, teeth } = kind
            && teeth > 0
            && radius > 0.0
        {
            let cand_pos = parent.world_pos + parent.world_axis * along;
            // Each pair is judged at ITS tolerance: measured if either gear
            // of the pair is measured (candidate side passed explicitly).
            let meshes =
                |pos: DVec3, axis: DVec3, r: f64, mine_measured: bool, other: &MechPart| -> bool {
                    let MechKind::Gear {
                        radius: ro,
                        teeth: to,
                    } = other.kind
                    else {
                        return false;
                    };
                    if to == 0 || !ro.is_finite() || ro <= 0.0 {
                        return false;
                    }
                    let dot = axis.dot(other.world_axis);
                    if dot.abs() < super::topology::PARALLEL_DOT {
                        return false;
                    }
                    let diff = other.world_pos - pos;
                    let axial = diff.dot(axis).abs();
                    let radial = (diff - axis * diff.dot(axis)).length();
                    let tol = if mine_measured || self.measured.contains_key(&other.id) {
                        super::gear_measure::MEASURED_MESH_TOL_M
                    } else {
                        super::topology::GEAR_MESH_TOL
                    };
                    axial <= super::topology::GEAR_AXIAL_TOL && (radial - (r + ro)).abs() <= tol
                };
            for other in self.parts.values() {
                let Some(other_axle) = other.axle else {
                    continue;
                };
                if other_axle == axle_id
                    || !meshes(
                        cand_pos,
                        parent.world_axis,
                        radius,
                        candidate_measured,
                        other,
                    )
                {
                    continue;
                }
                // Candidate meshes with `other_axle`; refused if this axle
                // already meshes with that same axle through another pair.
                let already = self.parts.values().any(|mine| {
                    let MechKind::Gear { radius: rm, .. } = mine.kind else {
                        return false;
                    };
                    mine.axle == Some(axle_id)
                        && self.parts.values().any(|theirs| {
                            theirs.axle == Some(other_axle)
                                && meshes(
                                    mine.world_pos,
                                    mine.world_axis,
                                    rm,
                                    self.measured.contains_key(&mine.id),
                                    theirs,
                                )
                        })
                });
                if already {
                    return None;
                }
            }
        }
        let id = self.next_id;
        self.next_id += 1;
        let local_pos = parent.local_pos + parent.local_axis * along;
        let world_pos = parent.world_pos + parent.world_axis * along;
        let rope_out = match kind {
            MechKind::Winch { max_rope, .. } => (max_rope * 0.25).min(2.0),
            _ => 0.0,
        };
        self.parts.insert(
            id,
            MechPart {
                id,
                kind,
                host: parent.host,
                axle: Some(axle_id),
                local_pos,
                local_axis: parent.local_axis,
                along,
                world_pos,
                world_axis: parent.world_axis,
                angle: parent.angle,
                speed: parent.speed,
                torque: 0.0,
                brake: false,
                rope_out,
                hooked: None,
                tension: 0.0,
                cam_lift: 0.0,
                cam_peak: 0.0,
            },
        );
        self.dirty = true;
        self.revision += 1;
        Some(id)
    }

    /// Links two pulleys with a friction belt (`pretension` N, friction `mu`).
    pub fn link_belt(&mut self, a: MechId, b: MechId, pretension: f64, mu: f64) -> Option<u32> {
        if a == b || !pretension.is_finite() || !mu.is_finite() {
            return None;
        }
        let (pa, pb) = (self.parts.get(&a)?, self.parts.get(&b)?);
        if !matches!(pa.kind, MechKind::Pulley { .. })
            || !matches!(pb.kind, MechKind::Pulley { .. })
            || pa.axle == pb.axle
        {
            return None;
        }
        // A belt runs in one plane: the pulley axes must be parallel (within ~10°, the
        // same test gears and coaxial couplings use), or there is no belt loop at all.
        if pa.world_axis.dot(pb.world_axis).abs() < 0.985 {
            return None;
        }
        if self
            .belts
            .values()
            .any(|l| (l.a == a && l.b == b) || (l.a == b && l.b == a))
        {
            return None;
        }
        let (MechKind::Pulley { radius: ra }, MechKind::Pulley { radius: rb }) = (pa.kind, pb.kind)
        else {
            return None;
        };
        // The loop this belt is: fixed length from the pulleys' current span (callers
        // refresh poses before linking across hosts; see the server's LinkBelt).
        let length = super::types::belt_loop_length((pb.world_pos - pa.world_pos).length(), ra, rb);
        let id = self.next_belt;
        self.next_belt += 1;
        self.belts.insert(
            id,
            BeltLink {
                id,
                a,
                b,
                pretension: pretension.clamp(20.0, 5_000.0),
                mu: mu.clamp(0.1, 1.2),
                slipping: false,
                length,
            },
        );
        self.dirty = true;
        self.revision += 1;
        Some(id)
    }

    /// Hooks or unhooks a winch drum's rope onto one joint of `entity`:
    /// `target` is `(entity, node, node_world_pos)` — the joint the rope
    /// ties to and where it sits now, so `rope_out` starts at the true
    /// drum→joint distance (audit m4).
    pub fn hook_winch(&mut self, winch_id: MechId, target: Option<(u32, u32, DVec3)>) -> bool {
        let Some(p) = self.parts.get_mut(&winch_id) else {
            return false;
        };
        let MechKind::Winch { max_rope, .. } = p.kind else {
            return false;
        };
        match target {
            Some((entity, node, body_pos)) => {
                if !body_pos.is_finite() || !p.world_pos.is_finite() {
                    return false;
                }
                let dist = (body_pos - p.world_pos).length();
                if !dist.is_finite() || dist > max_rope {
                    return false;
                }
                p.hooked = Some((entity, node));
                p.rope_out = dist.clamp(0.15, max_rope);
            }
            None => {
                p.hooked = None;
                p.tension = 0.0;
            }
        }
        self.revision += 1;
        true
    }

    /// Toggles the brake/ratchet/feathering lock on a winch, blades, or axle.
    pub fn toggle_brake(&mut self, id: MechId) -> Option<bool> {
        let p = self.parts.get_mut(&id)?;
        p.brake = !p.brake;
        let state = p.brake;
        self.revision += 1;
        Some(state)
    }

    /// Removes a part (and any attachments on that axle or belts attached to it).
    pub fn remove_part(&mut self, id: MechId) -> bool {
        if self.parts.remove(&id).is_none() {
            return false;
        }
        let children: Vec<MechId> = self
            .parts
            .values()
            .filter(|p| p.axle == Some(id))
            .map(|p| p.id)
            .collect();
        for c in &children {
            self.parts.remove(c);
        }
        let mut gone = BTreeSet::new();
        gone.insert(id);
        gone.extend(children);
        self.belts
            .retain(|_, b| !gone.contains(&b.a) && !gone.contains(&b.b));
        self.measured.retain(|id, _| self.parts.contains_key(id));
        self.dirty = true;
        self.revision += 1;
        true
    }

    /// Removes a single belt by id.
    pub fn remove_belt(&mut self, id: u32) -> bool {
        let removed = self.belts.remove(&id).is_some();
        if removed {
            self.dirty = true;
            self.revision += 1;
        }
        removed
    }

    /// Unhooks winches whose load entity no longer exists anywhere (a merely parked
    /// load keeps its hook and its paid-out rope; a gone one must not be drawn to).
    pub fn retain_hooks(&mut self, exists: impl Fn(u32) -> bool) {
        for p in self.parts.values_mut() {
            if let Some((hooked, _node)) = p.hooked
                && !exists(hooked)
            {
                p.hooked = None;
                p.tension = 0.0;
            }
        }
    }

    /// Drops parts whose host entity no longer exists.
    pub fn retain_hosts(&mut self, mut exists: impl FnMut(u32) -> bool) {
        let gone: Vec<MechId> = self
            .parts
            .values()
            .filter_map(|p| match p.host {
                MountHost::Entity(e, _) if !exists(e) => Some(p.id),
                _ => None,
            })
            .collect();
        for id in gone {
            self.remove_part(id);
        }
    }
}
