//! White-paper rendering & live radial-symmetry preview for `DraftTool::Carve` (G3.1 Stage 2).

use super::DraftPad;
use super::draw::{GRAPHITE, INK, RED_PENCIL, draw_guide, ink_line, sheet_to_screen};
use creeer_math::det;
use creeer_ui::egui::{self, Align2, Color32, FontId, Rect, Stroke, Vec2};

const PATTERN_WASH: Color32 = Color32::from_rgba_premultiplied(238, 242, 248, 175);

/// Draws faint compass circles, `N`-fold radial divider lines, the mirrored ink part silhouette,
/// and the live mirrored hover preview on the white paper.
pub(super) fn draw_radial_sheet(
    pad: &DraftPad,
    painter: &egui::Painter,
    rect: Rect,
    hover_pt: Option<[f64; 2]>,
) {
    // Always drawable: the sheet's own pattern, or the pad-local starter
    // while the sheet has none yet (item 1: the pen is never dead).
    let pat = pad.effective_pattern();
    let origin = sheet_to_screen(rect, pad.pan, pad.zoom, [0.0, 0.0]);
    #[allow(clippy::cast_possible_truncation)]
    let bore_px = (pat.bore_radius * pad.zoom) as f32;

    // Pencil layout guides derived from the pattern (bore/pitch/root/tip
    // circles, division spokes, chord-step tick crosses), in graphite.
    for guide in pat.layout_guides() {
        draw_guide(painter, rect, pad.pan, pad.zoom, &guide, false);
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
        // A contour that crosses itself is warned in red pencil on paper;
        // nothing may be transferred from it (step-2 validation).
        let simple = pat.contour_is_simple();
        let ink = Stroke::new(1.7, if simple { INK } else { RED_PENCIL });
        for i in 0..screen_pts.len() {
            let a = screen_pts[i];
            let b = screen_pts[(i + 1) % screen_pts.len()];
            ink_line(painter, a, b, ink, 1.5, (i as u64).wrapping_mul(37) + 9);
        }
        if !simple {
            painter.text(
                origin + Vec2::new(10.0, -bore_px - 22.0),
                Align2::LEFT_BOTTOM,
                "outline crosses itself — fix the sector points",
                FontId::proportional(11.0),
                RED_PENCIL,
            );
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
