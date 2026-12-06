//! White-paper 2D drafting canvas with title block and red-pencil live dimensions (G3.0,
//! ADR-0044).

use super::draw::{
    GRAPHITE, INK, PAPER_BG, PAPER_EDGE, RED_PENCIL, dashed_pencil, draw_cross_refs,
    draw_dimension, draw_grid, draw_guide, draw_member, ink_line, screen_to_sheet, sheet_to_screen,
};
use super::tools::{DraftTool, PRESETS, SnapKind, dist, hit_guide, hit_member, snap_point};
use super::{DraftPad, Selection};
use creeer_building::draft::{Guide, PlannedMember};
use creeer_ui::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};

/// Draws the white paper sheet, ruled margin, title block, and interaction.
pub(super) fn draw_canvas(pad: &mut DraftPad, ui: &mut egui::Ui) {
    let available = ui.available_size();
    let size = Vec2::new(available.x.max(400.0), available.y.max(300.0));
    let (paper, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let sheet_painter = ui.painter_at(paper);

    sheet_painter.rect_filled(paper, 1.0, PAPER_BG);
    sheet_painter.rect_stroke(
        paper,
        1.0,
        Stroke::new(1.0, PAPER_EDGE),
        egui::StrokeKind::Inside,
    );

    // Inner ruled sheet border (classic drafting margin).
    let inner = paper.shrink(8.0);
    let painter = ui.painter_at(inner);
    sheet_painter.rect_stroke(
        inner,
        0.0,
        Stroke::new(1.1, Color32::from_rgb(95, 102, 110)),
        egui::StrokeKind::Inside,
    );

    if response.dragged_by(egui::PointerButton::Middle)
        || response.dragged_by(egui::PointerButton::Secondary)
    {
        let delta = response.drag_delta();
        pad.pan[0] -= f64::from(delta.x) / pad.zoom;
        pad.pan[1] += f64::from(delta.y) / pad.zoom;
    }
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let factor = if scroll > 0.0 { 1.12 } else { 1.0 / 1.12 };
            let before = response
                .hover_pos()
                .map(|p| screen_to_sheet(inner, pad.pan, pad.zoom, p));
            pad.zoom = (pad.zoom * factor).clamp(25.0, 1200.0);
            if let (Some(p), Some(b)) = (response.hover_pos(), before) {
                let after = screen_to_sheet(inner, pad.pan, pad.zoom, p);
                pad.pan[0] += b[0] - after[0];
                pad.pan[1] += b[1] - after[1];
            }
        }
    }

    draw_grid(&painter, inner, pad.pan, pad.zoom);
    let cross_refs = pad.folio.cross_references(pad.active_sheet);
    draw_cross_refs(&painter, inner, pad.pan, pad.zoom, &cross_refs);

    if let Some(sheet) = pad.folio.sheets.get(pad.active_sheet) {
        for (i, g) in sheet.guides.iter().enumerate() {
            draw_guide(
                &painter,
                inner,
                pad.pan,
                pad.zoom,
                g,
                pad.selected == Some(Selection::Guide(i)),
            );
        }
        for (i, m) in sheet.members.iter().enumerate() {
            draw_member(
                &painter,
                inner,
                pad.pan,
                pad.zoom,
                m,
                pad.selected == Some(Selection::Member(i)),
            );
        }
    }

    let typed_len = pad.typed_len.trim().parse::<f64>().ok();
    let snap_radius = 14.0 / pad.zoom;
    let hover = response
        .hover_pos()
        .filter(|p| inner.contains(*p))
        .map(|pos| {
            let raw = screen_to_sheet(inner, pad.pan, pad.zoom, pos);
            let sheet = &pad.folio.sheets[pad.active_sheet];
            snap_point(
                raw,
                pad.drag_start,
                sheet,
                &cross_refs,
                pad.snap,
                snap_radius,
                typed_len,
            )
        });

    if let Some((pt, kind)) = hover {
        draw_preview(pad, &painter, inner, pt, kind);
    }

    if response.clicked_by(egui::PointerButton::Secondary) {
        pad.drag_start = None;
        pad.typed_len.clear();
    }
    if response.clicked_by(egui::PointerButton::Primary)
        && let Some((pt, _)) = hover
    {
        handle_left_click(pad, pt);
    }
    draw_title_block(pad, &painter, inner, hover.map(|(p, _)| p));
}

fn handle_left_click(pad: &mut DraftPad, pt: [f64; 2]) {
    match pad.tool {
        DraftTool::Select => {
            let tol = 10.0 / pad.zoom;
            let sheet = &pad.folio.sheets[pad.active_sheet];
            pad.selected = hit_member(sheet, pt, tol)
                .map(Selection::Member)
                .or_else(|| hit_guide(sheet, pt, tol).map(Selection::Guide));
        }
        DraftTool::Member | DraftTool::Line | DraftTool::Circle => match pad.drag_start {
            None => {
                pad.drag_start = Some(pt);
                pad.typed_len.clear();
            }
            Some(a) => {
                if dist(a, pt) > 0.01 {
                    pad.push_undo();
                    let sheet = &mut pad.folio.sheets[pad.active_sheet];
                    match pad.tool {
                        DraftTool::Member => {
                            let preset = PRESETS[pad.preset.min(PRESETS.len() - 1)];
                            let (width, thickness) = preset.section(pad.on_edge);
                            sheet.members.push(PlannedMember {
                                start: a,
                                end: pt,
                                width,
                                thickness,
                                part_name: Some(preset.name.to_owned()),
                                on_edge: pad.on_edge,
                            });
                            pad.selected = Some(Selection::Member(sheet.members.len() - 1));
                        }
                        DraftTool::Line => {
                            sheet.guides.push(Guide::Line { a, b: pt });
                            pad.selected = Some(Selection::Guide(sheet.guides.len() - 1));
                        }
                        DraftTool::Circle => {
                            sheet.guides.push(Guide::Circle {
                                centre: a,
                                radius: dist(a, pt),
                            });
                            pad.selected = Some(Selection::Guide(sheet.guides.len() - 1));
                        }
                        DraftTool::Select => {}
                    }
                }
                pad.drag_start = None;
                pad.typed_len.clear();
            }
        },
    }
}

fn draw_preview(pad: &DraftPad, painter: &egui::Painter, rect: Rect, pt: [f64; 2], kind: SnapKind) {
    let sp = sheet_to_screen(rect, pad.pan, pad.zoom, pt);
    // Subtle red drafting-pencil tick instead of bright CAD snap boxes.
    let mark = Stroke::new(1.2, RED_PENCIL);
    if kind != SnapKind::None {
        match kind {
            SnapKind::Endpoint
            | SnapKind::Midpoint
            | SnapKind::Intersection
            | SnapKind::CrossRef => {
                painter.circle_stroke(sp, 4.5, mark);
                painter.line_segment([sp - Vec2::new(6.0, 0.0), sp + Vec2::new(6.0, 0.0)], mark);
                painter.line_segment([sp - Vec2::new(0.0, 6.0), sp + Vec2::new(0.0, 6.0)], mark);
            }
            _ => {
                painter.line_segment([sp - Vec2::new(4.0, 0.0), sp + Vec2::new(4.0, 0.0)], mark);
                painter.line_segment([sp - Vec2::new(0.0, 4.0), sp + Vec2::new(0.0, 4.0)], mark);
            }
        }
    }
    let Some(a) = pad.drag_start else {
        return;
    };
    let len = dist(a, pt);
    if len < 1e-4 {
        return;
    }
    let sa = sheet_to_screen(rect, pad.pan, pad.zoom, a);
    match pad.tool {
        DraftTool::Member => {
            let preset = PRESETS[pad.preset.min(PRESETS.len() - 1)];
            let (width, thickness) = preset.section(pad.on_edge);
            let m = PlannedMember {
                start: a,
                end: pt,
                width,
                thickness,
                part_name: Some(preset.name.to_owned()),
                on_edge: pad.on_edge,
            };
            draw_member(painter, rect, pad.pan, pad.zoom, &m, true);
        }
        DraftTool::Line => {
            dashed_pencil(painter, sa, sp, Stroke::new(1.2, RED_PENCIL));
        }
        DraftTool::Circle => {
            #[allow(clippy::cast_possible_truncation)]
            let r = (len * pad.zoom) as f32;
            painter.circle_stroke(sa, r, Stroke::new(1.1, RED_PENCIL));
            dashed_pencil(painter, sa, sp, Stroke::new(0.8, GRAPHITE));
        }
        DraftTool::Select => {}
    }
    let deg = creeer_math::det::atan2(pt[1] - a[1], pt[0] - a[0]).to_degrees();
    draw_dimension(
        painter,
        sa,
        sp,
        -24.0,
        &format!("{len:.2} m  ({deg:+.1}°)"),
        RED_PENCIL,
    );
}

/// Classic engineering-drawing corner title block & metric scale bar on the white paper.
fn draw_title_block(pad: &DraftPad, painter: &egui::Painter, rect: Rect, cursor: Option<[f64; 2]>) {
    let sheet = &pad.folio.sheets[pad.active_sheet];
    let (ul, vl, _) = sheet.plane.axes_labels();
    if let Some([u, v]) = cursor {
        painter.text(
            rect.left_top() + Vec2::new(10.0, 8.0),
            Align2::LEFT_TOP,
            format!("{ul}: {u:+.2} m   {vl}: {v:+.2} m"),
            FontId::proportional(11.5),
            GRAPHITE,
        );
    }

    // Bottom-right hand-ruled title block.
    let block = Rect::from_min_max(
        Pos2::new(rect.right() - 235.0, rect.bottom() - 62.0),
        rect.right_bottom(),
    );
    painter.rect_filled(block, 0.0, PAPER_BG);
    let border = Stroke::new(1.1, INK);
    ink_line(painter, block.left_top(), block.right_top(), border, 0.0, 1);
    ink_line(
        painter,
        block.left_top(),
        block.left_bottom(),
        border,
        0.0,
        2,
    );
    let mid_y = block.top() + 26.0;
    painter.line_segment(
        [
            Pos2::new(block.left(), mid_y),
            Pos2::new(block.right(), mid_y),
        ],
        Stroke::new(0.8, GRAPHITE),
    );
    painter.text(
        block.left_top() + Vec2::new(8.0, 6.0),
        Align2::LEFT_TOP,
        format!("FOLIO: {}", pad.folio.name),
        FontId::proportional(12.5),
        INK,
    );
    painter.text(
        Pos2::new(block.left() + 8.0, mid_y + 5.0),
        Align2::LEFT_TOP,
        format!("{} · {}", sheet.name, sheet.plane.label()),
        FontId::proportional(11.0),
        INK,
    );
    painter.text(
        Pos2::new(block.left() + 8.0, mid_y + 20.0),
        Align2::LEFT_TOP,
        format!(
            "Offset {:+.2} m · {} parts · Scale 1 m",
            sheet.offset,
            sheet.members.len()
        ),
        FontId::proportional(10.0),
        GRAPHITE,
    );
}
