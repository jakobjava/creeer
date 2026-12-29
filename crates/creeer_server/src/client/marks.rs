//! Lines newly drawn on a solid the client has (ADR-0134).

use super::Connection;
use creeer_math::codec::{Reader, Writer};
use creeer_net::entity::{EntityId, Kind};
use creeer_net::message::{Command, Marks};
use creeer_sim::solid::Mark;

impl Connection {
    /// The solid's marks as told: those from the first new one on. Where what it has does not
    /// go before them, it is asked for whole.
    pub(super) fn solid_marks(&mut self, told: &Marks) {
        let id = told.entity;
        let Some(solid) = self.solids.get_mut(&id) else {
            return;
        };
        let from = usize::from(told.from);
        let new = Reader::new(&told.marks).get::<Vec<Mark>>().ok();
        let Some(new) =
            new.filter(|_| solid.revision == told.revision && from <= solid.marks.len())
        else {
            let root = self.solid_root(id).unwrap_or(id);
            self.command(Command::WantSolid(root));
            return;
        };
        solid.marks.truncate(from);
        solid.marks.extend(new);
        let mut w = Writer::new();
        w.put(&solid.spec());
        let spec = w.finish();
        let root = self.solid_root(id).unwrap_or(id);
        self.bump_poses();
        if let Some(Kind::Solid(sol)) = self.kinds.get_mut(&root) {
            if root == id {
                sol.spec = spec;
            } else if let Some(piece) = sol.pieces.iter_mut().find(|p| p.id == id.0) {
                piece.spec = spec;
            }
        }
    }

    /// Whether solid `id` is a piece of the body `root`.
    pub(super) fn is_piece(&self, id: EntityId, root: EntityId) -> bool {
        self.solid_root(id) == Some(root)
    }

    /// The body that solid `id` is, or is a piece of.
    fn solid_root(&self, id: EntityId) -> Option<EntityId> {
        if self.kinds.contains_key(&id) {
            return Some(id);
        }
        let has =
            |kind: &Kind| matches!(kind, Kind::Solid(s) if s.pieces.iter().any(|p| p.id == id.0));
        (self.kinds.iter()).find_map(|(root, kind)| has(kind).then_some(*root))
    }
}
