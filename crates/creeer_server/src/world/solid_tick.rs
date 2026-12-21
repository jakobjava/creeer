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
//! rides bond drag areas (born with the bonds in `felling.rs`
//! `attach_branches`, saved as the optional `BDRA` chunk): every drag-carrying
//! or rooted compound root re-prices when `surroundings.sky.wind` moves by
//! more than the dirty tolerance, and steady wind costs nothing (the
//! `last_wind` gate). The pure sim tick
//! (`structural_severances_stations`) decides which cell bonds let go; this
//! module only converts world loads into its body-local contract and commits
//! its severances once.

use super::*;
use creeer_sim::solid::{Severance, WeightedPoint};

/// Sustained overload ticks before fibres tear (30 ticks at 60 Hz).
pub(super) const SEVER_OVER_TICKS: u32 = 30;
/// Wind-change dirty tolerance (m²/s²): a change past 0.1 m/s re-prices the
/// drag-carrying and rooted compound roots once (ADR-0071 D3 wind Δε); steady
/// wind below it never dirties anything.
const WIND_CHANGE_EPS_SQ: f64 = 0.01;

impl ServerWorld {
    /// One structural tick: every dirty awake bonded compound root priced
    /// under load. Sleeping compounds are not priced (the wake gate,
    /// ADR-0059 rule d); single solids keep their own paths. Untouched
    /// compounds never tick: a root ticks only when a blow landed on it, a
    /// bond severed, a fastening changed, its revision moved, it carries an
    /// applied load, or the wind changed by more than the dirty tolerance
    /// (ADR-0071 D3 dirty gating; the wind gate re-marks drag-carrying and
    /// rooted roots, asleep ones still sleep).
    pub(super) fn structural_tick(&mut self) {
        // Wind dirty gate: a wind change re-prices every drag-carrying or rooted
        // compound root once, steady wind costs nothing (ADR-0071 D3 wind Δε).
        let wind = self
            .surroundings
            .sky
            .as_ref()
            .map_or(DVec3::ZERO, |s| s.wind);
        if (wind - self.structural.last_wind).length_squared() > WIND_CHANGE_EPS_SQ {
            for &root in self.trees.rooted_anchors.keys() {
                self.structural.dirty_set.insert(root);
            }
            for b in &self.solids.bonds {
                if b.drag_area > 0.0 {
                    self.structural.dirty_set.insert(b.stem);
                }
            }
            // A wind change prices sleeping rooted and drag-carrying roots too:
            // wake them once (they sleep again as they settle; steady wind wakes
            // nothing).
            for &root in self.structural.dirty_set.iter() {
                if let Some(i) = self.index(root) {
                    self.world.bodies[i].wake();
                }
            }
        }
        self.structural.last_wind = wind;
        let mut dirty: Vec<EntityId> = self
            .solids
            .bonds
            .iter()
            .map(|b| b.stem)
            .filter(|id| {
                !self.solids.piece_pose.contains_key(id)
                    && (self.structural.dirty_set.contains(id) || self.structural_loaded(*id))
            })
            .collect();
        dirty.sort();
        dirty.dedup();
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
        // The compound's own acceleration, read BEFORE any junction pass
        // stores this tick's velocity in `prev_motion`: `g − a` needs last
        // tick's velocity, not the one the pricing passes are about to save.
        let s0 = &self.world.bodies[idx].structure;
        let (vel0, _spin0) = (s0.velocity[0], s0.angular_velocity[0]);
        let (prev_vel0, _) = self
            .solids
            .prev_motion
            .get(&root)
            .copied()
            .unwrap_or((vel0, vel0));
        let accel0 = (vel0 - prev_vel0) / DT;
        // Rooted compounds' piece bonds are priced here by the tick's
        // junction pass; every other loose or clamped root by the per-step
        // loose pass (base behaviour for untouched anchored builds) — one
        // owner per bond per step, never both, so nothing commits twice.
        if self.is_rooted_root(root) {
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
        let accel = accel0;
        let gravity = self
            .world
            .planet
            .as_ref()
            .map_or(DVec3::ZERO, |p| p.acceleration(origin));
        // Net load the fibres carry: gravity less the compound's own
        // acceleration (`g − a`; at rest the weight, in free fall nothing).
        let mut net_world = gravity - accel;
        // An anchored rooted compound held by its support carries an applied
        // load through its fibres although the support's reaction cancels the
        // acceleration: the load rides the station pricing as its mass share.
        {
            if let Some(idxr) = self.index(root) {
                let sr = &self.world.bodies[idxr].structure;
                if sr.is_anchored() {
                    let applied: DVec3 = sr.load.iter().copied().sum();
                    let total = sr.total_mass();
                    if total > 0.0 {
                        net_world += applied / total;
                    }
                }
            }
        }
        let g_root = turn.conjugate() * net_world;
        if g_root.length_squared() <= 1e-24 {
            return;
        }
        // The masses the load sums over, in the root frame, once: the root
        // piece's cells above the station are read per station below.
        let pieces = super::solids::compound_pieces(&self.solids, root);
        let mut branch_loads: Vec<(EntityId, f64, DVec3, f64, DVec3)> = Vec::new();
        let mut bond_drags: Vec<(f64, DVec3, DVec3)> = Vec::new();
        for bond in self.solids.bonds.iter().filter(|b| b.stem == root) {
            let Some((_, pos, rel)) = pieces.iter().find(|(pid, _, _)| *pid == bond.branch) else {
                continue;
            };
            let (m, cen, _) = match self.solids.bodies.get(&bond.branch) {
                Some(p) => p.mass_properties(),
                None => continue,
            };
            let centre = *pos + *rel * cen;
            branch_loads.push((
                bond.branch,
                m,
                centre,
                bond.foliage_kg,
                bond.stem_local,
            ));
            // Wind takes hold of what rides the bond at the branch piece's
            // centre (ADR-0071 D3: per branch bond F = ½·ρ·drag_area·|v|·v at
            // the branch centre); the bond's anchor gates which stations see it.
            bond_drags.push((bond.drag_area, centre, bond.stem_local));
        }
        let scale = g_root.length() / creeer_sim::solid::GRAVITY_M_S2;
        let g_unit = g_root.normalize();
        let axial = -g_unit.dot(axis);
        if axial <= 1e-9 {
            return;
        }
        let cells = solid.cells().to_vec();
        let density = solid.density;
        // Wind in the root piece's frame (the frame the stations price in): the
        // world's sky wind turned by the root pose, as contact_standing turns it
        // for the standing path's own load_at call.
        let wind_world = self
            .surroundings
            .sky
            .as_ref()
            .map_or(DVec3::ZERO, |s| s.wind);
        let wind_local = turn.conjugate() * wind_world;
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
                let drags: Vec<creeer_sim::solid::DragPoint> = bond_drags
                    .iter()
                    .filter(|(_, _, anchor)| anchor.dot(axis) > s)
                    .filter(|(area, _, _)| *area > 0.0)
                    .map(|(area, centre, _)| creeer_sim::solid::DragPoint {
                        area_m2: *area,
                        centre: *centre,
                    })
                    .collect();
                let (weight_n, load_at) = creeer_sim::solid::compound_load(
                    &masses,
                    &carried,
                    &drags,
                    station,
                    axis,
                    wind_local,
                );
                (weight_n * axial, load_at)
            });
        if severances.is_empty() {
            return;
        }
        self.commit_severance_set(root, solid, severances);
    }
}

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

/// The structural tick's own bookkeeping (ADR-0071 D3 dirty gating).
#[derive(Debug, Default)]
pub(super) struct StructuralTickState {
    /// Compound roots dirty since their last pricing.
    pub(super) dirty_set: std::collections::BTreeSet<EntityId>,
    /// The world wind the last structural tick priced with (m/s, world frame):
    /// steady wind re-marks nothing (the wind dirty gate, ADR-0071 D3).
    pub(super) last_wind: DVec3,
}
