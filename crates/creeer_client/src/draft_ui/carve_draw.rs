//! White-paper rendering & live radial-symmetry preview for `DraftTool::Carve` (G3.1 Stage 2).

use super::DraftPad;
use super::draw::{GRAPHITE, INK, RED_PENCIL, dashed_pencil, ink_line, sheet_to_screen};
use creeer_math::det;
use creeer_ui::egui::{self, Align2, Color32, FontId, Rect, Stroke, Vec2};
use std::f64::consts::TAU;

const PATTERN_WASH: Color32 = Color32::from_rgba_premultiplied(238, 232, 218, 175);
const SECTOR_TINT: Color32 = Color32::from_rgb(206, 210, 216);

/// Draws faint compass circles, `N`-fold radial divider lines, the mirrored ink part silhouette,
/// and the live mirrored hover preview on the white paper.
pub(super) fn draw_carve_sheet(
    pad: &DraftPad,
    painter: &egui::Painter,
    rect: Rect,
    hover_pt: Option<[f64; 2]>,
) {
    let pat = &pad.carve_pattern;
    let origin = sheet_to_screen(rect, pad.pan, pad.zoom, [0.0, 0.0]);
    let r_outer = pat.outer_radius().max(pat.pitch_radius + 0.03);
    #[allow(clippy::cast_possible_truncation)]
    let (bore_px, pitch_px, outer_px) = (
        (pat.bore_radius * pad.zoom) as f32,
        (pat.pitch_radius * pad.zoom) as f32,
        (r_outer * pad.zoom) as f32,
    );

    // Faint compass construction circles (bore, pitch circle, outer tip circle).
    painter.circle_stroke(origin, pitch_px, Stroke::new(0.85, GRAPHITE));
    painter.circle_stroke(origin, outer_px, Stroke::new(0.65, SECTOR_TINT));

    // Faint radial symmetry divider spokes.
    let fold = usize::from(pat.symmetry.max(1));
    if fold > 1 {
        let spoke_r = r_outer * 1.18;
        let spoke_stroke = Stroke::new(0.65, SECTOR_TINT);
        for k in 0..fold {
            #[allow(clippy::cast_precision_loss)]
            let a = TAU * (k as f64) / (fold as f64);
            let (s, c) = det::sin_cos(a);
            let end = sheet_to_screen(rect, pad.pan, pad.zoom, [spoke_r * c, spoke_r * s]);
            dashed_pencil(painter, origin, end, spoke_stroke);
        }
    }

    // Mirrored closed ink silhouette.
    let full = pat.full_contour();
    if full.len() >= 3 {
        let screen_pts: Vec<_> = full
            .iter()
            .map(|&p| sheet_to_screen(rect, pad.pan, pad.zoom, p))
            .collect();
        // Subtle radial fan wash so the drafted wooden gear/cam reads as solid paper shape.
        for i in 0..screen_pts.len() {
            let a = screen_pts[i];
            let b = screen_pts[(i + 1) % screen_pts.len()];
            painter.add(egui::Shape::convex_polygon(
                vec![origin, a, b],
                PATTERN_WASH,
                Stroke::NONE,
            ));
        }
        let ink = Stroke::new(1.7, INK);
        for i in 0..screen_pts.len() {
            let a = screen_pts[i];
            let b = screen_pts[(i + 1) % screen_pts.len()];
            ink_line(painter, a, b, ink, 1.5, (i as u64).wrapping_mul(37) + 9);
        }
    }

    // Central bore hole drawn crisply in ink with centre crosshairs.
    painter.circle_filled(origin, bore_px, super::draw::PAPER_BG);
    painter.circle_stroke(origin, bore_px, Stroke::new(1.4, INK));
    let cross = Stroke::new(0.8, GRAPHITE);
    painter.line_segment(
        [
            origin - Vec2::new(bore_px + 5.0, 0.0),
            origin + Vec2::new(bore_px + 5.0, 0.0),
        ],
        cross,
    );
    painter.line_segment(
        [
            origin - Vec2::new(0.0, bore_px + 5.0),
            origin + Vec2::new(0.0, bore_px + 5.0),
        ],
        cross,
    );

    // Active sector vertices shown as quiet red drafting dots.
    for &p in &pat.sector_points {
        let sp = sheet_to_screen(rect, pad.pan, pad.zoom, p);
        painter.circle_filled(sp, 3.0, RED_PENCIL);
    }

    // Live mirrored preview of the cursor point across all `N` radial sectors.
    if let Some(pt) = hover_pt {
        let r = det::hypot(pt[0], pt[1]);
        if r >= pat.bore_radius * 1.12 && r <= 0.55 {
            let mut preview = pat.clone();
            preview.add_radial_point(pt);
            let pfull = preview.full_contour();
            if pfull.len() >= 3 {
                let ps: Vec<_> = pfull
                    .iter()
                    .map(|&p| sheet_to_screen(rect, pad.pan, pad.zoom, p))
                    .collect();
                let red = Stroke::new(1.0, RED_PENCIL);
                for i in 0..ps.len() {
                    painter.line_segment([ps[i], ps[(i + 1) % ps.len()]], red);
                }
            }
            let sp = sheet_to_screen(rect, pad.pan, pad.zoom, pt);
            painter.text(
                sp + Vec2::new(10.0, -10.0),
                Align2::LEFT_BOTTOM,
                format!("r {:.1} cm · {}×", r * 100.0, pat.symmetry),
                FontId::proportional(11.0),
                RED_PENCIL,
            );
        }
    }
}
