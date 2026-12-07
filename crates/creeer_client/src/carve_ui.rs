//! Interactive close-up wood carving jig UI (G3.1 Stage 2, ADR-0045):
//! clamp a sawn spruce wooden slab with your scribed 2D paper outline, manually saw off corners,
//! pare tooth gullets with a chisel, and bore the centre shaft hole with an auger.
//! Your real cut path shapes the final extruded 3D mesh and determines running efficiency.

use crate::carve_draw::{BENCH_EDGE, paint_bench};
use creeer_building::carve::{CarvePattern, CarveWorkpiece, PartKind};
use creeer_math::det;
use creeer_ui::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};

const BENCH_BG: Color32 = Color32::from_rgb(56, 42, 30);
const SAW_STEEL: Color32 = Color32::from_rgb(232, 236, 242);
const CHISEL_GOLD: Color32 = Color32::from_rgb(236, 192, 92);
const TEXT_LIGHT: Color32 = Color32::from_rgb(240, 234, 222);
const TEXT_DIM: Color32 = Color32::from_rgb(180, 168, 152);
const READY_GREEN: Color32 = Color32::from_rgb(96, 212, 126);

/// Active manual woodworking tool on the close-up carving jig.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CarveTool {
    #[default]
    Saw,
    Chisel,
    Auger,
}

/// Completed hand-carved wooden part ready to extrude into 3D and slip onto a shaft.
#[derive(Clone, Debug)]
pub struct CarvedPart {
    pub name: String,
    pub kind: PartKind,
    pub contour: Vec<[f32; 2]>,
    pub pitch_radius: f64,
    pub bore_radius: f64,
    pub thickness: f64,
    pub teeth: u16,
    pub efficiency: f64,
}

/// Interactive close-up carving jig state.
#[derive(Debug)]
pub struct CarveJig {
    pub open: bool,
    pub tool: CarveTool,
    /// Chisel blade width in metres (`0.010`, `0.018`, `0.028`).
    pub chisel_width: f64,
    pub workpiece: CarveWorkpiece,
    saw_drag: Option<[f64; 2]>,
    last_chisel: Option<[f64; 2]>,
    chips: Vec<([f64; 2], [f64; 2], f32)>,
    pub finished: Option<CarvedPart>,
    pub request_paper: bool,
}

impl Default for CarveJig {
    fn default() -> Self {
        Self {
            open: false,
            tool: CarveTool::Saw,
            chisel_width: 0.010,
            workpiece: CarveWorkpiece::from_pattern(CarvePattern::gear_guide(12)),
            saw_drag: None,
            last_chisel: None,
            chips: Vec::new(),
            finished: None,
            request_paper: false,
        }
    }
}

impl CarveJig {
    /// Opens the close-up jig with a fresh sawn wooden slab scribed with `pattern`.
    pub fn clamp_pattern(&mut self, pattern: CarvePattern) {
        self.workpiece = CarveWorkpiece::from_pattern(pattern);
        self.tool = CarveTool::Saw;
        self.saw_drag = None;
        self.last_chisel = None;
        self.chips.clear();
        self.open = true;
    }

    /// Renders the interactive close-up carving jig overlay when `self.open` is true.
    pub fn window(&mut self, ctx: &egui::Context, dt: f64) {
        if !self.open {
            return;
        }
        self.step_chips(dt);
        let full = ctx.content_rect();
        let bg = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new("carve_dim"),
        ));
        bg.rect_filled(full, 0.0, Color32::from_black_alpha(150));

        let w = (full.width() * 0.78).clamp(580.0, 1080.0);
        let h = (full.height() * 0.84).clamp(480.0, 820.0);
        let rect = Rect::from_center_size(full.center(), Vec2::new(w, h));
        egui::Area::new(egui::Id::new("carving_jig_bench"))
            .order(egui::Order::Middle)
            .fixed_pos(rect.left_top())
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(BENCH_BG)
                    .stroke(Stroke::new(2.0, BENCH_EDGE))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(w - 24.0);
                        self.top_bar(ui);
                        let canvas_h = (h - 104.0).max(320.0);
                        self.draw_bench(ui, Vec2::new(w - 24.0, canvas_h), dt);
                        self.bottom_bar(ui);
                    });
            });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let m = self.workpiece.metrics();
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "Carving Jig — {} ({:.0} cm slab)",
                    self.workpiece.pattern.name,
                    self.workpiece.blank_half * 200.0
                ))
                .color(TEXT_LIGHT)
                .strong()
                .size(14.5),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close (Esc)").clicked() {
                    self.open = false;
                }
                if ui.button("Back to Paper (N)").clicked() {
                    self.open = false;
                    self.request_paper = true;
                }
                if ui.button("Fresh Slab").clicked() {
                    let pat = self.workpiece.pattern.clone();
                    self.clamp_pattern(pat);
                }
                let eff_col = if m.ready { READY_GREEN } else { CHISEL_GOLD };
                ui.label(
                    egui::RichText::new(format!(
                        "Waste {:.0}% · Err {:.1} mm · Eff {:.0}% · Bore {:.0}%",
                        m.waste_pct,
                        m.rms_error_mm,
                        m.efficiency * 100.0,
                        self.workpiece.bore_progress * 100.0
                    ))
                    .color(eff_col),
                );
            });
        });
    }

    fn draw_bench(&mut self, ui: &mut egui::Ui, size: Vec2, dt: f64) {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let p = ui.painter_at(rect);
        let scale =
            f64::from(rect.width().min(rect.height())) * 0.38 / self.workpiece.blank_half.max(0.10);
        paint_bench(&p, rect, scale, &self.workpiece, &self.chips);

        let to_scr = |pt: [f64; 2]| -> Pos2 {
            let c = rect.center();
            #[allow(clippy::cast_possible_truncation)]
            Pos2::new(c.x + (pt[0] * scale) as f32, c.y - (pt[1] * scale) as f32)
        };
        let to_wood = |s: Pos2| -> [f64; 2] {
            let c = rect.center();
            [f64::from(s.x - c.x) / scale, f64::from(c.y - s.y) / scale]
        };

        let hover = resp.hover_pos().filter(|pos| rect.contains(*pos));
        match self.tool {
            CarveTool::Saw => {
                if resp.drag_started_by(egui::PointerButton::Primary)
                    && let Some(pos) = hover
                {
                    self.saw_drag = Some(to_wood(pos));
                }
                if let (Some(a), Some(pos)) = (self.saw_drag, hover) {
                    let b = to_wood(pos);
                    p.line_segment([to_scr(a), to_scr(b)], Stroke::new(2.2, SAW_STEEL));
                    if resp.drag_stopped_by(egui::PointerButton::Primary) {
                        if self.workpiece.apply_saw_cut(a, b) > 1e-6 {
                            let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
                            self.spawn_chips(mid, 10);
                        }
                        self.saw_drag = None;
                    }
                } else if resp.drag_stopped_by(egui::PointerButton::Primary) {
                    self.saw_drag = None;
                }
            }
            CarveTool::Chisel => {
                if let Some(pos) = hover {
                    #[allow(clippy::cast_possible_truncation)]
                    let cw = (self.chisel_width * scale * 0.5) as f32;
                    p.circle_stroke(pos, cw.max(4.0), Stroke::new(1.5, CHISEL_GOLD));
                    if resp.is_pointer_button_down_on() {
                        let cur = to_wood(pos);
                        let prev = self.last_chisel.unwrap_or(cur);
                        if self
                            .workpiece
                            .apply_chisel_stroke(prev, cur, self.chisel_width)
                            > 1e-7
                        {
                            self.spawn_chips(cur, 4);
                        }
                        self.last_chisel = Some(cur);
                    } else {
                        self.last_chisel = None;
                    }
                } else {
                    self.last_chisel = None;
                }
            }
            CarveTool::Auger => {
                if let Some(pos) = hover {
                    let wpt = to_wood(pos);
                    let on_bore =
                        det::hypot(wpt[0], wpt[1]) <= self.workpiece.pattern.bore_radius * 2.2;
                    #[allow(clippy::cast_possible_truncation)]
                    let bore_px = (self.workpiece.pattern.bore_radius * scale) as f32;
                    let col = if on_bore { READY_GREEN } else { CHISEL_GOLD };
                    p.circle_stroke(to_scr([0.0, 0.0]), bore_px + 4.0, Stroke::new(1.8, col));
                    if on_bore && resp.is_pointer_button_down_on() && self.workpiece.apply_auger(dt)
                    {
                        self.spawn_chips([0.0, 0.0], 2);
                    }
                }
            }
        }

        let tip = match self.tool {
            CarveTool::Saw => "Saw: drag straight lines across corners to slice off outer waste",
            CarveTool::Chisel => {
                "Chisel: drag along the scribed charcoal lines to pare teeth cleanly"
            }
            CarveTool::Auger => "Auger: hold over the centre crosshairs to bore the axle hole",
        };
        p.text(
            Pos2::new(rect.left() + 10.0, rect.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            tip,
            FontId::proportional(11.5),
            TEXT_DIM,
        );
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        let m = self.workpiece.metrics();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (tool, name) in [
                (CarveTool::Saw, "1. Hand Saw"),
                (CarveTool::Chisel, "2. Paring Chisel"),
                (CarveTool::Auger, "3. Hand Auger"),
            ] {
                if ui.selectable_label(self.tool == tool, name).clicked() {
                    self.tool = tool;
                    self.saw_drag = None;
                    self.last_chisel = None;
                }
            }
            if self.tool == CarveTool::Chisel {
                ui.separator();
                ui.label(egui::RichText::new("Blade:").color(TEXT_DIM));
                for (w, lbl) in [(0.006, "6mm"), (0.010, "10mm"), (0.022, "22mm")] {
                    if ui
                        .selectable_label((self.chisel_width - w).abs() < 1e-4, lbl)
                        .clicked()
                    {
                        self.chisel_width = w;
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if m.ready {
                    "Unclamp & Mount on Shaft"
                } else {
                    "Mount As-Is (Unfinished)"
                };
                let btn = egui::Button::new(
                    egui::RichText::new(label)
                        .color(if m.ready { READY_GREEN } else { TEXT_LIGHT })
                        .strong(),
                );
                if ui.add(btn).clicked() {
                    let pat = &self.workpiece.pattern;
                    self.finished = Some(CarvedPart {
                        name: pat.name.clone(),
                        kind: pat.kind,
                        contour: self.workpiece.carved_contour_f32(),
                        pitch_radius: pat.pitch_radius,
                        bore_radius: pat.bore_radius,
                        thickness: pat.thickness,
                        teeth: pat.symmetry.max(6),
                        efficiency: m.efficiency,
                    });
                    self.open = false;
                }
            });
        });
    }

    fn spawn_chips(&mut self, at: [f64; 2], count: usize) {
        let base =
            self.workpiece.saw_cuts * 17 + self.workpiece.chisel_strokes * 31 + self.chips.len();
        for k in 0..count {
            #[allow(clippy::cast_precision_loss)]
            let a = ((base + k * 7) as f64) * 1.618;
            let (s, c) = det::sin_cos(a);
            self.chips.push((at, [c * 0.14, s * 0.14], 1.0));
        }
        if self.chips.len() > 80 {
            self.chips.drain(0..(self.chips.len() - 80));
        }
    }

    fn step_chips(&mut self, dt: f64) {
        #[allow(clippy::cast_possible_truncation)]
        let d = (dt as f32) * 2.2;
        for (pos, vel, life) in &mut self.chips {
            pos[0] += vel[0] * dt;
            pos[1] += vel[1] * dt;
            vel[1] -= 0.25 * dt;
            *life -= d;
        }
        self.chips.retain(|(_, _, l)| *l > 0.0);
    }
}
