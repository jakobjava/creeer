//! The structural tick wired into an actual world step (ADR-0071 D3, the
//! GS-10 increment): every awake bonded compound root — supported (rooted,
//! clamped at its foot) or loose — is priced under its own loads, and
//! load-driven bond failure commits through the one shared commit, with no
//! strike handler deciding the outcome. Loads come from the pieces
//! themselves: gravity over piece wood masses at their centres and bonded
//! carried mass at its bond's stem anchor, the line of action through the
//! mass centre along gravity met at the root ring's station plane — the
//! GS-7 `compound_load` lumps, handed in the root (axis) frame. Wind rides
//! bond drag areas; none exist server-side yet, so no area is invented
//! (LAWS 2) and wind shifts nothing until they do. The pure sim tick
//! (`structural_severances`) decides which cell bonds let go; this module
//! only converts world loads into its body-local contract and commits its
//! severances once, then lets the shared commit split the entity.

use super::*;
use creeer_sim::solid::{DragPoint, WeightedPoint, compound_load};

impl ServerWorld {
    /// One structural tick: every awake bonded compound root priced under
    /// load. Sleeping compounds are not priced (the wake gate, ADR-0059
    /// rule d); single solids keep their own paths.
    pub(super) fn structural_tick(&mut self) {
        let mut roots: Vec<EntityId> = self
            .solids
            .bodies
            .keys()
            .filter(|id| !self.solids.piece_pose.contains_key(id))
            .filter(|id| self.is_compound(**id))
            .copied()
            .collect();
        roots.sort();
        roots.dedup();
        for root in roots {
            self.tick_compound_root(root);
        }
    }

    /// Prices compound root `root` under load and commits whatever severs.
    fn tick_compound_root(&mut self, root: EntityId) {
        let Some(idx) = self.index(root) else {
            return;
        };
        if self.world.bodies[idx].sleep.asleep {
            return;
        }
        let solid = match self.solids.bodies.get(&root).cloned() {
            Some(s) => s,
            None => return,
        };
        // Supported compounds' piece bonds are priced here by the junction
        // pass; loose roots' by the per-step loose pass — one owner per bond
        // per step, never both, so nothing commits twice.
        if self.supported_root(root) {
            self.sever_compound_bonds(root, super::trees_sever::SEVER_OVER_TICKS);
        }
        let axis = solid.grain.unwrap_or(DVec3::Z);
        let axis = axis.normalize_or_zero();
        if axis == DVec3::ZERO {
            return;
        }
        let Some((origin, turn)) = self.root_world_pose(root) else {
            return;
        };
        let gravity = self
            .world
            .planet
            .as_ref()
            .map_or(DVec3::ZERO, |p| p.acceleration(origin));
        let g_root = turn.conjugate() * gravity;
        if g_root.length_squared() <= 1e-24 {
            return;
        }
        // Loads above the root ring: every piece's wood mass at its centre
        // in the root frame, bonded carried mass at its bond's stem anchor.
        let pieces = super::solids::compound_pieces(&self.solids, root);
        let mut masses: Vec<WeightedPoint> = Vec::new();
        let mut carried: Vec<WeightedPoint> = Vec::new();
        for (pid, pos, rel) in &pieces {
            let Some(piece) = self.solids.bodies.get(pid) else {
                continue;
            };
            let (m, cen, _) = piece.mass_properties();
            if m > 0.0 {
                masses.push(WeightedPoint {
                    mass_kg: m,
                    centre: *pos + *rel * cen,
                });
            }
        }
        for bond in self.solids.bonds.iter().filter(|b| b.stem == root) {
            if bond.foliage_kg > 0.0 {
                carried.push(WeightedPoint {
                    mass_kg: bond.foliage_kg,
                    centre: bond.stem_local,
                });
            }
        }
        let total: f64 = masses.iter().chain(carried.iter()).map(|p| p.mass_kg).sum();
        if total <= 0.0 {
            return;
        }
        // The root ring's station plane: the root piece's foot along the
        // grain axis, in root-frame coordinates (the base station included).
        let Some((blo, bhi)) = solid.bounds() else {
            return;
        };
        let foot = axial_lo(blo, bhi, axis);
        let station = axis * foot;
        // Wind in the root frame; bond drag areas ride it (none staged).
        let wind_world = self
            .surroundings
            .sky
            .as_ref()
            .map_or(DVec3::ZERO, |s| s.wind);
        let wind = turn.conjugate() * wind_world;
        let drags: Vec<DragPoint> = Vec::new();
        let (weight_n, load_at) =
            compound_load(&masses, &carried, &drags, station, axis, wind);
        // The axial compressive resultant along the grain: the load line's
        // own component. A grain across gravity prices nothing axially (its
        // bending-only load is not this tick's axial contract).
        let g_unit = g_root.normalize();
        let axial = -g_unit.dot(axis);
        if !(axial > 1e-9) {
            return;
        }
        let weight_axial = weight_n * axial;
        self.commit_structural_severances(root, weight_axial, load_at, axis);
    }
}

/// The lowest coordinate along `axis` over an AABB (m): the root ring's foot.
fn axial_lo(lo: DVec3, hi: DVec3, axis: DVec3) -> f64 {
    let at = |a: f64, l: f64, h: f64| if a >= 0.0 { a * l } else { a * h };
    at(axis.x, lo.x, hi.x) + at(axis.y, lo.y, hi.y) + at(axis.z, lo.z, hi.z)
}

impl ServerWorld {
    /// Whether `root`'s body node is held by a support (clamped or pinned):
    /// supported compounds are priced by the structural tick, loose bodies by
    /// the per-step loose pass, so a bond has exactly one owner per step.
    /// Read from the physics support masks — generic, no tree knowledge: a
    /// player-built clamped bonded body prices exactly like a rooted one.
    pub(super) fn supported_root(&self, root: EntityId) -> bool {
        let Some(idx) = self.index(root) else {
            return false;
        };
        let s = &self.world.bodies[idx].structure;
        s.is_anchored()
    }
}
