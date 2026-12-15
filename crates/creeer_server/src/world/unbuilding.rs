//! Taking apart (G2.6, ADR-0033): the joint nearest where the player points on a built
//! structure has its fasteners taken out (nails drawn, a peg knocked out, a lashing undone)
//! after the time it takes; what it held may then fall apart (`apart.rs`).

use super::building::UnderWay;
use super::building_cut::part_chain;
use super::building_cut_gap::crosswise_gap;
use super::building_section::section_from_cross;
use super::locked_head::LockedHead;
use super::*;
use creeer_sim::solid::SolidCut;
use creeer_sim::solid::work::apply_contact_hot;

/// How long taking a joint apart takes by hand (s: an estimate, as fastening's).
const UNDOING: f64 = 10.0;
/// How far from the point aimed at a joint is found (m).
const NEAR: f64 = 0.2;

impl ServerWorld {
    /// Player `by` begins taking apart the joint of built structure `built` nearest `at`.
    pub(super) fn begin_unfastening(
        &mut self,
        by: EntityId,
        built: EntityId,
        at: DVec3,
    ) -> Result<(), String> {
        if !self.building.built.contains_key(&built) {
            return Err("it is not built: nothing to take apart".into());
        }
        if self.carried(by).is_some() {
            return Err("both hands are needed: put down what you hold".into());
        }
        self.joint_near(built, at)?;
        // (Ten seconds: a few hundred ticks.)
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let done = self.tick + (UNDOING * 60.0).ceil() as u64;
        let u = UnderWay {
            part: built,
            at,
            fastener: 0,
            done,
            work: super::building::Work::Undo,
        };
        self.building.under_way.insert(by, u);
        self.note(by, format!("taking apart: {UNDOING:.0} s"));
        Ok(())
    }

    /// The joint of structure `id` nearest `at`, if one is within reach of it: a joint's middle,
    /// or for one to a tree (G2.9: it runs to the stem's axis) its end on the part.
    pub(super) fn joint_near(&self, id: EntityId, at: DVec3) -> Result<usize, String> {
        let s = &self.world.bodies[self.index(id).ok_or("it is gone")?].structure;
        let to_tree = |a: usize| s.held_fast(a) && self.tree_holding(s.position[a]).is_some();
        (0..s.element_count())
            .filter_map(|e| s.joint_ends(e).map(|(a, b)| (e, a, b)))
            .map(|(e, a, b)| {
                let p = if to_tree(a) {
                    s.position[b]
                } else {
                    0.5 * (s.position[a] + s.position[b])
                };
                (e, (p - at).length())
            })
            .filter(|(_, d)| *d < NEAR)
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(e, _)| e)
            .ok_or_else(|| "no joint there".into())
    }

    /// A joint taken apart, its time up: if its maker still reaches it.
    pub(super) fn unfasten_due(&mut self, by: EntityId, u: &UnderWay) -> Result<(), String> {
        self.index(u.part).ok_or("it is gone")?;
        let at = u.at;
        self.within_reach(by, at)?;
        let e = self.joint_near(u.part, at)?;
        let i = self.index(u.part).ok_or("it is gone")?;
        let body = &mut self.world.bodies[i];
        body.structure.sever(e);
        body.solver.refactor(&body.structure);
        body.wake();
        Ok(())
    }
}

/// The least ligament that still carries a cut element (m²): below it the
/// wood left over one notch mouth (0.1 m along the grain) is under the
/// sliver volume (ARCHITECTURE §1.1 rule g: `SLIVER_VOL` 2e-6 m³ of dust),
/// so the element is severed there instead of carrying on a strand.
const SEVER_AREA: f64 = 2e-5;

impl ServerWorld {
    /// A blow by `by` on built structure `id` at `at` along `way` (W3-10):
    /// ordinary contact work on the struck part's own solid — the nearest
    /// member's part is raycast in its local frame and worked by the
    /// locked head's `Contact` (`apply_contact`, the one cut planner) —
    /// then every element of the part is re-sliced from the edited solid
    /// and its FEA section rewritten, until a spent ligament severs it.
    /// Returns the volume removed (m³, conserved into chips), for the
    /// binding's load; none where `id` is no built structure.
    pub(super) fn strike_built_member(
        &mut self,
        by: EntityId,
        id: EntityId,
        (at, way): (DVec3, DVec3),
        (energy, impulse, locked): (f64, f64, &LockedHead),
    ) -> Option<f64> {
        if !self.building.built.contains_key(&id) {
            return None;
        }
        let i = self.index(id)?;
        // The member nearest the aimed point, as it was found before
        // (verbatim: the same element the counter used, distance to the
        // clamped station). The station itself is the aimed point's own
        // projection (`t_raw` in [0,1]): a wedge's apex is a line, so the
        // re-slice must sample where the blow actually lands, not 5% of
        // an element short of it at a node.
        let (e, t) = {
            let s = &self.world.bodies[i].structure;
            (0..s.element_count())
                .filter_map(|e| s.member(e).map(|(a, b, _)| (e, a, b)))
                .map(|(e, a, b)| {
                    let (pa, pb) = (s.position[a], s.position[b]);
                    let d = pb - pa;
                    let t_raw = (at - pa).dot(d) / d.length_squared();
                    let t = t_raw.clamp(0.05, 0.95);
                    (e, t_raw.clamp(0.0, 1.0), (pa + d * t - at).length())
                })
                .min_by(|x, y| x.2.total_cmp(&y.2))
                .map(|(e, t, _)| (e, t))?
        };
        let p = self
            .building
            .part_solids
            .get(&id)?
            .iter()
            .position(|part| part.elements.contains(&e))?;
        let elements = self.building.part_solids[&id][p].elements.clone();
        let origin_z = self.building.part_solids[&id][p].origin_z;
        let (chain, frame, pa, pb) = {
            let s = &self.world.bodies[i].structure;
            let frame = s.member_frame(e)?;
            let (a, b, _) = s.member(e)?;
            (
                part_chain(s, &elements),
                frame,
                s.position[a],
                s.position[b],
            )
        };
        let link = chain.iter().find(|l| l.e == e)?;
        let (y_frame, z_frame) = (frame.y, frame.z);
        let axis_cur = (pb - pa).normalize_or(DVec3::Z);
        let s_hit = link.s0 + t * (link.s1 - link.s0);
        let on_axis = pa + (pb - pa) * t;
        let at_local = DVec3::new(
            (at - on_axis).dot(y_frame),
            (at - on_axis).dot(z_frame),
            origin_z + s_hit,
        );
        let aim_local =
            DVec3::new(way.dot(y_frame), way.dot(z_frame), way.dot(axis_cur)).normalize_or_zero();
        if aim_local == DVec3::ZERO {
            return Some(0.0);
        }
        let material = self.building.part_solids[&id][p].solid.material.clone();
        let density = self.building.part_solids[&id][p].solid.density;
        let solid = &self.building.part_solids[&id][p].solid;
        // Cast from behind the aimed point along the swing (the generic
        // pattern). A swing whose way runs obliquely along the member can
        // graze past the remaining surface by a hair (the aimed point
        // stands where wood has since been cut away): then cast squarely
        // in from outside at that station, as the standing stem cast does.
        let outward = DVec3::new(at_local.x, at_local.y, 0.0).normalize_or(DVec3::Y);
        let hit = solid
            .raycast(at_local - aim_local * 0.45, aim_local, 1.5)
            .or_else(|| solid.raycast(at_local + outward * 0.45, -outward, 1.5))
            .or_else(|| solid.raycast(at_local - aim_local * 0.8, aim_local, 2.5));
        let hit = hit?;
        let grain = DVec3::Z;
        // Across the grain, unless the face struck is a groove wall
        // (its normal along the grain, where the cross degenerates):
        // then across the swing's own drive across the grain.
        let across = grain.cross(hit.normal);
        let perp = if across.length_squared() > 0.01 {
            across.normalize()
        } else {
            grain
                .cross(aim_local)
                .normalize_or(hit.normal.any_orthonormal_vector())
        };
        // GS-3: the locked head's edge under the held tool's pose at the
        // blow, in the part frame (y, z, axis); no wedge edge keeps the
        // across-grain fallback above, as before. Sizing projects it
        // square to the drive, unchanged.
        let edge_local = self
            .locked_edge_world(locked)
            .map(|w| DVec3::new(w.dot(y_frame), w.dot(z_frame), w.dot(axis_cur)))
            .unwrap_or(perp);
        let Some(law) = self.workpiece_law(&material) else {
            self.note(by, format!("no material data for {material}"));
            return Some(0.0);
        };
        let contact =
            self.locked_contact(locked, energy, impulse, &material, aim_local, edge_local);
        // The contact itself, on the part solid (only matter work here).
        // A contact that leaves the solid in pieces severs the member
        // only where the pieces part across the grain (`crosswise_gap`):
        // a turned blade's along-grain split leaves strips side by side
        // along the whole member, which a station partition would cut
        // in the wrong place and strand.
        let hot = self
            .building
            .part_solids
            .get(&id)
            .and_then(|parts| parts.get(p))
            .and_then(|part| {
                self.items
                    .densities
                    .as_ref()
                    .and_then(|d| d.hot_for_solid(&part.solid))
            });
        let applied = {
            let parts = self.building.part_solids.get_mut(&id)?;
            let part = &mut parts[p];
            match apply_contact_hot(&mut part.solid, &law, hot.as_ref(), hit, &contact) {
                Ok(o) => {
                    let comps = part.solid.components_with_law(Some(&law));
                    let gap = crosswise_gap(&part.solid, &comps, hit.point.z, SEVER_AREA);
                    Ok((o, gap))
                }
                Err(why) => Err(why),
            }
        };
        let (outcome, severed_gap) = match applied {
            Ok(v) => v,
            Err(why) => {
                self.note(by, why.into());
                return Some(0.0);
            }
        };
        if !outcome.changed {
            return Some(0.0);
        }
        let removed_mass = outcome.removed_m3 * density;
        if let Some(entity) = locked.entity {
            self.wear_head(entity, outcome.wear_m3);
        }
        let hit_world = on_axis
            + y_frame * (hit.point.x - at_local.x)
            + z_frame * (hit.point.y - at_local.y)
            + axis_cur * (hit.point.z - at_local.z);
        if !outcome.shed.is_empty() {
            let surface_k = self.building.part_solids[&id][p].solid.heat.surface_k;
            self.lay_shed_droplets(&outcome.shed, hit_world, surface_k);
        }
        if matches!(outcome.cut, SolidCut::Peel { .. }) {
            self.lay_bark_strip(&material, removed_mass, hit_world);
        } else if removed_mass > 0.0 {
            // However small the removal (a tap's 5e-5 kg), its chips are
            // laid: the solid has lost the volume either way, and mass
            // that goes nowhere is mass from nothing (LAWS 3).
            self.lay_wood_chips(&material, density, removed_mass, hit_world);
        }
        // Re-slice every element of the part at its mid-station and at the
        // hit station clamped into it (a notch between mids must still
        // shrink the element it lies in): the leaner slice is the
        // element's section.
        let solid_after = self.building.part_solids[&id][p].solid.clone();
        let (writes, spent_at) = {
            let part = &self.building.part_solids[&id][p];
            let mut writes = Vec::new();
            let mut spent_at: Option<f64> = None;
            for l in &chain {
                let mut best: Option<(f64, f64, Option<creeer_sim::solid::CrossSection>)> = None;
                for cand in [
                    0.5 * (l.s0 + l.s1),
                    (hit.point.z - origin_z).clamp(l.s0, l.s1),
                ] {
                    let z = origin_z + cand;
                    let cs = part.solid.slice_section(DVec3::new(0.0, 0.0, z), DVec3::Z);
                    let area = cs.as_ref().map_or(0.0, |c| c.area);
                    if best.as_ref().is_none_or(|(a, _, _)| area < *a) {
                        best = Some((area, z, cs));
                    }
                }
                let (area, z, cs) = best.expect("candidates");
                match cs {
                    Some(cs) if area >= SEVER_AREA => {
                        writes.push((l.e, section_from_cross(&cs, &part.virgin_at(z))));
                    }
                    _ => {
                        if spent_at.is_none() {
                            spent_at = Some(z);
                        }
                    }
                }
            }
            (writes, spent_at)
        };
        let gap = severed_gap.or(spent_at);
        if let Some(gap_z) = gap
            && self.sever_part_at(
                id,
                i,
                p,
                &chain,
                gap_z,
                origin_z,
                severed_gap.is_some(),
                &solid_after,
            )
        {
            self.note(by, "cut through".into());
            return Some(outcome.removed_m3);
        }
        // Not severed: the shrunk sections take effect (refactored, woken)
        // and the struck element's hulls show the notch deepening.
        {
            let body = &mut self.world.bodies[i];
            for (el, section) in writes {
                body.structure.set_member_section(el, section);
            }
            body.solver.refactor(&body.structure);
            body.wake();
        }
        self.refresh_notch_hulls(id, i, e, &chain, origin_z, &solid_after);
        Some(outcome.removed_m3)
    }
}
