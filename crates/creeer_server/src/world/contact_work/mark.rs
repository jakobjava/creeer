//! Mark-only contacts (research `g3-drafting-jig` §3.3): a marker
//! point's contact on a face lays a mark and removes nothing —
//! `apply_contact` is not called, no volume moves and no cut energy is
//! charged, so a scribe press leaves the mass ledger exact. The cadence
//! today is the discrete Strike swing (below); g3-hand-strokes'
//! streamed aim will feed `lay_mark` unchanged.

use super::*;
use creeer_building::paper_sheet::paper_sheet;
use creeer_building::radial_pattern::{PartKind, RadialPattern};
use creeer_net::message::PatternPrint;
use creeer_sim::solid::{MARK_LINE, MARK_PRICK, SolidBase, SolidBody, SolidHit};

impl ServerWorld {
    /// Lays the mark of a marker point's contact (locked style `style`)
    /// at `hit` on piece `piece_id`'s solid, commits it whole (the spec
    /// replication carries marks), and returns the volume removed (0.0:
    /// a mark contact takes no volume from the workpiece or its law).
    ///
    /// Cadence: today's only held-tool contact is the discrete Strike
    /// swing (Use = one strike command = one blow in `work_body`), so a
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
    ) -> Option<f64> {
        let point = hit.point;
        let laid = if style == MARK_PRICK {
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

/// The fibre a printed sheet is made of: spruce bast, the pack's sheet
/// fibre (the kit's bast strip and making's binding strips are the same
/// matter; the packs carry no paper id). Its density sizes the sheet.
const SHEET_FIBRE: &str = "spruce_bast";
/// The thickest sheet (m) a prick press passes through to the matter
/// under it: paper and bast sheet (1–1.5 mm) yes, a board no — geometry,
/// never a material or item identity (LAWS 7).
const SHEET_MAX_THICKNESS_M: f64 = 0.003;
/// How far past a sheet's face a prick press reaches for the matter
/// under it (m): the sheet's own thickness plus a laid gap. An awl's
/// exposed point is centimetres long in life; 12 mm past the face is
/// the generous end, and past the slab's surface the raycast stops.
const PRICK_REACH_M: f64 = 0.012;
/// How close a two-legged tool's placement must land to an existing
/// prick to read as its needle in that prick (m): the prick is ~1 mm
/// across and a placed point lands within a fraction of it on a flat
/// face; 4 mm also covers a player aiming at the mark by eye.
const SET_TOL_M: f64 = 0.004;

impl ServerWorld {
    /// The mark contact of a marker press (research §4 step 5): a prick
    /// press first asks whether it is a two-legged tool placing a needle
    /// in an existing prick (setting its opening), then whether it
    /// pricks through a thin sheet to the solid under it; everything
    /// else is the plain mark of [`Self::lay_mark_contact`], unchanged.
    pub(in crate::world) fn mark_contact(
        &mut self,
        by: Option<EntityId>,
        piece_id: EntityId,
        solid: SolidBody,
        hit: SolidHit,
        style: u8,
        pose: (DVec3, DQuat),
        way: DVec3,
    ) -> Option<f64> {
        if style == MARK_PRICK {
            if self
                .divider_placement(by, piece_id, &solid, hit, pose)
                .is_some()
            {
                return Some(0.0);
            }
            if is_thin_sheet(&solid) {
                return self.prick_through(by, piece_id, hit, pose, way);
            }
        }
        self.lay_mark_contact(by, piece_id, solid, hit, style)
    }

    /// A two-legged tool's setting placement: the held thing has exactly
    /// two marking points (geometry, LAWS 7) and this press lands within
    /// [`SET_TOL_M`] of an existing prick on the struck solid. The first
    /// such placement records its datum (no mark laid — the needle is in
    /// the hole); the second sets the legs' opening to the datum
    /// distance, rewriting the held assembly's leg turns (the grip
    /// closing on the spread). Returns `Some(())` when the press was a
    /// setting placement and laid nothing; a press landing on fresh
    /// matter clears any pending datum and falls through to stepping.
    fn divider_placement(
        &mut self,
        by: Option<EntityId>,
        piece_id: EntityId,
        solid: &SolidBody,
        hit: SolidHit,
        pose: (DVec3, DQuat),
    ) -> Option<()> {
        let by = by?;
        let held = self.carried(by)?;
        let is_pair = matches!(
            self.items.bodies.get(&held),
            Some(Item::Made(made)) if made.marking_tips().is_some()
        );
        if !is_pair {
            return None;
        }
        let near_prick = solid
            .marks
            .iter()
            .filter(|m| m.style == MARK_PRICK)
            .any(|m| {
                (m.a - hit.point).length() <= SET_TOL_M || (m.b - hit.point).length() <= SET_TOL_M
            });
        if !near_prick {
            self.solids.divider_aims.remove(&by);
            return None;
        }
        // Datums are body-local: a body nudged between placements carries
        // its prick with it, so the opening is read in the world now.
        let first = self
            .solids
            .divider_aims
            .get(&by)
            .filter(|(h, _, _)| *h == held)
            .map(|(_, b, p)| (*b, *p));
        match first {
            None => {
                self.solids
                    .divider_aims
                    .insert(by, (held, piece_id, hit.point));
                self.note(by, "one leg in the prick".into());
            }
            Some((body, local)) => {
                self.solids.divider_aims.remove(&by);
                let Some((fpos, fturn)) = self.piece_world_pose(body) else {
                    return Some(());
                };
                let first_w = fpos + fturn * local;
                let opening = (pose.0 + pose.1 * hit.point - first_w).length();
                let set = match self.items.bodies.get_mut(&held) {
                    Some(Item::Made(made)) => made.set_marking_opening(opening),
                    _ => false,
                };
                if set {
                    self.note(by, "the legs are set".into());
                }
            }
        }
        Some(())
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
        let ids: Vec<EntityId> = self.solids.bodies.keys().copied().collect();
        let mut best: Option<(f64, EntityId, SolidBody, SolidHit)> = None;
        for id in ids {
            if id == piece_id {
                continue;
            }
            let (Some(sol), Some((ppos, pturn))) = (
                self.solids.bodies.get(&id).cloned(),
                self.piece_world_pose(id),
            ) else {
                continue;
            };
            let inv = pturn.conjugate();
            let o_local = inv * (origin_w - ppos);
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
            Some((_, id, solid, h)) => self.lay_mark_contact(by, id, solid, h, MARK_PRICK),
            None => Some(0.0),
        }
    }

    /// Prints a draft pattern as a paper sheet in the world (the pad's
    /// hand action, research §3.3): the pattern validates as a sheet
    /// ([`paper_sheet`]), and the sheet comes into the world a solid of
    /// bast fibre at the pack density — its mass the datum
    /// (density × blank volume), conserved whole thereafter — with the
    /// contour laid as marks on its top face and the centre pricked, so
    /// the player aligns the lay by the printed line itself.
    pub(in crate::world) fn print_pattern(
        &mut self,
        by: EntityId,
        print: &PatternPrint,
    ) -> Result<(), String> {
        let densities = self.items.densities.as_ref().ok_or("no materials loaded")?;
        let rho = densities
            .of(SHEET_FIBRE)
            .ok_or_else(|| format!("no sheet fibre ({SHEET_FIBRE}) in the packs"))?;
        let kind = match print.kind {
            0 => PartKind::Gear,
            1 => PartKind::Cam,
            2 => PartKind::Wheel,
            k => return Err(format!("no pattern kind {k}")),
        };
        let pattern = RadialPattern {
            name: print.name.clone(),
            kind,
            symmetry: print.symmetry,
            pitch_radius: print.pitch_radius,
            bore_radius: print.bore_radius,
            thickness: print.thickness,
            sector_points: print.points.clone(),
        };
        let sheet = paper_sheet(&pattern)?;
        let mut solid = SolidBody::from_base(
            SolidBase::Box {
                half: sheet.half,
                surface: FaceSurface::CutWood,
            },
            SHEET_FIBRE,
            rho,
            None,
        );
        let top = sheet.half.z;
        solid.lay_mark(
            DVec3::new(0.0, 0.0, top),
            DVec3::new(0.0, 0.0, top),
            MARK_PRICK,
        );
        let n = sheet.contour.len();
        for i in 0..n {
            let a = sheet.contour[i];
            let b = sheet.contour[(i + 1) % n];
            solid.lay_mark(
                DVec3::new(a[0], a[1], top),
                DVec3::new(b[0], b[1], top),
                MARK_LINE,
            );
        }
        let up = creeer_sim::character::plumb(&self.world, print.at);
        let turn = DQuat::from_rotation_arc(DVec3::Z, up);
        let pos = print.at + up * top;
        let body = super::super::solids::body_for_solid(&solid, pos, turn, Some(densities))
            .ok_or("the sheet cannot lie in the world")?;
        let id = self.add_body(body, None);
        self.solids.bodies.insert(id, solid);
        self.note(by, "a sheet printed from the drawing".into());
        Ok(())
    }
}

/// Whether `solid` is a sheet a prick passes through: its thinnest
/// extent is at most [`SHEET_MAX_THICKNESS_M`] — pure geometry.
fn is_thin_sheet(solid: &SolidBody) -> bool {
    solid
        .bounds()
        .is_some_and(|(lo, hi)| (hi - lo).min_element() <= SHEET_MAX_THICKNESS_M)
}
