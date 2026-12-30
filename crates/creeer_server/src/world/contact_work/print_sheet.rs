//! Printing a draft pattern as a paper sheet (research §3.3, §4 step 5):
//! the pad hand action that makes the sheet ordinary matter in the world.

use super::*;
use creeer_building::paper_sheet::paper_sheet;
use creeer_building::radial_pattern::{PartKind, RadialPattern};
use creeer_math::glam::DMat3;
use creeer_net::message::PatternPrint;
use creeer_sim::solid::{MARK_COAL, MARK_PRICK, SolidBase};

/// The sides a drawn hole's line has.
const HOLE_SIDES: u32 = 32;

impl ServerWorld {
    /// Prints a draft pattern as a paper sheet in the world (the pad's
    /// hand action, research §3.3): the pattern validates as a sheet
    /// ([`paper_sheet`]), and the sheet comes into the world a solid of
    /// the printed-sheet catalogue matter at its pack density — its mass the datum
    /// (density × blank volume), conserved whole thereafter — with the
    /// contour laid as marks on its top face and the centre pricked, so
    /// the player aligns the lay by the printed line itself.
    /// It comes into the hands that drew it (ADR-0148).
    pub(in crate::world) fn print_pattern(
        &mut self,
        by: EntityId,
        print: &PatternPrint,
    ) -> Result<(), String> {
        let densities = self.items.densities.as_ref().ok_or("no materials loaded")?;
        // The sheet's matter is data: the printed-sheet kit row names the
        // material, the packs' row gives its density (LAWS 2 — no
        // material name is picked in code).
        let catalogue = self
            .kit_named("printed sheet")
            .ok_or("no printed-sheet catalogue entry in the packs")?;
        let Item::Piece(sheet_piece, _) = &catalogue else {
            return Err("the printed-sheet catalogue entry is no sheet".into());
        };
        let material = sheet_piece.material.clone();
        let rho = densities
            .of(&material)
            .ok_or_else(|| format!("no material {material} in the packs"))?;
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
            &material,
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
                MARK_COAL,
            );
        }
        // The hole in its middle, as it is drawn.
        let round = |k: u32| {
            let share = f64::from(k % HOLE_SIDES) / f64::from(HOLE_SIDES);
            let (sin, cos) = creeer_math::det::sin_cos(std::f64::consts::TAU * share);
            DVec3::new(cos * print.bore_radius, sin * print.bore_radius, top)
        };
        for k in (0..HOLE_SIDES).filter(|_| print.bore_radius > 0.0) {
            solid.lay_mark(round(k), round(k + 1), MARK_COAL);
        }
        // Into empty hands; else it is laid where they point.
        let free = self.carried(by).is_none();
        let at = if free { self.hands_point(by) } else { print.at };
        let up = creeer_sim::character::plumb(&self.world, at);
        // Lying square to who drew it, its top away from them.
        let away = (self.index(by)).map_or(DVec3::X, |i| {
            self.world.bodies[i].structure.orientation[0] * DVec3::Z
        });
        let away = away
            .reject_from(up)
            .normalize_or(up.any_orthonormal_vector());
        let turn = DQuat::from_mat3(&DMat3::from_cols(away.cross(up), away, up));
        let pos = at + up * top;
        let body = super::super::solids::body_for_solid(&solid, pos, turn, Some(densities))
            .ok_or("the sheet cannot lie in the world")?;
        // (Into the hands it comes where they are. Lifted clear of what it touched it came up over the
        // head of who drew it, and their arm with it; filmed 2026-12-30.)
        let id = self.add_unlifted(body);
        self.solids.bodies.insert(id, solid);
        let held = free && self.hold_just_made(by, id).is_ok();
        if !held {
            self.index(id).into_iter().for_each(|i| self.lift_clear(i));
        }
        // (Who cannot hold it now, fallen, lets it lie.)
        if free && !held {
            self.note(by, "the drawing fell: your hands could not take it".into());
        }
        Ok(())
    }
}
