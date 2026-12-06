//! White-paper 2D drafting canvas interaction and rubber-band preview (ADR-0044).

use super::draw::{
    DIM_TEXT, INK, PAPER_BG, SELECTED_INK, SNAP_BADGE, draw_cross_refs, draw_grid, draw_guide,
    draw_member, screen_to_sheet, sheet_to_screen,
};
use super::tools::{DraftTool, PRESETS, SnapKind, dist, hit_guide, hit_member, snap_point};
use super::{DraftPad, Selection};
use creeer_building::draft::{Guide, PlannedMember};
use creeer_ui::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, Vec2};

/// Draws the interactive white-paper 2D drafting canvas inside the remaining panel area.
pub(super) fn draw_canvas(pad: &mut DraftPad, ui: &mut egui::Ui) {
    let available = ui.available_size();
    let size = Vec2::new(available.x.max(400.0), available.y.max(300.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 2.0, PAPER_BG);
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(1.2, Color32::from_rgb(180, 175, 165)),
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
                .map(|p| screen_to_sheet(rect, pad.pan, pad.zoom, p));
            pad.zoom = (pad.zoom * factor).clamp(25.0, 1200.0);
            if let (Some(p), Some(b)) = (response.hover_pos(), before) {
                let after = screen_to_sheet(rect, pad.pan, pad.zoom, p);
                pad.pan[0] += b[0] - after[0];
                pad.pan[1] += b[1] - after[1];
            }
        }
    }

    draw_grid(&painter, rect, pad.pan, pad.zoom);
    let cross_refs = pad.folio.cross_references(pad.active_sheet);
    draw_cross_refs(&painter, rect, pad.pan, pad.zoom, &cross_refs);

    if let Some(sheet) = pad.folio.sheets.get(pad.active_sheet) {
        for (i, g) in sheet.guides.iter().enumerate() {
            draw_guide(
                &painter,
                rect,
                pad.pan,
                pad.zoom,
                g,
                pad.selected == Some(Selection::Guide(i)),
            );
        }
        for (i, m) in sheet.members.iter().enumerate() {
            draw_member(
                &painter,
                rect,
                pad.pan,
                pad.zoom,
                m,
                pad.selected == Some(Selection::Member(i)),
            );
        }
    }

    let typed_len = pad.typed_len.trim().parse::<f64>().ok();
    let snap_radius = 14.0 / pad.zoom;
    let hover = response.hover_pos().map(|pos| {
        let raw = screen_to_sheet(rect, pad.pan, pad.zoom, pos);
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
        draw_preview(pad, &painter, rect, pt, kind);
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
    draw_axes_badge(pad, &painter, rect, hover.map(|(p, _)| p));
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
    if kind != SnapKind::None {
        match kind {
            SnapKind::Endpoint => {
                painter.rect_stroke(
                    Rect::from_center_size(sp, Vec2::splat(9.0)),
                    0.0,
                    Stroke::new(1.6, SNAP_BADGE),
                    egui::StrokeKind::Middle,
                );
            }
            SnapKind::Midpoint | SnapKind::Intersection | SnapKind::CrossRef => {
                painter.circle_stroke(sp, 5.5, Stroke::new(1.6, SNAP_BADGE));
            }
            _ => {
                painter.line_segment(
                    [sp - Vec2::new(5.0, 0.0), sp + Vec2::new(5.0, 0.0)],
                    Stroke::new(1.2, SNAP_BADGE),
                );
                painter.line_segment(
                    [sp - Vec2::new(0.0, 5.0), sp + Vec2::new(0.0, 5.0)],
                    Stroke::new(1.2, SNAP_BADGE),
                );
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
            let sa = sheet_to_screen(rect, pad.pan, pad.zoom, a);
            painter.line_segment([sa, sp], Stroke::new(1.2, SELECTED_INK));
        }
        DraftTool::Circle => {
            let sa = sheet_to_screen(rect, pad.pan, pad.zoom, a);
            #[allow(clippy::cast_possible_truncation)]
            let r = (len * pad.zoom) as f32;
            painter.circle_stroke(sa, r, Stroke::new(1.2, SELECTED_INK));
        }
        DraftTool::Select => {}
    }
    let deg = creeer_math::det::atan2(pt[1] - a[1], pt[0] - a[0]).to_degrees();
    let mid = sheet_to_screen(
        rect,
        pad.pan,
        pad.zoom,
        [0.5 * (a[0] + pt[0]), 0.5 * (a[1] + pt[1])],
    );
    painter.text(
        mid + Vec2::new(0.0, -14.0),
        Align2::CENTER_BOTTOM,
        format!("{len:.2} m  ({deg:+.1}°)"),
        FontId::monospace(12.5),
        DIM_TEXT,
    );
}

fn draw_axes_badge(pad: &DraftPad, painter: &egui::Painter, rect: Rect, cursor: Option<[f64; 2]>) {
    let sheet = &pad.folio.sheets[pad.active_sheet];
    let (ul, vl, _) = sheet.plane.axes_labels();
    let text = match cursor {
        Some([u, v]) => format!("{ul}: {u:+.2} m   {vl}: {v:+.2} m"),
        None => format!(
            "{} — {} (offset {:+.2} m)",
            sheet.name,
            sheet.plane.label(),
            sheet.offset
        ),
    };
    painter.text(
        rect.left_top() + Vec2::new(10.0, 8.0),
        Align2::LEFT_TOP,
        text,
        FontId::monospace(12.0),
        INK,
    );
}
