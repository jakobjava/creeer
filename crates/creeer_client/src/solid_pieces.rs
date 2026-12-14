//! Emitting compound pieces (split from `solid_view.rs` for the 400-line
//! rule): a compound solid's root piece at the entity pose and each of its
//! pieces at the entity pose composed with the piece's local pose.

use crate::solid_view::*;
use creeer_math::Frame64;
use creeer_net::entity::{EntityId, Kind};
use creeer_render::{MeshArena, Scene};
use creeer_server::client::Connection;

impl SolidView {
    /// Emits GPU instances for all replicated `Kind::Solid` entities: a
    /// compound's root piece at the entity pose and each of its pieces at
    /// the entity pose composed with the piece's local pose.
    pub fn emit_entities(&mut self, conn: &Connection, arena: &mut MeshArena, scene: &mut Scene) {
        let poses = conn.poses();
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
                pose.position,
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
            if let Some(cached) = self.entities.remove(&key) {
                free_cached(arena, &cached);
            }
        }
    }

    /// Emits one piece's meshes at its world pose, (re)building its cache
    /// entry only when its spec bytes changed.
    #[allow(clippy::too_many_arguments)]
    fn emit_piece(
        &mut self,
        key: (EntityId, u32),
        paint_id: EntityId,
        spec: &[u8],
        matter_colour: Option<[u8; 3]>,
        position: creeer_math::glam::DVec3,
        orientation: creeer_math::glam::DQuat,
        arena: &mut MeshArena,
        scene: &mut Scene,
        live: &mut Vec<(EntityId, u32)>,
    ) {
        live.push(key);
        let h = fnv64(spec);
        // Rebuild only on a spec change: a solid's paint (its species, tokens) never
        // changes under the same spec bytes, and the palette loads once.
        let stale = self.entities.get(&key).is_none_or(|c| c.hash != h);
        if stale && let Some(solid) = decode_solid(spec) {
            let paint = entity_paint(paint_id, &solid, matter_colour);
            let old = self.entities.get(&key);
            let cached = build_cached(solid, paint, h, arena, old);
            self.entities.insert(key, cached);
        }
        let Some(cached) = self.entities.get(&key) else {
            return;
        };
        let frame = Frame64::new(position, orientation * cached.to_mesh);
        emit_paint(cached, frame, scene);
    }
}
