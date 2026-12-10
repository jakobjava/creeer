//! A [`MechWorld`] as a save keeps it (G3.1, save version 16): parts, belts, next ids and
//! revision out, and back in on load. The drivetrain islands are rebuilt from the topography
//! on the next step, so they are not kept.

use super::solver::MechWorld;
use super::types::{BeltLink, MechId, MechPart};
use super::validate::{sanitize_belts, sanitize_parts};

impl MechWorld {
    /// Everything a save keeps of this world: its parts and belts in id order, the next ids to
    /// hand out (so a restored world never reissues one), and its sync revision. The rebuilt
    /// drivetrain islands are derived from the parts and belts, so they are not kept.
    pub fn snapshot(&self) -> (Vec<MechPart>, Vec<BeltLink>, MechId, u32, u64) {
        (
            self.parts.values().cloned().collect(),
            self.belts.values().copied().collect(),
            self.next_id.max(1),
            self.next_belt.max(1),
            self.revision,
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
        self.dirty = true;
    }
}
