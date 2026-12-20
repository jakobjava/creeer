//! The structural tick wired into an actual world step (ADR-0071 D3, the
//! GS-10 increment): every dirty awake bonded compound root — supported
//! (rooted, clamped at its foot) or loose — is priced under its own loads,
//! and load-driven bond failure commits through the one shared commit, with
//! no strike handler deciding the outcome. Loads come from the pieces
//! themselves: gravity over piece wood masses at their centres and bonded
//! carried mass at its bond's stem anchor, priced per station with only the
//! mass above the station plane (ADR-0071 D3 stem stations) — a column's
//! base carries its crown's weight, its crown carries almost nothing of it.
//! The load is the net of gravity and the compound's own acceleration
//! `g − a`: a body at rest prices its weight, a free-falling body prices
//! nothing (its fibres carry no load), a hung body prices the hang. Wind
//! rides bond drag areas; none exist server-side yet, so no area is invented
//! (LAWS 2) and wind shifts nothing until they do. The pure sim tick
//! (`structural_severances_stations`) decides which cell bonds let go; this
//! module only converts world loads into its body-local contract and commits
//! its severances once.

use super::*;
use creeer_sim::solid::{Severance, WeightedPoint};

/// Sustained overload ticks before fibres tear (30 ticks at 60 Hz).
pub(super) const SEVER_OVER_TICKS: u32 = 30;

impl ServerWorld {
    /// One structural tick: every dirty awake bonded compound root priced
    /// under load. Sleeping compounds are not priced (the wake gate,
    /// ADR-0059 rule d); single solids keep their own paths. Untouched
    /// compounds never tick: a root ticks only when a blow landed on it, a
    /// bond severed, a fastening changed, its revision moved, or the wind
    /// changed since its last tick (ADR-0071 D3 dirty gating).
    pub(super) fn structural_tick(&mut self) {
        let wind = self
            .surroundings
            .sky
            .as_ref()
            .map(|s| s.wind)
            .unwrap_or(DVec3::ZERO);
        let wind_changed =
            (wind - self.structural.wind_seen).length_squared() > WIND_EPS * WIND_EPS;
        self.structural.wind_seen = wind;
        let dirty: Vec<EntityId> = self
            .solids
            .bodies
            .keys()
            .filter(|id| !self.solids.piece_pose.contains_key(id))
            .filter(|id| self.is_compound(**id))
            .filter(|id| {
                wind_changed
                    || self.structural.dirty_set.contains(id)
                    || self.structural_loaded(**id)
            })
            .copied()
            .collect();
        self.structural.dirty_set.clear();
        for root in dirty {
            self.tick_compound_root(root);
        }
    }

    /// Whether `root` carries an applied load right now (the loaded gate,
    /// ADR-0059 rule d): a hung or powered load prices the compound it
    /// hangs from even with no blow, cut or fastening touching it.
    fn structural_loaded(&self, root: EntityId) -> bool {
        let Some(idx) = self.index(root) else {
            return false;
        };
        self.world.bodies[idx]
            .structure
            .load
            .iter()
            .any(|f| f.length_squared() > 1e-18)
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
        let Some(law) = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.law_for_solid(&solid))
        else {
            return;
        };
        // Supported compounds' piece bonds are priced here by the junction
        // pass; loose roots' by the per-step loose pass — one owner per bond
        // per step, never both, so nothing commits twice.
        if self.supported_root(root) {
            self.sever_compound_bonds(root, SEVER_OVER_TICKS);
        }
        let axis = solid.grain.unwrap_or(DVec3::Z);
        let axis = axis.normalize_or_zero();
        if axis == DVec3::ZERO {
            return;
        }
        let Some((origin, turn)) = self.root_world_pose(root) else {
            return;
        };
        let s = &self.world.bodies[idx].structure;
        let (vel, spin) = (s.velocity[0], s.angular_velocity[0]);
        let (prev_vel, _) = self
            .solids
            .prev_motion
            .get(&root)
            .copied()
            .unwrap_or((vel, spin));
        let accel = (vel - prev_vel) / DT;
        let gravity = self
            .world
            .planet
            .as_ref()
            .map_or(DVec3::ZERO, |p| p.acceleration(origin));
        // Net load the fibres carry: gravity less the compound's own
        // acceleration (`g − a`; at rest the weight, in free fall nothing).
        let net_world = gravity - accel;
        let g_root = turn.conjugate() * net_world;
        if g_root.length_squared() <= 1e-24 {
            return;
        }
        // The masses the load sums over, in the root frame, once: the root
        // piece's cells above the station are read per station below.
        let pieces = super::solids::compound_pieces(&self.solids, root);
        let mut branch_loads: Vec<(EntityId, f64, DVec3, f64, DVec3)> = Vec::new();
        for bond in self.solids.bonds.iter().filter(|b| b.stem == root) {
            let Some((_, pos, rel)) = pieces.iter().find(|(pid, _, _)| *pid == bond.branch) else {
                continue;
            };
            let (m, cen, _) = match self.solids.bodies.get(&bond.branch) {
                Some(p) => p.mass_properties(),
                None => continue,
            };
            branch_loads.push((
                bond.branch,
                m,
                *pos + *rel * cen,
                bond.foliage_kg,
                bond.stem_local,
            ));
        }
        let scale = g_root.length() / creeer_sim::solid::GRAVITY_M_S2;
        let g_unit = g_root.normalize();
        let axial = -g_unit.dot(axis);
        if axial <= 1e-9 {
            return;
        }
        let cells = solid.cells().to_vec();
        let density = solid.density;
        let severances: Vec<Severance> =
            solid.structural_severances_stations(&law, axis, &|s: f64| {
                let mut masses: Vec<WeightedPoint> = Vec::new();
                let mut carried: Vec<WeightedPoint> = Vec::new();
                for c in &cells {
                    if c.centroid.dot(axis) > s && c.volume > 0.0 {
                        masses.push(WeightedPoint {
                            mass_kg: c.volume * density * scale,
                            centre: c.centroid,
                        });
                    }
                }
                for (_, m, centre, foliage, anchor) in &branch_loads {
                    if anchor.dot(axis) > s {
                        if *m > 0.0 {
                            masses.push(WeightedPoint {
                                mass_kg: m * scale,
                                centre: *centre,
                            });
                        }
                        if *foliage > 0.0 {
                            carried.push(WeightedPoint {
                                mass_kg: foliage * scale,
                                centre: *anchor,
                            });
                        }
                    }
                }
                let station = axis * s;
                let drags: Vec<creeer_sim::solid::DragPoint> = Vec::new();
                let (weight_n, load_at) = creeer_sim::solid::compound_load(
                    &masses,
                    &carried,
                    &drags,
                    station,
                    axis,
                    DVec3::ZERO,
                );
                (weight_n * axial, load_at)
            });
        if severances.is_empty() {
            return;
        }
        self.commit_severance_set(root, solid, severances);
    }
}

/// Wind change that re-ticks every root (m/s): a gust beyond this since the
/// last tick's snapshot re-prices every awake compound once.
const WIND_EPS: f64 = 1e-3;

impl ServerWorld {
    /// Marks the compound root owning solid `id` dirty for the structural
    /// tick: a blow landed, a bond severed, a fastening changed or any
    /// commit moved its revision (ADR-0071 D3). Single solids are not
    /// compounds; they keep their own paths.
    pub(super) fn mark_compound_dirty(&mut self, id: EntityId) {
        let root = self.compound_root_of(id);
        if self.is_compound(root) {
            self.structural.dirty_set.insert(root);
        }
    }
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

/// The structural tick's own bookkeeping (ADR-0071 D3 dirty gating).
#[derive(Debug)]
pub(super) struct StructuralTickState {
    /// Compound roots dirty since their last pricing.
    pub(super) dirty_set: std::collections::BTreeSet<EntityId>,
    /// The wind the tick last priced under (m/s).
    pub(super) wind_seen: DVec3,
}

impl Default for StructuralTickState {
    fn default() -> Self {
        Self {
            dirty_set: std::collections::BTreeSet::new(),
            wind_seen: DVec3::ZERO,
        }
    }
}
