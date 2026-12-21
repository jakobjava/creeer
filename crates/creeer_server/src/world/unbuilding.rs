//! Taking apart (G2.6, ADR-0033): the joint nearest where the player points on a built
//! structure has its fasteners taken out (nails drawn, a peg knocked out, a lashing undone)
//! after the time it takes; what it held may then fall apart (`apart.rs`).
//!
//! Built members' cuts are worked by the one strike handler
//! (`contact_work.rs`, GS-5); this file owns their post-commit hook
//! (`after_part_cut`): re-slicing the FEA sections from the edited part
//! solid and severing a spent element.

use super::building::UnderWay;
use super::building_cut::Link;
use super::building_cut_gap::{crosswise_gap, element_masses_from_solid};
use super::building_section::section_from_cross;
use super::*;
use creeer_sim::solid::SolidBody;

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
        let id_i = self.index(id).ok_or("it is gone")?;
        let s = &self.world.bodies[id_i].structure;
        let to_tree = |a: usize| {
            (s.held_fast(a) || self.tied_tree(id_i, a).is_some())
                && self.tree_holding(s.position[a]).is_some()
        };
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

/// How long taking a joint apart takes by hand (s: an estimate, as fastening's).
const UNDOING: f64 = 10.0;
/// How far from the point aimed at a joint is found (m).
const NEAR: f64 = 0.2;

/// The least ligament that still carries a cut element (m²): below it
/// the wood left over one notch mouth (0.1 m along the grain) is under
/// the settled sliver volume (`SLIVER_VOL` 2e-6 m³, ARCHITECTURE §1.1
/// rule g -- cells under `MIN_CELL_VOL` are in any case culled as dust
/// by clipping), so the element is severed there instead of carrying on
/// a strand. A sliver rule over geometry, not a strength: material
/// failure under load is the FEA utilisation on the shrunk section
/// (W3-10), never this area.
const SEVER_AREA: f64 = creeer_sim::solid::ops::SLIVER_VOL / 0.1;

impl ServerWorld {
    /// The built-member hook after the handler's commit (GS-5): the
    /// contact already worked the struck part's solid and the handler
    /// stored the edited solid back in the registry; this re-slices
    /// every element of the part from it (at its mid-station and at the
    /// hit station clamped into it, so a notch between mids shrinks the
    /// element it lies in) and severs the element at a spent ligament.
    /// A contact that left the solid in pieces severs the member only
    /// where the pieces part across the grain (`crosswise_gap`): a
    /// turned blade's along-grain split leaves strips side by side,
    /// which a station partition would cut in the wrong place.
    /// `element` is the struck element (its hulls show the notch).
    /// Returns true where the sever was made.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn after_part_cut(
        &mut self,
        by: Option<EntityId>,
        id: EntityId,
        part: usize,
        element: usize,
        chain: &[Link],
        hit_z: f64,
        law: &creeer_materials::MatterLaw,
    ) -> bool {
        let Some(i) = self.index(id) else {
            return false;
        };
        let origin_z = self.building.part_solids[&id][part].origin_z;
        let solid_after: SolidBody = self.building.part_solids[&id][part].solid.clone();
        let comps = solid_after.components_with_law(Some(law));
        let severed_gap = crosswise_gap(&solid_after, &comps, hit_z, SEVER_AREA);
        let elem_masses = element_masses_from_solid(&solid_after, origin_z, chain);
        let (writes, spent_at) = {
            let part_ref = &self.building.part_solids[&id][part];
            let mut writes = Vec::new();
            let mut spent_at: Option<f64> = None;
            for l in chain {
                let mut best: Option<(f64, f64, Option<creeer_sim::solid::CrossSection>)> = None;
                for cand in [0.5 * (l.s0 + l.s1), (hit_z - origin_z).clamp(l.s0, l.s1)] {
                    let z = origin_z + cand;
                    let cs = solid_after.slice_section(DVec3::new(0.0, 0.0, z), DVec3::Z);
                    let area = cs.as_ref().map_or(0.0, |c| c.area);
                    if best.as_ref().is_none_or(|(a, _, _)| area < *a) {
                        best = Some((area, z, cs));
                    }
                }
                let (area, z, cs) = best.expect("candidates");
                match cs {
                    Some(cs) if area >= SEVER_AREA => {
                        writes.push((l.e, section_from_cross(&cs, &part_ref.virgin_at(z))));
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
        if let Some(gap_z) = severed_gap.or(spent_at) {
            {
                let body = &mut self.world.bodies[i];
                for &(el, mass_kg) in &elem_masses {
                    if mass_kg > 0.0 {
                        body.structure.set_member_mass(el, mass_kg);
                    }
                }
            }
            if self.sever_part_at(
                id,
                i,
                part,
                chain,
                gap_z,
                origin_z,
                severed_gap.is_some(),
                &solid_after,
            ) {
                if let Some(by) = by {
                    self.note(by, "cut through".into());
                }
                return true;
            }
        }
        // Not severed: the shrunk sections take effect (refactored, woken)
        // with true integrated element masses, and the struck element's hulls
        // show the notch deepening.
        {
            let body = &mut self.world.bodies[i];
            for (el, section) in writes {
                let mass_kg = elem_masses
                    .iter()
                    .find(|(e, _)| *e == el)
                    .map(|(_, m)| *m)
                    .filter(|m| *m > 0.0);
                body.structure
                    .set_member_section_with_mass(el, section, mass_kg);
            }
            body.solver.refactor(&body.structure);
            body.wake();
        }
        self.refresh_notch_hulls(id, i, element, chain, origin_z, &solid_after);
        false
    }
}
