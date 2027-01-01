//! Emitting compound pieces (split from `solid_view.rs` for the 400-line
//! rule): a compound solid's root piece at the entity pose and each of its
//! pieces at the entity pose composed with the piece's local pose.

use crate::solid_view::*;
use creeer_math::Frame64;
use creeer_net::entity::{EntityId, Glow, Kind};
use creeer_render::{MeshArena, Scene};
use creeer_server::client::Connection;

impl SolidView {
    /// Emits GPU instances for all replicated `Kind::Solid` entities: a
    /// compound's root piece at the entity pose and each of its pieces at
    /// the entity pose composed with the piece's local pose.
    pub fn emit_entities(&mut self, conn: &Connection, arena: &mut MeshArena, scene: &mut Scene) {
        // The frame's one shared poses sample: no per-caller clone (m14, ADR-0094).
        let poses = conn.poses_shared();
        let mut live: Vec<(EntityId, u32)> = Vec::new();
        for (&id, kind) in &conn.kinds {
            let Kind::Solid(sol) = kind else {
                continue;
            };
            let Some(pose) = poses.get(&id).copied() else {
                continue;
            };
            self.emit_piece(
                (id, id.0),
                id,
                &sol.spec,
                sol.matter.colour,
                Some(sol.matter.glow),
                pose.position + pose.orientation * sol.local_pos,
                pose.orientation,
                arena,
                scene,
                &mut live,
            );
            for piece in &sol.pieces {
                let ppos = pose.position + pose.orientation * piece.local_pos;
                let pturn = pose.orientation * piece.local_turn;
                self.emit_piece(
                    (id, piece.id),
                    EntityId(piece.id),
                    &piece.spec,
                    sol.matter.colour,
                    None,
                    ppos,
                    pturn,
                    arena,
                    scene,
                    &mut live,
                );
            }
        }
        // Gone solids free their meshes (orphaned ids grew the arena without bound).
        let dead: Vec<(EntityId, u32)> = self
            .entities
            .keys()
            .filter(|key| !live.contains(key))
            .copied()
            .collect();
        for key in dead {
            self.entities_specs.remove(&key);
            if let Some(cached) = self.entities.remove(&key) {
                free_cached(arena, &cached);
            }
        }
    }

    /// Emits one piece's meshes at its world pose, (re)building its cache
    /// entry only when its spec bytes changed. Staleness is byte equality
    /// against the spec bytes cached at rebuild (ADR-0104's entity sequel):
    /// an unchanged solid costs a memcmp, not an FNV fold per frame, so frame
    /// work stays independent of a solid's cut history. How it glows is as
    /// `told`, where that is told apart from its shape (its heat there is as old as that).
    #[allow(clippy::too_many_arguments)]
    fn emit_piece(
        &mut self,
        key: (EntityId, u32),
        paint_id: EntityId,
        spec: &[u8],
        matter_colour: Option<[u8; 3]>,
        told: Option<Option<Glow>>,
        position: creeer_math::glam::DVec3,
        orientation: creeer_math::glam::DQuat,
        arena: &mut MeshArena,
        scene: &mut Scene,
        live: &mut Vec<(EntityId, u32)>,
    ) {
        live.push(key);
        // Staleness by byte equality against the spec cached at rebuild
        // (a memcmp): no FNV fold over the whole spec per frame, so frame
        // work is independent of cut history. A same-length change differs
        // here exactly as a longer one does.
        let stale = self
            .entities_specs
            .get(&key)
            .is_none_or(|s| s.as_slice() != spec);
        if stale && let Some(mut solid) = decode_solid(spec) {
            if told.is_some() {
                solid.heat = creeer_sim::heat_state::SolidHeat::cold();
            }
            let h = fnv64(spec);
            let paint = entity_paint(paint_id, &solid, matter_colour);
            let old = self.entities.get(&key);
            let cached = build_cached(solid, paint, h, arena, old);
            self.entities.insert(key, cached);
            self.entities_specs.insert(key, spec.to_vec());
        }
        let Some(cached) = self.entities.get(&key) else {
            return;
        };
        let frame = Frame64::new(
            position + orientation * cached.to_mesh_offset,
            orientation * cached.to_mesh,
        );
        emit_paint(cached, frame, told.flatten(), scene);
    }
}

#[cfg(test)]
#[path = "solid_pieces_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) static HASH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
