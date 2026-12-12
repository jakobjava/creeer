//! Frameless white-paper drafting canvas with straight-piece Ring (`N`-gon) builder, pencil
//! guides, red-pencil live dimensions, and minimal hand-ruled corner stamp (G3.0, ADR-0044).

use super::draw::{
    GRAPHITE, INK, PAPER_BG, RED_PENCIL, dashed_pencil, draw_cross_refs, draw_dimension, draw_grid,
    draw_guide, draw_member, ink_line, screen_to_sheet, sheet_to_screen,
};
use super::tools::{
    DraftTool, PRESETS, SnapKind, dist, hit_guide, hit_member, ring_members, snap_point,
};
use super::{DraftPad, Selection};
use creeer_building::draft::{Guide, MAX_GUIDES_PER_SHEET, MAX_MEMBERS_PER_SHEET, PlannedMember};
use creeer_ui::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};

/// Draws the clean white paper drawing area (no CAD window chrome, no Desmos axes).
pub(super) fn draw_canvas(pad: &mut DraftPad, ui: &mut egui::Ui, size: Vec2) {
    let (paper, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter_at(paper);
    painter.rect_filled(paper, 0.0, PAPER_BG);

    // Pan with middle or right drag; zoom smoothly around pointer with scroll wheel.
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
                .map(|p| screen_to_sheet(paper, pad.pan, pad.zoom, p));
            pad.zoom = (pad.zoom * factor).clamp(25.0, 1200.0);
            if let (Some(p), Some(b)) = (response.hover_pos(), before) {
                let after = screen_to_sheet(paper, pad.pan, pad.zoom, p);
                pad.pan[0] += b[0] - after[0];
                pad.pan[1] += b[1] - after[1];
            }
        }
    }

    draw_grid(&painter, paper, pad.pan, pad.zoom);
    // Revision-cached: recomputing cross-refs and segment intersections on every
    // hover frame is O(n²) per frame on a large sheet (the pad froze long before
    // the physics); both rebuild only on a folio mutation.
    let (cross_refs, intersections) = pad.snap_cache();
    draw_cross_refs(&painter, paper, pad.pan, pad.zoom, &cross_refs);

    let raw_hover = response
        .hover_pos()
        .filter(|p| paper.contains(*p))
        .map(|pos| screen_to_sheet(paper, pad.pan, pad.zoom, pos));
    let hit_tol = 16.0 / pad.zoom;
    // Live hover highlight under Eraser (uses raw unsnapped pointer so clicking never misses!).
    let erase_hover = if pad.tool == DraftTool::Select
        && let Some(raw) = raw_hover
        && let Some(sheet) = pad.folio.sheets.get(pad.active_sheet)
    {
        hit_member(sheet, raw, hit_tol)
            .map(Selection::Member)
            .or_else(|| hit_guide(sheet, raw, hit_tol).map(Selection::Guide))
    } else {
        None
    };

    if let Some(sheet) = pad.folio.sheets.get(pad.active_sheet) {
        for (i, g) in sheet.guides.iter().enumerate() {
            draw_guide(
                &painter,
                paper,
                pad.pan,
                pad.zoom,
                g,
                pad.selected == Some(Selection::Guide(i))
                    || erase_hover == Some(Selection::Guide(i)),
            );
        }
        for (i, m) in sheet.members.iter().enumerate() {
            draw_member(
                &painter,
                paper,
                pad.pan,
                pad.zoom,
                m,
                pad.selected == Some(Selection::Member(i))
                    || erase_hover == Some(Selection::Member(i)),
            );
        }
    }

    let typed_len = pad.typed_len.trim().parse::<f64>().ok();
    let snap_radius = 14.0 / pad.zoom;
    let hover = raw_hover.map(|raw| {
        let sheet = &pad.folio.sheets[pad.active_sheet];
        snap_point(
            raw,
            pad.drag_start,
            sheet,
            &cross_refs,
            &intersections,
            pad.snap,
            snap_radius,
            typed_len,
        )
    });

    if pad.tool == DraftTool::Carve {
        super::radial_draw::draw_radial_sheet(pad, &painter, paper, hover.map(|(p, _)| p));
    } else if pad.tool != DraftTool::Select
        && let Some((pt, kind)) = hover
    {
        draw_preview(pad, &painter, paper, pt, kind);
    }

    if response.clicked_by(egui::PointerButton::Secondary) {
        if pad.tool == DraftTool::Carve {
            // Proximity eraser (14 px in sector space); works on the
            // pad-local starter too, materialising it in one undo step.
            if let Some(raw) = raw_hover {
                pad.carve_erase(raw, 14.0 / pad.zoom);
            }
        } else if pad.drag_start.is_some() {
            pad.drag_start = None;
            pad.typed_len.clear();
        } else if let Some(raw) = raw_hover {
            // Quick right-click erase on any hovered stroke when not mid-draw.
            erase_at(pad, raw, hit_tol);
        }
    }
    if pad.tool == DraftTool::Select {
        if (response.clicked_by(egui::PointerButton::Primary)
            || response.dragged_by(egui::PointerButton::Primary))
            && let Some(raw) = raw_hover
        {
            erase_at(pad, raw, hit_tol);
        }
    } else if response.clicked_by(egui::PointerButton::Primary)
        && let Some((pt, _)) = hover
    {
        handle_left_click(pad, pt);
    }
    draw_corner_stamp(pad, &painter, paper);
}

fn erase_at(pad: &mut DraftPad, raw: [f64; 2], tol: f64) {
    let hit = {
        let sheet = &pad.folio.sheets[pad.active_sheet];
        hit_member(sheet, raw, tol)
            .map(Selection::Member)
            .or_else(|| hit_guide(sheet, raw, tol).map(Selection::Guide))
    };
    if let Some(sel) = hit {
        pad.selected = Some(sel);
        pad.delete_selected();
    }
}

pub(super) fn handle_left_click(pad: &mut DraftPad, pt: [f64; 2]) {
    match pad.tool {
        DraftTool::Carve => pad.carve_click(pt),
        DraftTool::Select => {
            let tol = 10.0 / pad.zoom;
            let sheet = &pad.folio.sheets[pad.active_sheet];
            pad.selected = hit_member(sheet, pt, tol)
                .map(Selection::Member)
                .or_else(|| hit_guide(sheet, pt, tol).map(Selection::Guide));
        }
        DraftTool::Member | DraftTool::Ring | DraftTool::Line | DraftTool::Circle => {
            match pad.drag_start {
                None => {
                    pad.drag_start = Some(pt);
                    pad.typed_len.clear();
                }
                Some(a) => {
                    let r = dist(a, pt);
                    // The same caps a loaded folio is validated against, so drawing
                    // cannot grow a sheet the loader would later refuse (and the
                    // pad would freeze on) — refused with a status, stroke ended.
                    let full = match pad.tool {
                        DraftTool::Ring => {
                            pad.folio.sheets[pad.active_sheet].members.len() + pad.ring_sides
                                > MAX_MEMBERS_PER_SHEET
                        }
                        DraftTool::Line | DraftTool::Circle => {
                            pad.folio.sheets[pad.active_sheet].guides.len() >= MAX_GUIDES_PER_SHEET
                        }
                        DraftTool::Member | DraftTool::Select | DraftTool::Carve => {
                            pad.folio.sheets[pad.active_sheet].members.len()
                                >= MAX_MEMBERS_PER_SHEET
                        }
                    };
                    if full {
                        pad.status = Some(format!(
                            "Sheet is full ({MAX_MEMBERS_PER_SHEET} members / {MAX_GUIDES_PER_SHEET} guides per sheet)"
                        ));
                        pad.drag_start = None;
                        pad.typed_len.clear();
                        return;
                    }
                    if r.is_finite() && r > 0.01 {
                        pad.push_undo();
                        let preset = PRESETS[pad.preset.min(PRESETS.len() - 1)];
                        let sheet = &mut pad.folio.sheets[pad.active_sheet];
                        match pad.tool {
                            DraftTool::Member => {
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
                            DraftTool::Ring => {
                                let angle = creeer_math::det::atan2(pt[1] - a[1], pt[0] - a[0]);
                                let pieces =
                                    ring_members(a, r, angle, pad.ring_sides, preset, pad.on_edge);
                                sheet.members.extend(pieces);
                                pad.selected =
                                    sheet.members.len().checked_sub(1).map(Selection::Member);
                            }
                            DraftTool::Line => {
                                sheet.guides.push(Guide::Line { a, b: pt });
                                pad.selected = Some(Selection::Guide(sheet.guides.len() - 1));
                            }
                            DraftTool::Circle => {
                                sheet.guides.push(Guide::Circle {
                                    centre: a,
                                    radius: r,
                                });
                                pad.selected = Some(Selection::Guide(sheet.guides.len() - 1));
                            }
                            DraftTool::Select | DraftTool::Carve => {}
                        }
                    }
                    pad.drag_start = None;
                    pad.typed_len.clear();
                }
            }
        }
    }
}

fn draw_preview(pad: &DraftPad, painter: &egui::Painter, rect: Rect, pt: [f64; 2], kind: SnapKind) {
    let sp = sheet_to_screen(rect, pad.pan, pad.zoom, pt);
    let mark = Stroke::new(1.1, RED_PENCIL);
    if kind != SnapKind::None {
        match kind {
            SnapKind::Endpoint
            | SnapKind::Midpoint
            | SnapKind::Intersection
            | SnapKind::CrossRef => {
                painter.circle_stroke(sp, 4.0, mark);
                painter.line_segment([sp - Vec2::new(5.5, 0.0), sp + Vec2::new(5.5, 0.0)], mark);
                painter.line_segment([sp - Vec2::new(0.0, 5.5), sp + Vec2::new(0.0, 5.5)], mark);
            }
            _ => {
                painter.line_segment([sp - Vec2::new(3.5, 0.0), sp + Vec2::new(3.5, 0.0)], mark);
                painter.line_segment([sp - Vec2::new(0.0, 3.5), sp + Vec2::new(0.0, 3.5)], mark);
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
    let preset = PRESETS[pad.preset.min(PRESETS.len() - 1)];
    match pad.tool {
        DraftTool::Member => {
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
        DraftTool::Ring => {
            let angle = creeer_math::det::atan2(pt[1] - a[1], pt[0] - a[0]);
            let pieces = ring_members(a, len, angle, pad.ring_sides, preset, pad.on_edge);
            #[allow(clippy::cast_possible_truncation)]
            let r_px = (len * pad.zoom) as f32;
            painter.circle_stroke(sa, r_px, Stroke::new(0.75, GRAPHITE));
            for m in &pieces {
                draw_member(painter, rect, pad.pan, pad.zoom, m, true);
            }
            let chord = pieces.first().map_or(0.0, PlannedMember::length);
            draw_dimension(
                painter,
                sa,
                sp,
                -18.0,
                &format!("R {len:.2} m · {} × {chord:.2} m", pieces.len()),
                RED_PENCIL,
            );
        }
        DraftTool::Line => {
            dashed_pencil(painter, sa, sp, Stroke::new(1.1, RED_PENCIL));
            let deg = creeer_math::det::atan2(pt[1] - a[1], pt[0] - a[0]).to_degrees();
            draw_dimension(
                painter,
                sa,
                sp,
                -20.0,
                &format!("{len:.2} m  ({deg:+.1}°)"),
                RED_PENCIL,
            );
        }
        DraftTool::Circle => {
            #[allow(clippy::cast_possible_truncation)]
            let r = (len * pad.zoom) as f32;
            painter.circle_stroke(sa, r, Stroke::new(1.1, RED_PENCIL));
            dashed_pencil(painter, sa, sp, Stroke::new(0.8, GRAPHITE));
            draw_dimension(painter, sa, sp, -16.0, &format!("R {len:.2} m"), RED_PENCIL);
        }
        DraftTool::Select | DraftTool::Carve => {}
    }
}

/// Quiet ink stamp in the bottom-right corner of the paper.
fn draw_corner_stamp(pad: &DraftPad, painter: &egui::Painter, rect: Rect) {
    let sheet = &pad.folio.sheets[pad.active_sheet];
    let block = Rect::from_min_max(
        Pos2::new(rect.right() - 210.0, rect.bottom() - 46.0),
        Pos2::new(rect.right() - 10.0, rect.bottom() - 8.0),
    );
    painter.rect_filled(block, 0.0, PAPER_BG);
    let border = Stroke::new(0.9, GRAPHITE);
    ink_line(painter, block.left_top(), block.right_top(), border, 0.0, 1);
    ink_line(
        painter,
        block.left_top(),
        block.left_bottom(),
        border,
        0.0,
        2,
    );
    painter.text(
        block.left_top() + Vec2::new(8.0, 5.0),
        Align2::LEFT_TOP,
        format!("{} — {}", pad.folio.name, sheet.name),
        FontId::proportional(11.5),
        INK,
    );
    painter.text(
        block.left_top() + Vec2::new(8.0, 21.0),
        Align2::LEFT_TOP,
        format!("{} · offset {:+.2} m", sheet.plane.label(), sheet.offset),
        FontId::proportional(10.0),
        GRAPHITE,
    );
}
