//! Real pen-and-paper drafting rendering: pale-blue quadrille engineering paper, deterministic
//! hand-inked strokes with architectural corner overshoots, 45° graphite hatching, compass arcs,
//! and red drafting-pencil dimension callouts (G3.0, ADR-0044).

use creeer_building::draft::{CrossRef, Guide, PlannedMember};
use creeer_ui::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};

pub(super) const PAPER_BG: Color32 = Color32::from_rgb(252, 251, 247);
pub(super) const PAPER_EDGE: Color32 = Color32::from_rgb(198, 192, 180);
pub(super) const INK: Color32 = Color32::from_rgb(30, 32, 38);
pub(super) const RED_PENCIL: Color32 = Color32::from_rgb(176, 54, 42);
pub(super) const GRAPHITE: Color32 = Color32::from_rgb(112, 118, 126);

// Subtle uniform graph-paper squares (no Desmos coordinate axes or edge numbers).
const QUAD_MINOR: Color32 = Color32::from_rgb(241, 244, 246);
const QUAD_MAJOR: Color32 = Color32::from_rgb(225, 232, 238);
const HATCH: Color32 = Color32::from_rgb(154, 152, 146);
const MEMBER_WASH: Color32 = Color32::from_rgba_premultiplied(240, 236, 226, 175);
const SELECTED_WASH: Color32 = Color32::from_rgba_premultiplied(248, 226, 220, 190);
const CROSS_REF: Color32 = Color32::from_rgb(146, 156, 166);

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

/// Deterministic tiny hand-drawn offset in `[-1, 1]` from a seed (zero frame-to-frame jitter).
fn wobble(seed: u64) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    #[allow(clippy::cast_precision_loss)]
    let unit = (x & 0xFFFF) as f32 / 65535.0;
    unit * 2.0 - 1.0
}

fn coord_seed(a: [f64; 2], b: [f64; 2], salt: u64) -> u64 {
    let q = |v: f64| (v * 1000.0).round().to_bits();
    q(a[0])
        .wrapping_mul(31)
        .wrapping_add(q(a[1]).wrapping_mul(17))
        .wrapping_add(q(b[0]).wrapping_mul(13))
        .wrapping_add(q(b[1]).wrapping_mul(7))
        .wrapping_add(salt)
}

/// Draws a slightly hand-drawn ink line with optional subtle corner overshoot (`over` px).
pub(super) fn ink_line(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    stroke: Stroke,
    over: f32,
    seed: u64,
) {
    let d = b - a;
    let len = d.length();
    if len < 1.0 {
        return;
    }
    let dir = d / len;
    let perp = Vec2::new(-dir.y, dir.x);
    let p0 = a - dir * over + perp * (wobble(seed) * 0.45);
    let p2 = b + dir * over + perp * (wobble(seed ^ 1) * 0.45);
    let mid = a.lerp(b, 0.5) + perp * (wobble(seed ^ 2) * 0.65);
    painter.line_segment([p0, mid], stroke);
    painter.line_segment([mid, p2], stroke);
}

/// Draws a dashed graphite pencil line between `a` and `b`.
pub(super) fn dashed_pencil(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke) {
    let d = b - a;
    let len = d.length();
    if len < 1.0 {
        return;
    }
    let dir = d / len;
    let (dash, gap) = (7.0f32, 5.0f32);
    let mut t = 0.0f32;
    while t < len {
        let t1 = (t + dash).min(len);
        painter.line_segment([a + dir * t, a + dir * t1], stroke);
        t += dash + gap;
    }
}

/// Draws an architectural dimension callout with extension lines and diagonal `/` ticks.
pub(super) fn draw_dimension(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    offset_px: f32,
    label: &str,
    color: Color32,
) {
    let d = b - a;
    let len = d.length();
    if len < 18.0 {
        return;
    }
    let dir = d / len;
    let n = Vec2::new(-dir.y, dir.x);
    let da = a + n * offset_px;
    let db = b + n * offset_px;
    let thin = Stroke::new(0.85, color);
    // Witness lines and main dimension line.
    painter.line_segment([a + n * 4.0, da + n * 4.0], thin);
    painter.line_segment([b + n * 4.0, db + n * 4.0], thin);
    painter.line_segment([da - dir * 4.0, db + dir * 4.0], thin);
    // Classic 45° architectural tick marks at both ends.
    let tick = (dir + n).normalized() * 4.5;
    let tick_stroke = Stroke::new(1.5, color);
    painter.line_segment([da - tick, da + tick], tick_stroke);
    painter.line_segment([db - tick, db + tick], tick_stroke);
    let mid = da.lerp(db, 0.5) + n * 9.0;
    painter.text(
        mid,
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.5),
        color,
    );
}

/// Draws quiet, uniform graph-paper squares and a small physical `1 m` scale bar — no math axes.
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

    for iu in u0..=u1 {
        #[allow(clippy::cast_precision_loss)]
        let u = iu as f64 * minor;
        let x = sheet_to_screen(rect, pan, zoom, [u, 0.0]).x;
        let (col, w) = if (u - u.round()).abs() < 1e-6 {
            (QUAD_MAJOR, 0.85)
        } else {
            (QUAD_MINOR, 0.55)
        };
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(w, col),
        );
    }
    for iv in v0..=v1 {
        #[allow(clippy::cast_precision_loss)]
        let v = iv as f64 * minor;
        let y = sheet_to_screen(rect, pan, zoom, [0.0, v]).y;
        let (col, w) = if (v - v.round()).abs() < 1e-6 {
            (QUAD_MAJOR, 0.85)
        } else {
            (QUAD_MINOR, 0.55)
        };
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(w, col),
        );
    }

    // Tiny subtle stake-origin cross (+) on the paper (just 8 px, not infinite axes).
    let o = sheet_to_screen(rect, pan, zoom, [0.0, 0.0]);
    if rect.contains(o) {
        let s = Stroke::new(1.0, Color32::from_rgb(165, 170, 176));
        painter.line_segment([o - Vec2::new(6.0, 0.0), o + Vec2::new(6.0, 0.0)], s);
        painter.line_segment([o - Vec2::new(0.0, 6.0), o + Vec2::new(0.0, 6.0)], s);
    }

    // Small hand-drawn physical scale bar in the bottom-left corner.
    let bar_m = if zoom >= 240.0 {
        0.5
    } else if zoom >= 75.0 {
        1.0
    } else {
        2.0
    };
    #[allow(clippy::cast_possible_truncation)]
    let bar_px = (bar_m * zoom) as f32;
    let p0 = Pos2::new(rect.left() + 18.0, rect.bottom() - 16.0);
    let p1 = Pos2::new(p0.x + bar_px, p0.y);
    let s = Stroke::new(1.2, GRAPHITE);
    painter.line_segment([p0, p1], s);
    painter.line_segment([p0 - Vec2::new(0.0, 4.0), p0 + Vec2::new(0.0, 3.0)], s);
    painter.line_segment([p1 - Vec2::new(0.0, 4.0), p1 + Vec2::new(0.0, 3.0)], s);
    painter.text(
        Pos2::new(0.5 * (p0.x + p1.x), p0.y - 5.0),
        Align2::CENTER_BOTTOM,
        format!("{bar_m:.1} m"),
        FontId::proportional(10.5),
        GRAPHITE,
    );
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
            Stroke::new(0.9, CROSS_REF),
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
    let col = if selected { RED_PENCIL } else { GRAPHITE };
    let stroke = Stroke::new(if selected { 1.5 } else { 0.95 }, col);
    match *g {
        Guide::Line { a, b } => {
            let sa = sheet_to_screen(rect, pan, zoom, a);
            let sb = sheet_to_screen(rect, pan, zoom, b);
            dashed_pencil(painter, sa, sb, stroke);
        }
        Guide::Circle { centre, radius } => {
            let sc = sheet_to_screen(rect, pan, zoom, centre);
            #[allow(clippy::cast_possible_truncation)]
            let r = (radius * zoom) as f32;
            painter.circle_stroke(sc, r, stroke);
            // Compass pinhole cross at centre.
            painter.line_segment([sc - Vec2::new(4.0, 0.0), sc + Vec2::new(4.0, 0.0)], stroke);
            painter.line_segment([sc - Vec2::new(0.0, 4.0), sc + Vec2::new(0.0, 4.0)], stroke);
        }
    }
}

/// Draws a planned member in fountain-pen ink with corner overshoots and 45° graphite hatching.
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
    let c = [
        [m.start[0] - nx, m.start[1] - ny],
        [m.end[0] - nx, m.end[1] - ny],
        [m.end[0] + nx, m.end[1] + ny],
        [m.start[0] + nx, m.start[1] + ny],
    ]
    .map(|p| sheet_to_screen(rect, pan, zoom, p));

    // Light paper wash underneath so overlapping members read clearly.
    let wash = if selected { SELECTED_WASH } else { MEMBER_WASH };
    painter.add(egui::Shape::convex_polygon(c.to_vec(), wash, Stroke::NONE));

    // Subtle diagonal graphite timber-hatching lines along the member.
    let screen_len = (c[1] - c[0]).length();
    let hatch_step = 11.0f32;
    let hatch_stroke = Stroke::new(0.7, if selected { RED_PENCIL } else { HATCH });
    if screen_len > 14.0 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = (screen_len / hatch_step).floor().min(200.0) as usize;
        for k in 1..steps {
            #[allow(clippy::cast_precision_loss)]
            let t0 = (k as f32) / (steps as f32);
            #[allow(clippy::cast_precision_loss)]
            let t1 = ((k as f32) + 0.35).min(steps as f32) / (steps as f32);
            painter.line_segment([c[0].lerp(c[1], t0), c[3].lerp(c[2], t1)], hatch_stroke);
        }
    }

    // Hand-inked outline with slight architectural corner overshoot (3.5 px).
    let ink_col = if selected { RED_PENCIL } else { INK };
    let stroke = Stroke::new(if selected { 2.0 } else { 1.55 }, ink_col);
    let seed = coord_seed(m.start, m.end, 0x51);
    for (i, (a, b)) in [(c[0], c[1]), (c[1], c[2]), (c[2], c[3]), (c[3], c[0])]
        .into_iter()
        .enumerate()
    {
        ink_line(painter, a, b, stroke, 3.0, seed.wrapping_add(i as u64 * 11));
    }

    if selected {
        let sa = sheet_to_screen(rect, pan, zoom, m.start);
        let sb = sheet_to_screen(rect, pan, zoom, m.end);
        #[allow(clippy::cast_possible_truncation)]
        let off = ((hw * zoom) as f32) + 14.0;
        draw_dimension(painter, sa, sb, off, &format!("{len:.2} m"), RED_PENCIL);
    }
}
