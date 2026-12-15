//! Sleek radial Action Wheel (`Tab`) replacing scattered letter hotkeys with one
//! intuitive muscle-memory hub for Paper Drafting, Carving Jig, Mechanical Parts, Build Kit,
//! Measuring Tape, Site Staking, Inventory, and Stress View.

use creeer_ui::egui::{self, Align2, Color32, FontId, Pos2, Shape, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, TAU};

const BACKDROP: Color32 = Color32::from_black_alpha(120);
const RING_FILL: Color32 = Color32::from_rgba_premultiplied(28, 30, 36, 224);
const RING_HOVER: Color32 = Color32::from_rgba_premultiplied(58, 76, 102, 240);
const HUB_FILL: Color32 = Color32::from_rgba_premultiplied(20, 22, 27, 240);
const RING_STROKE: Color32 = Color32::from_rgb(86, 94, 108);
const ACCENT: Color32 = Color32::from_rgb(236, 186, 86);
const TEXT_MAIN: Color32 = Color32::from_rgb(242, 244, 248);
const TEXT_DIM: Color32 = Color32::from_rgb(164, 172, 186);

/// Action selected from the Radial Action Wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelChoice {
    DraftPaper,
    Mechanical,
    BuildKit,
    MeasureTape,
    StakeDrawing,
    Inventory,
    StressView,
}

const SECTORS: [(WheelChoice, &str, &str); 7] = [
    (
        WheelChoice::DraftPaper,
        "White Paper",
        "2D Sketch & Radial Pen",
    ),
    (
        WheelChoice::Mechanical,
        "Mechanical",
        "Shafts, Gears, Belts",
    ),
    (WheelChoice::BuildKit, "Build Kit", "Timber & Loads"),
    (
        WheelChoice::MeasureTape,
        "Measure Tape",
        "Point-to-Point Distance",
    ),
    (
        WheelChoice::StakeDrawing,
        "Stake Folio",
        "Project 2D Guides in 3D",
    ),
    (WheelChoice::Inventory, "Inventory", "Carried Tools & Gear"),
    (
        WheelChoice::StressView,
        "Stress View",
        "Structural Load Overlay",
    ),
];

/// The angle step (rad) between adjacent sector boundaries, drawn and
/// hovered alike: one sector count drives both paths (LAWS 4 — what is
/// drawn is what is clicked). Pure, so the agreement is testable without
/// an egui context.
fn sector_step() -> f32 {
    #[allow(clippy::cast_precision_loss)] // sector count is exact in f32
    let sectors = SECTORS.len() as f32;
    TAU / sectors
}

/// The sector hovered at pointer angle `angle` (rad from +x, egui y-down):
/// sector 0 at 12 o'clock (-Y), advancing clockwise.
fn hover_index(angle: f32) -> usize {
    #[allow(clippy::cast_precision_loss)] // sector count is exact in f32
    let sectors = SECTORS.len() as f32;
    let a = (angle + FRAC_PI_2 + TAU / (2.0 * sectors)).rem_euclid(TAU);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let idx = ((a / sector_step()).floor() as usize) % SECTORS.len();
    idx
}

/// Interactive radial action wheel state.
#[derive(Debug, Default)]
pub struct ActionWheel {
    pub open: bool,
    hovered: Option<usize>,
}

impl ActionWheel {
    /// Toggles the wheel: if open with a hovered wedge, returns that choice and closes.
    pub fn toggle_or_confirm(&mut self) -> Option<WheelChoice> {
        if self.open {
            self.open = false;
            return self.hovered.take().map(|i| SECTORS[i].0);
        }
        self.open = true;
        self.hovered = None;
        None
    }

    /// Draws the radial wheel overlay and returns any clicked sector.
    pub fn draw(&mut self, ctx: &egui::Context) -> Option<WheelChoice> {
        if !self.open {
            return None;
        }
        let full = ctx.content_rect();
        let center = full.center();
        let inner_r = 56.0_f32;
        let outer_r = 186.0_f32;
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        let clicked = ctx.input(|i| i.pointer.primary_clicked());
        let right_clicked = ctx.input(|i| i.pointer.secondary_clicked());

        self.hovered = pointer.and_then(|p| {
            let d = p - center;
            let r = d.length();
            if r < inner_r * 0.85 || r > outer_r * 1.45 {
                return None;
            }
            Some(hover_index(d.y.atan2(d.x)))
        });

        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("radial_action_wheel"),
        ));
        painter.rect_filled(full, 0.0, BACKDROP);

        let step = sector_step();
        for (i, &(_, title, _)) in SECTORS.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let a0 = -FRAC_PI_2 + (i as f32 - 0.5) * step;
            let a1 = a0 + step;
            let hot = self.hovered == Some(i);
            let poly = wedge_polygon(center, inner_r + 3.0, outer_r, a0 + 0.025, a1 - 0.025, 10);
            let stroke = Stroke::new(
                if hot { 2.0 } else { 1.0 },
                if hot { ACCENT } else { RING_STROKE },
            );
            painter.add(Shape::convex_polygon(
                poly,
                if hot { RING_HOVER } else { RING_FILL },
                stroke,
            ));
            let mid = 0.5 * (a0 + a1);
            let label_pos = center + Vec2::new(mid.cos(), mid.sin()) * (0.5 * (inner_r + outer_r));
            painter.text(
                label_pos,
                Align2::CENTER_CENTER,
                title,
                FontId::proportional(if hot { 14.0 } else { 13.0 }),
                if hot { ACCENT } else { TEXT_MAIN },
            );
        }

        // Centre hub showing description of the hovered sector (or close hint).
        painter.circle_filled(center, inner_r, HUB_FILL);
        painter.circle_stroke(center, inner_r, Stroke::new(1.5, RING_STROKE));
        if let Some(i) = self.hovered {
            painter.text(
                center - Vec2::new(0.0, 9.0),
                Align2::CENTER_CENTER,
                SECTORS[i].1,
                FontId::proportional(13.0),
                ACCENT,
            );
            painter.text(
                center + Vec2::new(0.0, 10.0),
                Align2::CENTER_CENTER,
                SECTORS[i].2,
                FontId::proportional(10.0),
                TEXT_DIM,
            );
        } else {
            painter.text(
                center - Vec2::new(0.0, 7.0),
                Align2::CENTER_CENTER,
                "Actions",
                FontId::proportional(13.0),
                TEXT_MAIN,
            );
            painter.text(
                center + Vec2::new(0.0, 10.0),
                Align2::CENTER_CENTER,
                "Click / Tab",
                FontId::proportional(10.5),
                TEXT_DIM,
            );
        }

        if right_clicked {
            self.open = false;
            return None;
        }
        if clicked {
            self.open = false;
            return self.hovered.map(|i| SECTORS[i].0);
        }
        None
    }
}

fn wedge_polygon(center: Pos2, r0: f32, r1: f32, a0: f32, a1: f32, segs: usize) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity((segs + 1) * 2);
    for k in 0..=segs {
        #[allow(clippy::cast_precision_loss)]
        let a = a0 + (a1 - a0) * (k as f32) / (segs as f32);
        pts.push(center + Vec2::new(a.cos(), a.sin()) * r1);
    }
    for k in (0..=segs).rev() {
        #[allow(clippy::cast_precision_loss)]
        let a = a0 + (a1 - a0) * (k as f32) / (segs as f32);
        pts.push(center + Vec2::new(a.cos(), a.sin()) * r0);
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawn_wedges_match_the_hover_sectors() {
        // LAWS 4: what is drawn is what is clicked. The drawn wedges span
        // the full circle at one step, every drawn midpoint hovers as its
        // own sector, and drawn boundaries coincide with hover boundaries.
        #[allow(clippy::cast_precision_loss)] // sector count is exact in f32
        let expect = TAU / SECTORS.len() as f32;
        assert!(
            (sector_step() - expect).abs() < 1e-6,
            "drawn step {} rad vs full-circle {} rad (TAU/7)",
            sector_step(),
            expect
        );
        for i in 0..SECTORS.len() {
            #[allow(clippy::cast_precision_loss)]
            let fi = i as f32;
            // Drawn wedge i spans [-pi/2 + (i-0.5)*step, -pi/2 + (i+0.5)*step]
            // (see the draw loop's a0): its midpoint is -pi/2 + i*step.
            let mid = -FRAC_PI_2 + fi * sector_step();
            assert_eq!(hover_index(mid), i, "sector {i} drawn midpoint");
            let lo = mid - 0.5 * sector_step() + 1e-3;
            let hi = mid + 0.5 * sector_step() - 1e-3;
            assert_eq!(hover_index(lo), i, "sector {i} low boundary");
            assert_eq!(hover_index(hi), i, "sector {i} high boundary");
        }
    }
}
