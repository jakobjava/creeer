//! A [`MechWorld`] as a save keeps it (G3.1, save version 16): parts, belts, next ids and
//! revision out, and back in on load. The drivetrain islands are rebuilt from the topography
//! on the next step, so they are not kept.

use super::solver::MechWorld;
use super::topology::{BRAKE_CAPACITY, GEAR_BACKLASH, SHAFT_STIFFNESS, island_states};
use super::types::{BeltLink, ElemKey, ElemState, MechId, MechKind, MechPart};
use super::validate::{sanitize_belts, sanitize_parts};
use std::f64::consts::PI;

/// Clamps one restored element state to the range its element can physically
/// reach in a running machine (REVIEW-2 #3). The bounds are the mech data's
/// own, not new constants: a shaft's twist at the strongest holding torque
/// in the system (the brake capacity) over its stiffness, a gear's twist
/// within its backlash play, a belt's carried torque within its capstan
/// capacity from the restored belt and pulley radii, and any other carried
/// torque within the brake capacity that caps every holding element. Belt,
/// bearing and brake twists are never integrated by the solver (only shaft
/// wind-up and gear place-in-play are), so a running machine saves 0 there
/// and a restored value is reset to it. Finite-but-absurd values (1e300)
/// pass the finiteness filter in `restore` and would overflow the shaft
/// strain energy `½kφ²` to inf on the next step without this clamp.
fn clamp_restored(mut s: ElemState, belt_capacity: impl Fn(u32) -> f64) -> ElemState {
    let held = BRAKE_CAPACITY;
    match s.key {
        ElemKey::Shaft(..) => {
            s.twist = s
                .twist
                .clamp(-held / SHAFT_STIFFNESS, held / SHAFT_STIFFNESS);
            s.carried = s.carried.clamp(-held, held);
        }
        ElemKey::Gear(..) => {
            s.twist = s.twist.clamp(-GEAR_BACKLASH, GEAR_BACKLASH);
            s.carried = s.carried.clamp(-held, held);
        }
        ElemKey::Belt(id) => {
            s.twist = 0.0;
            let cap = belt_capacity(id);
            s.carried = s.carried.clamp(-cap, cap);
        }
        ElemKey::Bearing(_) | ElemKey::Brake(_) | ElemKey::CrankSlider(..) => {
            // A crank-slider's twist is never integrated (its Jacobian is
            // recomputed from the crank angle each step); its carried crank
            // torque is bounded like every holding element's.
            s.twist = 0.0;
            s.carried = s.carried.clamp(-held, held);
        }
    }
    s
}

impl MechWorld {
    /// Everything a save keeps of this world: its parts and belts in id order, the next ids to
    /// hand out (so a restored world never reissues one), its sync revision, and each
    /// drivetrain element's twist/grip state — derived islands rebuilt from parts alone
    /// would lose the preload and grip a running machine carries (mech #5).
    pub fn snapshot(
        &self,
    ) -> (
        Vec<MechPart>,
        Vec<BeltLink>,
        MechId,
        u32,
        u64,
        Vec<ElemState>,
    ) {
        // Before the first step after a restore the islands are not rebuilt yet; the
        // pending restored state is then what a re-save must keep.
        let elem_state = if self.islands.is_empty() {
            self.pending_elem.clone()
        } else {
            island_states(self.islands.iter())
        };
        (
            self.parts.values().cloned().collect(),
            self.belts.values().copied().collect(),
            self.next_id.max(1),
            self.next_belt.max(1),
            self.revision,
            elem_state,
        )
    }

    /// Restores a world's [`MechWorld::snapshot`] (a save load). Ids are never reissued: the
    /// next-id counters are raised past every restored id. Drivetrain islands rebuild on the
    /// next step.
    pub fn restore(
        &mut self,
        parts: Vec<MechPart>,
        belts: Vec<BeltLink>,
        next_id: MechId,
        next_belt: u32,
        revision: u64,
        elem_state: Vec<ElemState>,
    ) {
        // A crafted save must not poison the solver (mech #2): degenerate parts and
        // belts are dropped here, at the one restore boundary.
        let parts = sanitize_parts(parts);
        let belts = sanitize_belts(belts, &parts);
        let top_part = parts.iter().map(|p| p.id).max().unwrap_or(0);
        let top_belt = belts.iter().map(|b| b.id).max().unwrap_or(0);
        self.parts = parts.into_iter().map(|p| (p.id, p)).collect();
        self.belts = belts.into_iter().map(|b| (b.id, b)).collect();
        self.next_id = next_id.max(top_part.saturating_add(1)).max(1);
        self.next_belt = next_belt.max(top_belt.saturating_add(1)).max(1);
        self.revision = revision;
        self.islands.clear();
        // Measured-gear links are runtime discovery, not saved state: the
        // provider re-links each mounted gear from its persisted solid.
        self.measured.clear();
        // Non-finite kept state resets that element (a crafted save); finite
        // state is clamped to what its element can physically carry, so a
        // twist of ~1e300 cannot poison the next step (REVIEW-2 #3).
        let belt_cap = |id: u32| -> f64 {
            let Some(belt) = self.belts.get(&id) else {
                return BRAKE_CAPACITY;
            };
            let radius = |part: u32| match self.parts.get(&part).map(|p| &p.kind) {
                Some(MechKind::Pulley { radius }) => *radius,
                _ => 0.0,
            };
            creeer_mech::belt_capacity(belt.pretension, radius(belt.a), PI, belt.mu)
        };
        self.pending_elem = elem_state
            .into_iter()
            .filter(|s| s.twist.is_finite() && s.carried.is_finite())
            .map(|s| clamp_restored(s, belt_cap))
            .collect();
        self.dirty = true;
    }
}
