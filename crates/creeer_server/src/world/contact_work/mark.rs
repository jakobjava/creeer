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

/// The thickest sheet (m) a prick press passes through to the matter
/// under it: paper and bast sheet (1–1.5 mm) yes, a board no — geometry,
/// never a material or item identity (LAWS 7).
const SHEET_MAX_THICKNESS_M: f64 = 0.003;
/// The narrowest broad face (m) that still reads as a sheet rather than
/// a rod or wire: a hand's-breadth panel (20 mm) at least — a 2 mm rod
/// casts no prick through, however thin.
const SHEET_MIN_BREADTH_M: f64 = 0.02;
/// How far past a sheet's face a prick press reaches for the matter
/// under it (m): the sheet's own thickness plus a laid gap. An awl's
/// exposed point is centimetres long in life; 12 mm past the face is
/// the generous end, and past the slab's surface the raycast stops.
const PRICK_REACH_M: f64 = 0.012;
/// How close a two-point tool's placement must land to an existing
/// prick to read as its needle in that prick (m): the prick is ~1 mm
/// across and a placed point lands within a fraction of it on a flat
/// face; 4 mm also covers a player aiming at the mark by eye.
const SET_TOL_M: f64 = 0.004;
/// How exactly a stepping press's point must stand at the legs' set
/// separation from a seated prick (m): the legs' separation is exact
/// geometry (set from stored datums, item 2) and a placed point lands
/// within a few hundredths of a millimetre of its aim on a flat face
/// (stored datum pricks read back exact to ~0.05 mm in the tests), so
/// 0.4 mm covers placement error with margin — and stays under the
/// sub-millimetre corrections a closure pass makes (0.64 mm a step in
/// the test), which is what tells setting datums (a pair standing
/// ~their new separation apart) from a seated step. A correction
/// smaller than this tolerance is indistinguishable from the legs
/// already standing there, and stepping simply continues at the
/// current opening.
const STEP_TOL_M: f64 = 0.0004;

impl ServerWorld {
    /// The mark contact of a marker press (research §4 step 5): a prick
    /// press on a pricked, non-sheet face with a two-point tool in hand
    /// is that tool's placement or step ([`Self::pair_press`]); a prick
    /// press on a sheet pricks through to the solid under it; everything
    /// else is the plain mark of [`Self::lay_mark_contact`], unchanged.
    pub(in crate::world) fn mark_contact(
        &mut self,
        by: Option<EntityId>,
        piece_id: EntityId,
        (solid, hit, style): (SolidBody, SolidHit, u8),
        pose: (DVec3, DQuat),
        way: DVec3,
    ) -> Option<f64> {
        if style == MARK_PRICK {
            if !is_sheet(&solid) && self.pair_press(by, piece_id, &solid, hit, pose) {
                return Some(0.0);
            }
            if is_sheet(&solid) {
                return self.prick_through(by, piece_id, hit, pose, way);
            }
        }
        self.lay_mark_contact(by, piece_id, solid, hit, style, false)
    }

    /// A two-point tool's press on a face that already carries pricks
    /// (the held thing has exactly two marking points — geometry,
    /// LAWS 7; the face is not a sheet, so this is direct layout).
    /// Returns whether the press was handled here (laid or refused);
    /// `false` falls through to the ordinary mark paths (a virgin face
    /// takes a plain prick from any point, legs open or closed).
    ///
    /// Hand logic, from what the legs actually do:
    /// - **Setting**: a needle placed in an existing prick (within
    ///   [`SET_TOL_M`] of the *stored* prick point — the datum is the
    ///   stored mark, never the aim). Two consecutive such placements
    ///   set the opening to the stored datums' distance (read in the
    ///   world at the second placement, so a nudged body carries its
    ///   datum): the first records the datum, the second closes the
    ///   grip on the spread — the held assembly is swapped whole
    ///   (`swap_held`, the existing held-change path), so clients are
    ///   told the new look and the body's hull is rebuilt to match.
    /// - **Stepping**: a press lays only with the other leg seated —
    ///   some stored prick stands at the legs' current separation
    ///   (±[`STEP_TOL_M`]) from this press's point. That is distance
    ///   transfer modelled, and it is also what tells a corrected
    ///   re-step (aim near an old prick, the previous corrected prick
    ///   one separation away) from a setting placement (no prick one
    ///   separation away): the correction loop plays on one slab.
    ///   A press matching no seated prick lays nothing.
    fn pair_press(
        &mut self,
        by: Option<EntityId>,
        piece_id: EntityId,
        solid: &SolidBody,
        hit: SolidHit,
        pose: (DVec3, DQuat),
    ) -> bool {
        let Some(by) = by else {
            return false;
        };
        let Some(held) = self.carried(by) else {
            return false;
        };
        let Some(tips) = self.items.bodies.get(&held).and_then(|item| match item {
            Item::Made(made) => made.marking_tips(),
            _ => None,
        }) else {
            return false;
        };
        let separation = (tips[0] - tips[1]).length();
        let pricks: Vec<DVec3> = solid
            .marks
            .iter()
            .filter(|m| m.style == MARK_PRICK)
            .map(|m| m.a)
            .collect();
        if pricks.is_empty() {
            return false;
        }
        let near = pricks
            .iter()
            .copied()
            .filter(|q| (*q - hit.point).length() <= SET_TOL_M)
            .min_by(|a, b| {
                (hit.point - *a)
                    .length()
                    .total_cmp(&(hit.point - *b).length())
            });
        let seated = |exclude: Option<DVec3>| {
            pricks.iter().any(|q| {
                Some(*q) != exclude && ((hit.point - *q).length() - separation).abs() <= STEP_TOL_M
            })
        };
        if let Some(datum) = near {
            let pending = self
                .solids
                .pair_datums
                .get(&by)
                .filter(|(h, _, _)| *h == held)
                .map(|(_, b, p)| (*b, *p));
            if let Some((body, first_local)) = pending {
                self.solids.pair_datums.remove(&by);
                let Some((fpos, fturn)) = self.piece_world_pose(body) else {
                    return true;
                };
                let opening = (pose.0 + pose.1 * datum - (fpos + fturn * first_local)).length();
                let swapped = self
                    .items
                    .bodies
                    .get(&held)
                    .cloned()
                    .and_then(|item| match item {
                        Item::Made(mut made) => made
                            .set_marking_opening(opening)
                            .then_some(Item::Made(made)),
                        _ => None,
                    })
                    .is_some_and(|item| self.swap_held(by, item).is_ok());
                if swapped {
                    self.note(by, "the legs are set".into());
                }
                return true;
            }
            if seated(Some(datum)) {
                self.lay_mark_contact(Some(by), piece_id, solid.clone(), hit, MARK_PRICK, false);
                return true;
            }
            self.solids.pair_datums.insert(by, (held, piece_id, datum));
            self.note(by, "one leg in the prick".into());
            return true;
        }
        // A fresh point: stepping stands or falls on a seated other leg.
        let pending_held = self
            .solids
            .pair_datums
            .get(&by)
            .is_some_and(|(h, _, _)| *h == held);
        if pending_held {
            self.solids.pair_datums.remove(&by);
        }
        if seated(None) {
            self.lay_mark_contact(Some(by), piece_id, solid.clone(), hit, MARK_PRICK, false);
        }
        true
    }

    /// Pricking through a laid thin sheet (research §1.4): the point is
    /// cast on past the sheet's face along the blow's way; the first
    /// solid it meets within [`PRICK_REACH_M`] takes the prick (through
    /// `lay_mark_contact`, unchanged) and the sheet itself is untouched.
    /// Over air — paper overhanging the slab's edge — nothing is marked
    /// anywhere, and through the under-solid is impossible: the cast
    /// stops at its face.
    fn prick_through(
        &mut self,
        by: Option<EntityId>,
        piece_id: EntityId,
        hit: SolidHit,
        pose: (DVec3, DQuat),
        way: DVec3,
    ) -> Option<f64> {
        let dir = way.normalize_or(DVec3::NEG_Z);
        let origin_w = pose.0 + pose.1 * hit.point;
        // Bounds first, borrowed: only solids the point could reach are
        // ever cloned (a press in a forest of solids pays no clone per
        // solid — fix round 1 item 8).
        let mut near_ids: Vec<EntityId> = Vec::new();
        for id in self.solids.bodies.keys().copied().collect::<Vec<_>>() {
            if id == piece_id {
                continue;
            }
            let Some((ppos, pturn)) = self.piece_world_pose(id) else {
                continue;
            };
            let inv = pturn.conjugate();
            let o_local = inv * (origin_w - ppos);
            let Some(sol) = self.solids.bodies.get(&id) else {
                continue;
            };
            let Some((lo, hi)) = sol.bounds() else {
                continue;
            };
            if o_local.x < lo.x - PRICK_REACH_M
                || o_local.x > hi.x + PRICK_REACH_M
                || o_local.y < lo.y - PRICK_REACH_M
                || o_local.y > hi.y + PRICK_REACH_M
                || o_local.z < lo.z - PRICK_REACH_M
                || o_local.z > hi.z + PRICK_REACH_M
            {
                continue;
            }
            near_ids.push(id);
        }
        let mut best: Option<(f64, EntityId, SolidBody, SolidHit)> = None;
        for id in near_ids {
            let (Some(sol), Some((ppos, pturn))) = (
                self.solids.bodies.get(&id).cloned(),
                self.piece_world_pose(id),
            ) else {
                continue;
            };
            let inv = pturn.conjugate();
            let o_local = inv * (origin_w - ppos);
            let d_local = inv * dir;
            let Some(h) = sol.raycast(o_local, d_local, PRICK_REACH_M) else {
                continue;
            };
            if h.normal.dot(d_local) >= 0.0 {
                continue;
            }
            let dist = (h.point - o_local).length();
            if best.as_ref().is_none_or(|(d, _, _, _)| dist < *d) {
                best = Some((dist, id, sol, h));
            }
        }
        match best {
            Some((_, id, solid, h)) => self.lay_mark_contact(by, id, solid, h, MARK_PRICK, false),
            None => Some(0.0),
        }
    }
}

/// Whether `solid` is a sheet a prick passes through: planar geometry —
/// thinnest extent at most [`SHEET_MAX_THICKNESS_M`] with a broad face
/// (middle extent at least [`SHEET_MIN_BREADTH_M`]), so a thin rod or
/// wire is no sheet however thin. Pure geometry (LAWS 7).
fn is_sheet(solid: &SolidBody) -> bool {
    let Some((lo, hi)) = solid.bounds() else {
        return false;
    };
    let e = hi - lo;
    let mut ext = [e.x, e.y, e.z];
    ext.sort_by(|a, b| a.total_cmp(b));
    ext[0] <= SHEET_MAX_THICKNESS_M && ext[1] >= SHEET_MIN_BREADTH_M
}
