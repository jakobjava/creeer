//! Printing a draft pattern as a paper sheet (research §3.3, §4 step 5):
//! the pad hand action that makes the sheet ordinary matter in the world.

use super::*;
use creeer_building::paper_sheet::paper_sheet;
use creeer_building::radial_pattern::{PartKind, RadialPattern};
use creeer_net::message::PatternPrint;
use creeer_sim::solid::{MARK_LINE, MARK_PRICK, SolidBase};

impl ServerWorld {
    /// Prints a draft pattern as a paper sheet in the world (the pad's
    /// hand action, research §3.3): the pattern validates as a sheet
    /// ([`paper_sheet`]), and the sheet comes into the world a solid of
    /// the printed-sheet catalogue matter at its pack density — its mass the datum
    /// (density × blank volume), conserved whole thereafter — with the
    /// contour laid as marks on its top face and the centre pricked, so
    /// the player aligns the lay by the printed line itself.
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
