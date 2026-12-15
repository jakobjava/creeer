//! Mark-only contacts (research `g3-drafting-jig` §3.3): a marker
//! point's contact on a face lays a mark and removes nothing —
//! `apply_contact` is not called, no volume moves and no cut energy is
//! charged, so a scribe press leaves the mass ledger exact. Cadences:
//! the discrete Strike swing, and a held-Use drag whose fresh session
//! (`fresh`) lays a dot instead of joining the previous stroke's end.

use super::*;
use creeer_sim::solid::{MARK_PRICK, SolidBody, SolidHit};

impl ServerWorld {
    /// Lays the mark of a marker point's contact (locked style `style`)
    /// at `hit` on piece `piece_id`'s solid, commits it whole (the spec
    /// replication carries marks), and returns the volume removed (0.0:
    /// a mark contact takes no volume from the workpiece or its law).
    ///
    /// Cadence: today's only held-tool contact is the discrete Strike
    /// swing (Use = one strike command = one blow in `work_entity`), so a
    /// prick press lays a dot, and a line-style press following another
    /// on the same solid joins from the previous point of the same
    /// style — successive presses trace the line a dragged point would,
    /// in steps of the player's re-aiming. Continuous press-drag
    /// (streamed aim while Use is held) is g3-hand-strokes' transport,
    /// built once there for saw/chisel/scribe together; today's
    /// cadence is deliberately not duplicated here.
    pub(in crate::world) fn lay_mark_contact(
        &mut self,
        by: Option<EntityId>,
        piece_id: EntityId,
        mut solid: SolidBody,
        hit: SolidHit,
        style: u8,
        fresh: bool,
    ) -> Option<f64> {
        let point = hit.point;
        let laid = if fresh || style == MARK_PRICK {
            // A prick is a dot per press; joining stepped pricks is the
            // scribe's later work on the wood (research §1.3-1.4).
            solid.lay_mark(point, point, style)
        } else {
            // A line style joins from the previous point of its style on
            // this solid (the last mark's end; a dot's point if the last
            // was a first press), else starts a new dot a successor grows.
            let previous = solid
                .marks
                .iter()
                .rev()
                .find(|m| m.style == style)
                .map(|m| if m.a == m.b { m.a } else { m.b });
            match previous {
                Some(from) if from != point => solid.lay_mark(from, point, style),
                _ => solid.lay_mark(point, point, style),
            }
        };
        if !laid {
            return Some(0.0);
        }
        // Committed whole (no cut message: marks ride the spec, as the
        // whole-shape resync does; revision is untouched by laying).
        self.commit_solid(piece_id, solid, None);
        if let Some(by) = by {
            self.note(
                by,
                if style == MARK_PRICK {
                    "pricked"
                } else {
                    "marked"
                }
                .into(),
            );
        }
        Some(0.0)
    }
}
