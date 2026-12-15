//! Performance overlay: frame rate, frame/tick time percentiles and a live graph.

use creeer_core::TimingStats;
use egui::Color32;
use egui_plot::{HLine, Line, Plot, PlotPoints};

const FRAME_COLOR: Color32 = Color32::from_rgb(90, 170, 255);
const TICK_COLOR: Color32 = Color32::from_rgb(255, 170, 60);
const BUDGET_COLOR: Color32 = Color32::from_rgb(220, 70, 70);

/// Everything the performance window shows.
#[derive(Debug)]
pub struct PerfInfo<'a> {
    /// Render frame durations (time between presented frames).
    pub frame_times: &'a TimingStats,
    /// Simulation tick durations (time spent inside one tick).
    pub tick_times: &'a TimingStats,
    /// Simulation ticks per second.
    pub tick_rate_hz: u32,
    /// Current simulation tick.
    pub tick: u64,
    /// GPU name and graphics backend.
    pub adapter: &'a str,
}

/// Frames per second from a mean frame time (ms), audit m30: 0 when there is no sample, the
/// mean is not positive and finite (all-zero samples on a coarse timer), or the rate itself
/// would not be finite. Shipped callers (non-zero samples) read exactly as before.
fn frames_per_second(mean_ms: Option<f64>) -> f64 {
    match mean_ms {
        Some(ms) if ms > 0.0 && ms.is_finite() => {
            let fps = 1000.0 / ms;
            if fps.is_finite() { fps } else { 0.0 }
        }
        _ => 0.0,
    }
}

/// One tick's budget in ms at `tick_rate_hz` ticks per second, audit m30: `None` at 0 Hz,
/// where `1000 / 0` would be infinite and poison both the label and the plot range.
fn tick_budget_ms(tick_rate_hz: u32) -> Option<f64> {
    (tick_rate_hz > 0).then(|| 1000.0 / f64::from(tick_rate_hz))
}

/// Draws the performance window.
pub fn perf_window(ctx: &egui::Context, info: &PerfInfo<'_>) {
    egui::Window::new("Performance")
        .default_pos([12.0, 12.0])
        .resizable(false)
        .show(ctx, |ui| {
            let fps = frames_per_second(info.frame_times.mean_ms());
            ui.label(format!("{fps:.0} FPS   ·   {}", info.adapter));
            ui.separator();

            egui::Grid::new("perf_grid").num_columns(4).show(ui, |ui| {
                ui.label("");
                ui.label("p50");
                ui.label("p99");
                ui.label("max");
                ui.end_row();
                stat_row(ui, "frame (ms)", info.frame_times, FRAME_COLOR);
                stat_row(ui, "tick (ms)", info.tick_times, TICK_COLOR);
            });

            let budget_ms = tick_budget_ms(info.tick_rate_hz);
            match budget_ms {
                Some(budget_ms) => ui.label(format!(
                    "tick {} at {} Hz · budget {budget_ms:.1} ms",
                    info.tick, info.tick_rate_hz
                )),
                None => ui.label(format!(
                    "tick {} at {} Hz · budget -",
                    info.tick, info.tick_rate_hz
                )),
            };

            let mut plot = Plot::new("frame_times")
                .height(110.0)
                .width(320.0)
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .include_y(0.0)
                .y_axis_label("ms");
            if let Some(budget_ms) = budget_ms {
                plot = plot.include_y(budget_ms * 1.2);
            }
            plot.show(ui, |plot| {
                plot.line(series("frame", info.frame_times).color(FRAME_COLOR));
                plot.line(series("tick", info.tick_times).color(TICK_COLOR));
                if let Some(budget_ms) = budget_ms {
                    plot.hline(HLine::new("tick budget", budget_ms).color(BUDGET_COLOR));
                }
            });
        });
}

fn stat_row(ui: &mut egui::Ui, label: &str, stats: &TimingStats, color: Color32) {
    ui.colored_label(color, label);
    for value in [
        stats.percentile_ms(50.0),
        stats.percentile_ms(99.0),
        stats.max_ms(),
    ] {
        ui.label(value.map_or_else(|| "-".to_owned(), |ms| format!("{ms:.2}")));
    }
    ui.end_row();
}

fn series<'a>(name: &str, stats: &TimingStats) -> Line<'a> {
    let points: PlotPoints<'a> = stats
        .samples_ms()
        .enumerate()
        .map(|(i, ms)| {
            #[allow(clippy::cast_precision_loss)] // a few hundred samples
            let x = i as f64;
            [x, ms]
        })
        .collect();
    Line::new(name, points)
}
