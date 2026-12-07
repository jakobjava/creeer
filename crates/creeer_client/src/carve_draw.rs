//! Close-up workbench painting for the wooden slab, grain, scribed ink outline, clamps, and
//! flying wood shavings (`carve_ui.rs`).

use creeer_building::carve::{BINS, CarveWorkpiece, bin_angle};
use creeer_math::det;
use creeer_ui::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

pub(crate) const BENCH_EDGE: Color32 = Color32::from_rgb(36, 26, 18);
pub(crate) const WOOD_FILL: Color32 = Color32::from_rgb(206, 162, 102);
const WOOD_GRAIN: Color32 = Color32::from_rgb(184, 138, 82);
const WOOD_WASTE: Color32 = Color32::from_rgba_premultiplied(150, 114, 70, 130);
const WOOD_EDGE: Color32 = Color32::from_rgb(104, 72, 38);
const INK_LINE: Color32 = Color32::from_rgb(28, 30, 36);
const OVERCUT_RED: Color32 = Color32::from_rgb(198, 60, 48);
const CLAMP_IRON: Color32 = Color32::from_rgb(76, 80, 86);

/// Paints the bench planks, hold-down clamps, live wooden workpiece silhouette, grain, scribed
/// charcoal outline, centre axle bore, and sawdust chips.
pub(crate) fn paint_bench(
    p: &egui::Painter,
    rect: Rect,
    scale: f64,
    wp: &CarveWorkpiece,
    chips: &[([f64; 2], [f64; 2], f32)],
) {
    let to_scr = |pt: [f64; 2]| -> Pos2 {
        let c = rect.center();
        #[allow(clippy::cast_possible_truncation)]
        Pos2::new(c.x + (pt[0] * scale) as f32, c.y - (pt[1] * scale) as f32)
    };
    p.rect_filled(rect, 3.0, Color32::from_rgb(72, 54, 38));
    for k in -4..=4 {
        #[allow(clippy::cast_precision_loss)]
        let y = rect.center().y + (k as f32) * (rect.height() / 7.5);
        p.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0, Color32::from_rgb(58, 42, 29)),
        );
    }

    let bh = wp.blank_half;
    for sx in [-1.0, 1.0] {
        let c0 = to_scr([sx * bh * 0.96, -0.045]);
        let c1 = to_scr([sx * bh * 1.24, 0.045]);
        p.rect_filled(Rect::from_two_pos(c0, c1), 2.0, CLAMP_IRON);
    }

    let origin = to_scr([0.0, 0.0]);
    let wood_pts: Vec<Pos2> = (0..BINS)
        .map(|i| {
            let (s, c) = det::sin_cos(bin_angle(i));
            let r = wp.wood_r[i];
            to_scr([r * c, r * s])
        })
        .collect();
    let target_pts: Vec<Pos2> = (0..BINS)
        .map(|i| {
            let (s, c) = det::sin_cos(bin_angle(i));
            let r = wp.target_r[i];
            to_scr([r * c, r * s])
        })
        .collect();

    for i in 0..BINS {
        let j = (i + 1) % BINS;
        p.add(egui::Shape::convex_polygon(
            vec![origin, wood_pts[i], wood_pts[j]],
            WOOD_FILL,
            Stroke::NONE,
        ));
        if wp.wood_r[i] > wp.target_r[i] + 0.002 {
            p.add(egui::Shape::convex_polygon(
                vec![target_pts[i], wood_pts[i], wood_pts[j], target_pts[j]],
                WOOD_WASTE,
                Stroke::NONE,
            ));
        }
    }
    for g in -9..=9 {
        #[allow(clippy::cast_precision_loss)]
        let gy = (g as f64) * bh * 0.105;
        p.line_segment(
            [to_scr([-bh * 0.92, gy]), to_scr([bh * 0.92, gy])],
            Stroke::new(0.7, WOOD_GRAIN),
        );
    }
    for i in 0..BINS {
        let j = (i + 1) % BINS;
        let col = if wp.wood_r[i] < wp.target_r[i] - 0.003 {
            OVERCUT_RED
        } else {
            WOOD_EDGE
        };
        p.line_segment([wood_pts[i], wood_pts[j]], Stroke::new(1.8, col));
        p.line_segment([target_pts[i], target_pts[j]], Stroke::new(1.3, INK_LINE));
    }

    #[allow(clippy::cast_possible_truncation)]
    let bore_px = (wp.pattern.bore_radius * scale) as f32;
    if wp.bore_progress > 0.01 {
        #[allow(clippy::cast_possible_truncation)]
        let cur_r = bore_px * (wp.bore_progress as f32).sqrt();
        p.circle_filled(origin, cur_r, BENCH_EDGE);
    }
    p.circle_stroke(origin, bore_px, Stroke::new(1.4, INK_LINE));
    p.line_segment(
        [
            origin - Vec2::new(bore_px + 6.0, 0.0),
            origin + Vec2::new(bore_px + 6.0, 0.0),
        ],
        Stroke::new(0.9, INK_LINE),
    );
    p.line_segment(
        [
            origin - Vec2::new(0.0, bore_px + 6.0),
            origin + Vec2::new(0.0, bore_px + 6.0),
        ],
        Stroke::new(0.9, INK_LINE),
    );
    for &(pos, _, life) in chips {
        p.circle_filled(to_scr(pos), 2.5 * life + 1.0, WOOD_FILL);
    }
}
