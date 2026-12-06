//! White-paper primitives: metric grid, cross-sheet ticks, pencil guides, and scaled ink members.

use creeer_building::draft::{CrossRef, Guide, PlannedMember};
use creeer_ui::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke};

pub(super) const PAPER_BG: Color32 = Color32::from_rgb(250, 248, 244);
pub(super) const INK: Color32 = Color32::from_rgb(28, 32, 38);
pub(super) const SELECTED_INK: Color32 = Color32::from_rgb(26, 98, 178);
pub(super) const DIM_TEXT: Color32 = Color32::from_rgb(156, 46, 38);
pub(super) const SNAP_BADGE: Color32 = Color32::from_rgb(26, 128, 86);

const GRID_MINOR: Color32 = Color32::from_rgb(233, 229, 220);
const GRID_MAJOR: Color32 = Color32::from_rgb(206, 200, 189);
const AXIS_LINE: Color32 = Color32::from_rgb(142, 152, 162);
const PENCIL: Color32 = Color32::from_rgb(132, 138, 146);
const MEMBER_FILL: Color32 = Color32::from_rgb(232, 226, 214);
const SELECTED_FILL: Color32 = Color32::from_rgb(212, 229, 248);
const CROSS_REF: Color32 = Color32::from_rgb(168, 174, 182);

pub(super) fn sheet_to_screen(rect: Rect, pan: [f64; 2], zoom: f64, p: [f64; 2]) -> Pos2 {
    let c = rect.center();
    #[allow(clippy::cast_possible_truncation)]
    Pos2::new(
        c.x + ((p[0] - pan[0]) * zoom) as f32,
        c.y - ((p[1] - pan[1]) * zoom) as f32,
    )
}

pub(super) fn screen_to_sheet(rect: Rect, pan: [f64; 2], zoom: f64, s: Pos2) -> [f64; 2] {
    let c = rect.center();
    [
        pan[0] + f64::from(s.x - c.x) / zoom,
        pan[1] - f64::from(s.y - c.y) / zoom,
    ]
}

pub(super) fn draw_grid(painter: &egui::Painter, rect: Rect, pan: [f64; 2], zoom: f64) {
    let minor = if zoom >= 260.0 {
        0.10
    } else if zoom >= 95.0 {
        0.25
    } else {
        0.50
    };
    let min_pt = screen_to_sheet(rect, pan, zoom, rect.left_bottom());
    let max_pt = screen_to_sheet(rect, pan, zoom, rect.right_top());

    #[allow(clippy::cast_possible_truncation)]
    let (u0, u1) = (
        (min_pt[0] / minor).floor() as i64,
        (max_pt[0] / minor).ceil() as i64,
    );
    #[allow(clippy::cast_possible_truncation)]
    let (v0, v1) = (
        (min_pt[1] / minor).floor() as i64,
        (max_pt[1] / minor).ceil() as i64,
    );

    let font = FontId::monospace(10.5);
    for iu in u0..=u1 {
        #[allow(clippy::cast_precision_loss)]
        let u = iu as f64 * minor;
        let x = sheet_to_screen(rect, pan, zoom, [u, 0.0]).x;
        let (col, w) = grid_style(u);
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(w, col),
        );
        if (u - u.round()).abs() < 1e-6 {
            painter.text(
                Pos2::new(x + 3.0, rect.bottom() - 4.0),
                Align2::LEFT_BOTTOM,
                format!("{u:.0}m"),
                font.clone(),
                AXIS_LINE,
            );
        }
    }
    for iv in v0..=v1 {
        #[allow(clippy::cast_precision_loss)]
        let v = iv as f64 * minor;
        let y = sheet_to_screen(rect, pan, zoom, [0.0, v]).y;
        let (col, w) = grid_style(v);
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(w, col),
        );
        if (v - v.round()).abs() < 1e-6 {
            painter.text(
                Pos2::new(rect.left() + 4.0, y - 2.0),
                Align2::LEFT_BOTTOM,
                format!("{v:.0}m"),
                font.clone(),
                AXIS_LINE,
            );
        }
    }
}

fn grid_style(coord: f64) -> (Color32, f32) {
    if coord.abs() < 1e-6 {
        (AXIS_LINE, 1.4)
    } else if (coord - coord.round()).abs() < 1e-6 {
        (GRID_MAJOR, 1.0)
    } else {
        (GRID_MINOR, 0.7)
    }
}

pub(super) fn draw_cross_refs(
    painter: &egui::Painter,
    rect: Rect,
    pan: [f64; 2],
    zoom: f64,
    refs: &[CrossRef],
) {
    for r in refs {
        let lo = sheet_to_screen(rect, pan, zoom, [r.at[0] - r.half_u, r.at[1] + r.half_v]);
        let hi = sheet_to_screen(rect, pan, zoom, [r.at[0] + r.half_u, r.at[1] - r.half_v]);
        let box_r = Rect::from_two_pos(lo, hi).expand(1.5);
        painter.rect_stroke(
            box_r,
            0.0,
            Stroke::new(1.0, CROSS_REF),
            egui::StrokeKind::Middle,
        );
        painter.line_segment(
            [box_r.left_top(), box_r.right_bottom()],
            Stroke::new(0.8, CROSS_REF),
        );
        painter.line_segment(
            [box_r.right_top(), box_r.left_bottom()],
            Stroke::new(0.8, CROSS_REF),
        );
    }
}

pub(super) fn draw_guide(
    painter: &egui::Painter,
    rect: Rect,
    pan: [f64; 2],
    zoom: f64,
    g: &Guide,
    selected: bool,
) {
    let stroke = Stroke::new(
        if selected { 1.8 } else { 1.0 },
        if selected { SELECTED_INK } else { PENCIL },
    );
    match *g {
        Guide::Line { a, b } => {
            let sa = sheet_to_screen(rect, pan, zoom, a);
            let sb = sheet_to_screen(rect, pan, zoom, b);
            painter.line_segment([sa, sb], stroke);
        }
        Guide::Circle { centre, radius } => {
            let sc = sheet_to_screen(rect, pan, zoom, centre);
            #[allow(clippy::cast_possible_truncation)]
            let r = (radius * zoom) as f32;
            painter.circle_stroke(sc, r, stroke);
        }
    }
}

pub(super) fn draw_member(
    painter: &egui::Painter,
    rect: Rect,
    pan: [f64; 2],
    zoom: f64,
    m: &PlannedMember,
    selected: bool,
) {
    let len = m.length();
    if len < 1e-4 {
        return;
    }
    let ux = (m.end[0] - m.start[0]) / len;
    let uy = (m.end[1] - m.start[1]) / len;
    let hw = 0.5 * m.width.max(0.01);
    let (nx, ny) = (-uy * hw, ux * hw);
    let corners = [
        [m.start[0] - nx, m.start[1] - ny],
        [m.end[0] - nx, m.end[1] - ny],
        [m.end[0] + nx, m.end[1] + ny],
        [m.start[0] + nx, m.start[1] + ny],
    ]
    .map(|p| sheet_to_screen(rect, pan, zoom, p))
    .to_vec();
    let (fill, ink) = if selected {
        (SELECTED_FILL, SELECTED_INK)
    } else {
        (MEMBER_FILL, INK)
    };
    painter.add(egui::Shape::convex_polygon(
        corners,
        fill,
        Stroke::new(if selected { 2.0 } else { 1.4 }, ink),
    ));
    let sa = sheet_to_screen(rect, pan, zoom, m.start);
    let sb = sheet_to_screen(rect, pan, zoom, m.end);
    painter.line_segment([sa, sb], Stroke::new(0.7, AXIS_LINE));
    if selected || zoom >= 120.0 {
        let mid = sheet_to_screen(rect, pan, zoom, m.midpoint());
        painter.text(
            mid,
            Align2::CENTER_CENTER,
            format!("{len:.2}m"),
            FontId::monospace(10.5),
            if selected { SELECTED_INK } else { DIM_TEXT },
        );
    }
}
