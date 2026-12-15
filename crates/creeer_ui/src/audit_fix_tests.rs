//! Audit m29/m30 regressions (audit-render-audio-ui): plates and strips stay on a small
//! screen, the legend bar fits a narrow window, and the perf overlay stays finite on
//! degenerate stats. Headless `Context::run` at fixed screen sizes (points).

use crate::paint::{self, Row};
use crate::theme::TEXT;
use creeer_core::TimingStats;
use egui::{RawInput, Rect, pos2, vec2};
use std::time::Duration;

fn screen_input(w: f32, h: f32) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h))),
        ..Default::default()
    }
}

fn long_row() -> Row<'static> {
    Row {
        key: Some("E"),
        text: "a long prompt that keeps going and going until it runs past the edge",
        colour: TEXT,
        size: 15.0,
    }
}

fn within(test: &str, rect: Rect, screen: Rect, clip: Rect) {
    assert!(
        rect.min.x >= screen.min.x
            && rect.min.y >= screen.min.y
            && rect.max.x <= screen.max.x
            && rect.max.y <= screen.max.y,
        "{test}: rect {rect:?} outside screen {screen:?} (painter clip {clip:?})"
    );
}

/// m29: one strip row wider than `most` must not overflow the screen at 320 pt wide.
#[test]
fn strip_row_wider_than_most_stays_on_screen() {
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 240.0));
    let ctx = egui::Context::default();
    let mut taken = Rect::ZERO;
    let mut clip = Rect::ZERO;
    let _ = ctx.run_ui(screen_input(320.0, 240.0), |ctx| {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("audit_strips"),
        ));
        clip = painter.clip_rect();
        // The crosshair caller's floor for `most` at this width (audited caller).
        taken = paint::strips(&painter, pos2(160.0, 232.0), &[long_row()], 240.0);
    });
    within("strips", taken, screen, clip);
}

/// m29: a plate sized to a long line must be capped to the screen at 320 pt wide.
#[test]
fn long_plate_stays_on_screen() {
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 240.0));
    let ctx = egui::Context::default();
    let mut drawn = Rect::ZERO;
    let mut clip = Rect::ZERO;
    let _ = ctx.run_ui(screen_input(320.0, 240.0), |ctx| {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("audit_plate"),
        ));
        clip = painter.clip_rect();
        drawn = paint::plate_at(
            &painter,
            (egui::Align2::CENTER_BOTTOM, pos2(160.0, 232.0)),
            &[long_row()],
        );
    });
    within("plate_at", drawn, screen, clip);
}

/// m29 (shipped sizes unchanged): at 800 pt a short plate keeps its anchor corner.
#[test]
fn short_plate_at_normal_size_keeps_its_corner() {
    let ctx = egui::Context::default();
    let mut drawn = Rect::ZERO;
    let _ = ctx.run_ui(screen_input(800.0, 600.0), |ctx| {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("audit_plate_normal"),
        ));
        let row = Row {
            key: None,
            text: "short",
            colour: TEXT,
            size: 15.0,
        };
        drawn = paint::plate_at(&painter, (egui::Align2::LEFT_TOP, pos2(12.0, 12.0)), &[row]);
    });
    assert_eq!(drawn.min, pos2(12.0, 12.0), "normal plate moved: {drawn:?}");
}

/// m29: the 260 pt legend bar's painted rects stay on a 240 pt wide screen.
#[test]
fn legend_bar_stays_on_a_narrow_screen() {
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(240.0, 200.0));
    let heatmap = creeer_render::Heatmap {
        min: 0.0,
        max: 100.0,
        palette: creeer_render::Palette::Sequential,
    };
    let ctx = egui::Context::default();
    // Two frames: an anchored window sizes to its content on the first frame.
    let mut output = None;
    for _ in 0..2 {
        output = Some(ctx.run_ui(screen_input(240.0, 200.0), |ctx| {
            crate::legend::heatmap_legend(ctx, &heatmap, "Heat", "C");
        }));
    }
    let output = output.expect("ran");
    for clipped in &output.shapes {
        if let egui::Shape::Rect(rect) = &clipped.shape {
            within("legend", rect.rect, screen, rect.rect);
        }
    }
}

fn painted_text(output: &egui::FullOutput) -> String {
    let mut text = String::new();
    for clipped in &output.shapes {
        if let egui::Shape::Text(text_shape) = &clipped.shape {
            text.push_str(&text_shape.galley.job.text);
            text.push(' ');
        }
    }
    text
}

fn zero_stats() -> TimingStats {
    let mut stats = TimingStats::new(4);
    stats.push(Duration::ZERO);
    stats.push(Duration::ZERO);
    stats
}

/// m30: zero frame samples and a zero tick rate print no `inf`/`NaN`.
#[test]
fn perf_window_handles_zero_stats() {
    let frames = zero_stats();
    let ticks = TimingStats::new(4);
    let info = crate::perf::PerfInfo {
        frame_times: &frames,
        tick_times: &ticks,
        tick_rate_hz: 0,
        tick: 7,
        adapter: "test adapter",
    };
    let ctx = egui::Context::default();
    let mut output = None;
    for _ in 0..2 {
        output = Some(ctx.run_ui(screen_input(800.0, 600.0), |ctx| {
            crate::perf::perf_window(ctx, &info);
        }));
    }
    let output = output.expect("ran");
    let text = painted_text(&output);
    assert!(!text.contains("inf"), "perf text has inf: {text}");
    assert!(!text.contains("NaN"), "perf text has NaN: {text}");
}
