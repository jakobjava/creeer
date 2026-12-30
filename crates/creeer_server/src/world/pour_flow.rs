//! The pour flow's world queries: where the stream lands, what cavity is
//! under it, and the spill of molten matter that missed its mould.

use super::pour_cmd::{STREAM_DT_S, inner_dims};
use super::pour_geo::PourStream;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_sim::heat_state::AMBIENT_K;
use creeer_sim::items::casting::alloy_curve;
use creeer_sim::items::pool::LiquidPool;
use creeer_sim::items::{Bulk, Item};

impl ServerWorld {
    /// Where the stream lands: sampled under gravity until a surface is within
    /// a stream's width below it. Returns the landing point and the thing below
    /// (none: bare terrain).
    pub(super) fn stream_landing(
        &self,
        stream: &PourStream,
        up: DVec3,
        g: f64,
        skip: usize,
        source_id: EntityId,
        avatar_i: usize,
    ) -> (DVec3, Option<EntityId>) {
        let mut t = STREAM_DT_S;
        while t < 4.0 {
            let p =
                stream.lip + stream.exit_dir * stream.exit_speed_m_s * t - up * (0.5 * g * t * t);
            if self.cavity_at(p, source_id).is_some() {
                return (p, None);
            }
            let above = p + up * 0.02;
            if let Some(h) = self.world.ray(above, -up, 0.07, Some(skip)) {
                let hit_id = h.body.and_then(|(i, _)| self.ids().get(i).copied());
                let matter = hit_id.is_some_and(|id| {
                    self.items.bodies.contains_key(&id) || self.solids.bodies.contains_key(&id)
                });
                if h.body.is_some_and(|(i, _)| i == avatar_i)
                    || hit_id.is_some_and(|id| {
                        self.avatars().contains(&id) || self.people.contains_key(&id) || (!matter)
                    })
                {
                    t += STREAM_DT_S;
                    continue;
                }
                let thing = h.body.and_then(|(i, _)| self.ids().get(i).copied());
                let phantom = thing.is_some_and(|id| {
                    self.items
                        .bodies
                        .get(&id)
                        .is_some_and(|item| inner_dims(item).is_some())
                });
                if !phantom {
                    return (h.point, thing);
                }
            }
            t += STREAM_DT_S;
        }
        let last =
            stream.lip + stream.outward * stream.exit_speed_m_s * 4.0 - up * (0.5 * g * 16.0);
        (last, None)
    }

    /// Whether the stream's path passes through some hollow piece's cavity
    /// other than the source itself: sampled along the fall.
    pub(super) fn stream_passes_a_cavity(
        &self,
        stream: &PourStream,
        up: DVec3,
        g: f64,
        source_id: EntityId,
    ) -> bool {
        let mut t = STREAM_DT_S;
        while t < 4.0 {
            let p =
                stream.lip + stream.exit_dir * stream.exit_speed_m_s * t - up * (0.5 * g * t * t);
            if self.cavity_at(p, source_id).is_some() {
                return true;
            }
            t += STREAM_DT_S;
        }
        false
    }

    /// The hollow piece whose cavity box contains `at`, other than `source_id`.
    pub(super) fn cavity_at(&self, at: DVec3, source_id: EntityId) -> Option<EntityId> {
        for (id, item) in &self.items.bodies {
            if *id == source_id {
                continue;
            }
            let Some(inner) = inner_dims(item) else {
                continue;
            };
            let Some(i) = self.index(*id) else {
                continue;
            };
            let s = &self.world.bodies[i].structure;
            let local = s.orientation[0].conjugate() * (at - s.position[0]);
            if local.abs().x <= inner.x * 0.5 + 1e-9
                && local.abs().y <= inner.y * 0.5 + 1e-9
                && local.abs().z <= inner.z * 0.5 + 1e-9
            {
                return Some(*id);
            }
        }
        None
    }

    /// A spill of molten matter that missed its mould: it quenches where it
    /// lands, its heat above solidus leaving to what it landed on (or the
    /// ground's dropped share), and it stays as solid metal there.
    pub(super) fn spill_solid(
        &mut self,
        spill: Bulk,
        landing: DVec3,
        thing_below: Option<EntityId>,
        densities: &creeer_sim::items::kit::Densities,
    ) -> Result<(), String> {
        let table = densities.materials();
        let alloys = densities.alloys();
        let pool = LiquidPool::from_bulk(spill);
        let Some(curve) = alloy_curve(&pool, table, alloys) else {
            return Err("the spill has no alloy curve".into());
        };
        let Some((solidus, _)) = curve.melting() else {
            return Err("the spill does not melt".into());
        };
        let mass = pool.mass();
        let spill_density = pool.bulk().bulk_density;
        let h0 = mass * curve.at(pool.temperature_k());
        let hs = mass * curve.at(solidus);
        let quench_j = (h0 - hs).max(0.0);
        let mut quenched = pool;
        let _ = quenched.set_temperature_k(table, solidus);
        // The heat leaves to the thing below when it can hold it.
        if quench_j > 0.0 {
            if let Some(id) = thing_below {
                if let Some(solid) = self.solids.bodies.get_mut(&id) {
                    if let Some(material) = densities.material(&solid.material) {
                        creeer_sim::heat_state::book_surface_joules(solid, material, quench_j);
                    } else {
                        self.heat_live.friction.dropped_j += quench_j;
                    }
                } else {
                    self.heat_live.friction.dropped_j += quench_j;
                }
            } else {
                self.heat_live.friction.dropped_j += quench_j;
            }
        }
        // Birth the solid metal where it landed, resting on the surface.
        let up = character::plumb(&self.world, landing);
        let turn = DQuat::from_rotation_arc(DVec3::Y, up);
        let volume = mass / spill_density.max(1e-9);
        let half = creeer_math::det::cbrt(volume) * 0.5;
        let cell = creeer_sim::solid::shapes::cell_box(
            DVec3::ZERO,
            DVec3::splat(half),
            creeer_sim::solid::FaceSurface::Natural,
        )
        .ok_or("no cell for the spill")?;
        let volume_m3 = 8.0 * half * half * half;
        let alloys_ref = alloys;
        let mut node = creeer_sim::items::casting::CastingNode::new(
            quenched,
            6.0 * volume_m3 / creeer_math::det::cbrt(volume_m3).max(1e-9),
            1.0,
            AMBIENT_K,
            table,
            alloys_ref,
        )
        .ok_or("no casting node for the spill")?;
        let Some((solid, _book)) = node.finish(&[cell], volume_m3, table, alloys_ref) else {
            return Err("the spill will not cast".into());
        };
        let at = landing + up * half;
        let Some(body) = super::solids::body_for_solid(&solid, at, turn, Some(densities)) else {
            return Err("no body for the spill".into());
        };
        let born_id = self.add_unlifted(body);
        self.solids.bodies.insert(born_id, solid);
        Ok(())
    }
}

impl ServerWorld {
    /// The stream as generic data in the note: where from, where to, how much,
    /// how hot — what a client needs to draw the falling stream.
    pub(super) fn note_stream(
        &mut self,
        by: EntityId,
        stream: &PourStream,
        landing: DVec3,
        moved_kg: f64,
        hot_k: f64,
    ) {
        self.items.notes.push((
            by,
            format!(
                "poured molten matter; stream from ({:.3}, {:.3}, {:.3}) to ({:.3}, {:.3}, {:.3}) {:.4} kg at {:.0} K",
                stream.lip.x, stream.lip.y, stream.lip.z,
                landing.x, landing.y, landing.z,
                moved_kg, hot_k
            ),
        ));
    }
}

impl ServerWorld {
    pub(super) fn over_mould(&self, at: DVec3, source_id: EntityId) -> bool {
        for (id, item) in &self.items.bodies {
            if *id == source_id {
                continue;
            }
            let Item::Piece(piece, _) = item else {
                continue;
            };
            let creeer_sim::items::Form::Block { size } = piece.form else {
                continue;
            };
            let Some(i) = self.index(*id) else {
                continue;
            };
            let s = &self.world.bodies[i].structure;
            let local = s.orientation[0].conjugate() * (at - s.position[0]);
            if local.abs().x <= size.x * 0.5 + 1e-9 && local.abs().z <= size.z * 0.5 + 1e-9 {
                return true;
            }
        }
        false
    }
}
