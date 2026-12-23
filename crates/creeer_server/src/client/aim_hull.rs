//! A hull as the aim's cache keeps it, for what else is cast against it (the drawn feet).

use super::{AimCached, reach_of, shape};
use crate::client::Connection;
use creeer_math::glam::DVec3;
use creeer_net::entity::{EntityId, Kind};
use creeer_physics::world::shape::Shape;
use std::sync::PoisonError;
use std::sync::atomic::Ordering;

impl Connection {
    /// Body `id`'s shape (at `at`), built once while it is what it is, if any character stands
    /// within `near` of its reach.
    pub fn hull_near(&self, id: EntityId, at: DVec3, near: f64) -> Option<Shape> {
        let kind = self.kinds.get(&id)?;
        let reach = reach_of(kind);
        let poses = self.poses_shared();
        let someone = (self.kinds.iter())
            .filter(|(_, k)| matches!(k, Kind::Character { .. }))
            .filter_map(|(c, _)| poses.get(c))
            .any(|p| (p.position - at).length() < reach + near);
        if !someone {
            return None;
        }
        let mut shapes = (self.aim_shapes.0.lock()).unwrap_or_else(PoisonError::into_inner);
        let entry = shapes.entry(id).or_insert_with(|| AimCached {
            reach,
            spec_key: (0, 0),
            shape: None,
            solid: None,
        });
        entry
            .shape
            .get_or_insert_with(|| {
                self.aim_shapes.1.fetch_add(1, Ordering::Relaxed);
                shape(kind)
            })
            .clone()
    }
}
