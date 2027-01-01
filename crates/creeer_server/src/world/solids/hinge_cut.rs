//! Cutting at the strip a falling stem turns on (ADR-0170): it is wood like the rest. The strip is
//! in neither the stump nor the stem (the joint stands for it, `hinge.rs`), so a blow that takes
//! wood off either at the strip's end takes the same share of the strip.

use super::*;

/// How far into the stump and the stem their sections at the strip are taken (m): past the
/// slivers the parting left.
const INTO: f64 = 4.0e-3;

/// A strip a blow may cut: its stem, and how much wood met it then, on the stump and on the stem
/// (area, section modulus).
pub(in crate::world) struct Strip {
    stem: EntityId,
    met: [Option<(f64, f64)>; 2],
}

impl ServerWorld {
    /// The strip between `struck` (a stump, or the stem on it) and the other, if there is one.
    pub(in crate::world) fn strip_at(&self, struck: EntityId) -> Option<Strip> {
        let root = self.compound_root_of(struck);
        let stem = *(self.trees.hinged.iter()).find(|stem| {
            **stem == root
                || (self.solids.stems.get(stem)).and_then(|tree| self.rooted_of(*tree))
                    == Some(root)
        })?;
        let met = self.strip_met(stem)?;
        Some(Strip { stem, met })
    }

    fn strip_met(&self, stem: EntityId) -> Option<[Option<(f64, f64)>; 2]> {
        let &(pivot, across) = self.trees.hinged_pivots.get(&stem)?;
        let (at, turn) = self.piece_world_pose(stem)?;
        let (pivot, across) = (at + turn * pivot, turn * across);
        let stump = (self.solids.stems.get(&stem)).and_then(|tree| self.rooted_of(*tree));
        // (The stem was parted from the stump along a slope, as steep as the notch opened.)
        let i = self.index(stem)?;
        let joint = (self.world.joints().iter()).find(|j| j.a.0 == i && j.b.is_none())?;
        let slope = match joint.kind {
            creeer_physics::world::joint::Kind::Hinge {
                range: Some((_, to)),
            } => to,
            _ => 0.0,
        };
        let measured = |id: EntityId, way: f64| {
            let (at, turn) = self.piece_world_pose(id)?;
            let own = turn.conjugate();
            let across = own * across;
            let (sin, cos) = creeer_math::det::sin_cos(slope);
            let normal = (DVec3::Z * cos - across.cross(DVec3::Z) * sin).normalize_or(DVec3::Z);
            let point = own * (pivot - at) + normal * (way * INTO);
            let solid = self.solids.bodies.get(&id)?;
            let (area, modulus, _) = self.strip_strength(solid, (point, normal), across)?;
            Some((area, modulus))
        };
        Some([stump.and_then(|s| measured(s, -1.0)), measured(stem, 1.0)])
    }

    /// After a blow: the strip has lost what the wood it joins lost where it meets it.
    pub(in crate::world) fn strip_struck(&mut self, strip: &Strip) {
        let Some(now) = self.strip_met(strip.stem) else {
            return;
        };
        let (mut area, mut modulus) = (1.0_f64, 1.0_f64);
        for (had, has) in strip.met.iter().zip(now) {
            let Some(had) = had else { continue };
            let has = has.unwrap_or_default();
            area = area.min(has.0 / had.0);
            modulus = modulus.min(has.1 / had.1);
        }
        if let Some(held) = self.trees.hinged_strength.get_mut(&strip.stem) {
            // (Cut through it bears nothing, and the next tick tells it so.)
            held.0 = (held.0 * area).max(1e-12);
            held.1 = (held.1 * modulus).max(1e-15);
        }
        if let (Some(i), true) = (self.index(strip.stem), area < 1.0) {
            self.world.bodies[i].wake();
        }
    }
}
