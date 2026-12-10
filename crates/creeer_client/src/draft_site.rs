//! Site staking, Litematica-style 3D chalk guides, and sheet cycling (G3.0, ADR-0044).

use crate::bindings::{Action, Bindings};
use crate::draft_snap::slot_filled_in;
use crate::draft_ui::DraftPad;
use crate::measure::MeasureTape;
use creeer_building::draft::WorldSlot;
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_render::{Camera, DebugLines};
use creeer_server::client::Connection;
use creeer_ui::egui;
use creeer_ui::paint::{self, Row};
use creeer_ui::theme::{BODY, TEXT};
use std::f64::consts::PI;

const STAKE_REACH: f64 = 14.0;
const YAW_STEP: f64 = PI / 12.0; // 15°
const FINE_YAW_STEP: f64 = PI / 90.0; // 2°
const LIFT_STEP: f64 = 0.05;

/// A Folio pinned at a 3D world pose on the planet.
#[derive(Clone, Debug)]
pub struct StakedFolio {
    pub origin: Frame64,
    /// `None` = show all sheets; `Some(i)` = show sheet `i` only.
    pub active_sheet: Option<usize>,
    pub snapping: bool,
}

/// Combined G3.0 drafting, site staking, and measuring-tape state owned by `PlanetView`.
#[derive(Debug, Default)]
pub struct Drafting {
    pub pad: DraftPad,
    pub staked: Option<StakedFolio>,
    pub staking: bool,
    /// Scroll offset (rad) from the captured anchor direction, and lift (m): reset for
    /// every stake, so yesterday's dialled yaw/lift never leak into the next session.
    stake_yaw: f64,
    stake_lift: f64,
    /// The absolute folio +X direction captured when staking starts (from the first
    /// aim's horizon-projected forward): the wheel turns from here, so panning the view
    /// afterwards does not rotate the preview by the pan.
    stake_anchor: Option<DVec3>,
    stake_preview: Option<Frame64>,
    pub measure: MeasureTape,
    /// Slot `(sheet, member)` currently targeted for snapping this frame.
    pub highlighted: Option<(usize, usize)>,
    /// Slot `(sheet, member)` the held part is engaged with (the jig engaged): held until
    /// steered/turned away past the release, so converging into the slot never drops the
    /// guide (`draft_snap::snap_hold`).
    pub engaged: Option<(usize, usize)>,
    /// Which end the engaged part was brought from for its overhang flush (+1 = flush at
    /// the slot start, -1 = at its end, 0 = no overhang chosen): remembered at capture, as
    /// a jig seat does not change its mind mid-travel — rederiving it from the guided
    /// centre each frame flipped the target by the full overhang (`draft_snap`).
    pub engaged_flush_sign: f64,
    /// The pad revision the engagement was captured at: a Folio edit that renumbers
    /// members renames this slot, so the engagement is released when it no longer matches.
    pub engaged_revision: u64,
}

impl Drafting {
    /// Resets the staking controls (yaw offset, lift, captured anchor) for a fresh stake.
    fn reset_stake_controls(&mut self) {
        self.stake_yaw = 0.0;
        self.stake_lift = 0.0;
        self.stake_anchor = None;
    }

    /// Handles G3.0 drafting/staking/measuring actions (`bindings.rs`). Returns whether handled.
    pub fn act(&mut self, action: Action) -> bool {
        match action {
            Action::DraftPad => self.toggle_pad(),
            Action::StakeFolio => self.toggle_stake(),
            Action::PrevSheet => self.cycle_sheet(-1),
            Action::NextSheet => self.cycle_sheet(1),
            Action::Measure => self.measure.toggle(),
            _ => return false,
        }
        true
    }

    /// Toggles the 2D white-paper drafting pad (`N`).
    pub fn toggle_pad(&mut self) {
        self.pad.open = !self.pad.open;
        if self.pad.open {
            self.staking = false;
            self.stake_preview = None;
            self.reset_stake_controls();
        }
    }

    /// Toggles staking mode (`L`): aim on site and click to pin the current Folio.
    pub fn toggle_stake(&mut self) {
        if self.staking {
            self.staking = false;
            self.stake_preview = None;
            self.reset_stake_controls();
        } else {
            self.staking = true;
            self.pad.open = false;
            self.reset_stake_controls();
        }
    }

    /// Clears any staked Folio from the site.
    pub fn clear_stake(&mut self) {
        self.staked = None;
        self.staking = false;
        self.stake_preview = None;
        self.reset_stake_controls();
        self.engaged = None;
        self.engaged_flush_sign = 0.0;
        self.highlighted = None;
    }

    /// Cycles the visible sheet filter (`,` / `.`): `All` → Sheet 0 → Sheet 1 → … → `All`.
    pub fn cycle_sheet(&mut self, dir: i32) {
        let Some(staked) = &mut self.staked else {
            return;
        };
        let n = self.pad.folio.sheets.len();
        if n == 0 {
            staked.active_sheet = None;
            return;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        let total = (n + 1) as i32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        let cur = match staked.active_sheet {
            None => 0,
            Some(i) => (i + 1) as i32,
        };
        let next = (cur + dir).rem_euclid(total);
        #[allow(clippy::cast_sign_loss)]
        {
            staked.active_sheet = if next == 0 {
                None
            } else {
                Some((next - 1) as usize)
            };
        }
    }

    /// Scroll wheel while staking rotates the Folio (`15°`, `Ctrl` `2°`) or lifts (`Shift` `5 cm`).
    pub fn wheel(&mut self, notches: f64, fine: bool, shift: bool) -> bool {
        if !self.staking {
            return false;
        }
        if shift {
            self.stake_lift = (self.stake_lift + notches * LIFT_STEP).clamp(-2.0, 4.0);
        } else {
            let step = if fine { FINE_YAW_STEP } else { YAW_STEP };
            self.stake_yaw = (self.stake_yaw + notches * step).rem_euclid(2.0 * PI);
        }
        true
    }

    /// The stake preview for the camera's aim right now: re-aimed at click time (as the
    /// measuring tape does), never last frame's cached preview — in fly mode `update`
    /// may not have run, and a scroll in the same frame batch must count.
    fn fresh_stake_preview(
        &mut self,
        camera: &Camera,
        connection: &Connection,
    ) -> Option<Frame64> {
        let hit = connection.aim(camera.position, camera.forward(), STAKE_REACH)?;
        // Capture the absolute folio direction once, from this first aim: later pans
        // move the aim point but must not rotate the dialled-in orientation.
        if self.stake_anchor.is_none() {
            self.stake_anchor = Some(stake_anchor_at(hit.point, camera.forward()));
        }
        let anchor = self.stake_anchor.unwrap_or(DVec3::X);
        Some(horizon_frame_at(
            hit.point,
            anchor,
            self.stake_yaw,
            self.stake_lift,
        ))
    }

    /// Left click in world: confirms stake or measuring point if active.
    pub fn click(&mut self, camera: &Camera, connection: &Connection) -> bool {
        if self.staking {
            if let Some(origin) = self.fresh_stake_preview(camera, connection) {
                let sheet = self.staked.as_ref().and_then(|s| s.active_sheet);
                self.staked = Some(StakedFolio {
                    origin,
                    active_sheet: sheet,
                    snapping: true,
                });
                self.staking = false;
                self.stake_preview = None;
                self.reset_stake_controls();
            }
            return true;
        }
        self.measure.click(camera, connection)
    }

    /// Right click in world: cancels staking or measuring tape.
    pub fn cancel(&mut self) -> bool {
        if self.staking {
            self.staking = false;
            self.stake_preview = None;
            self.reset_stake_controls();
            return true;
        }
        self.measure.cancel()
    }

    /// Updates staking preview and measuring tape each frame.
    pub fn update(&mut self, camera: &Camera, connection: &Connection) {
        self.highlighted = None;
        // A Folio edit since capture renumbers the raw member indices the engagement
        // holds: release it rather than guiding into the neighbouring member.
        if self.engaged.is_some() && self.engaged_revision != self.pad.revision() {
            self.clear_engaged();
        }
        if self.pad.request_stake {
            self.pad.request_stake = false;
            self.staking = true;
            self.reset_stake_controls();
        }
        if self.pad.request_clear_stake {
            self.pad.request_clear_stake = false;
            self.clear_stake();
        }
        if self.staking {
            self.stake_preview = self.fresh_stake_preview(camera, connection);
        }
        self.measure.update(camera, connection);
    }

    /// Currently visible 3D [`WorldSlot`]s from the staked Folio.
    pub fn visible_slots(&self) -> Vec<WorldSlot> {
        let Some(staked) = &self.staked else {
            return Vec::new();
        };
        let sheet = staked
            .active_sheet
            .filter(|&i| i < self.pad.folio.sheets.len());
        self.pad.folio.world_slots(staked.origin, sheet)
    }

    /// Draws staked (or previewed) chalk-white / charcoal-ink site guides and measuring tape.
    pub fn draw_world(&self, lines: &mut DebugLines, connection: &Connection) {
        if let Some(origin) = self.stake_preview.filter(|_| self.staking) {
            let slots = self.pad.folio.world_slots(origin, None);
            draw_origin_axes(lines, origin);
            for slot in &slots {
                draw_slot_wireframe(lines, slot, [0.95, 0.92, 0.72, 0.85]);
            }
        } else if let Some(staked) = &self.staked {
            draw_origin_axes(lines, staked.origin);
            let poses = connection.poses();
            for slot in self.visible_slots() {
                let id = (slot.sheet, slot.member);
                let color = if self.highlighted == Some(id) || self.engaged == Some(id) {
                    [0.98, 0.88, 0.42, 1.0]
                } else if slot_filled_in(&slot, &connection.kinds, &poses, None) {
                    [0.42, 0.78, 0.48, 0.45]
                } else {
                    [0.93, 0.92, 0.88, 0.78]
                };
                draw_slot_wireframe(lines, &slot, color);
            }
        }
        self.measure.draw(lines);
    }

    /// Draws compact HUD status strips for staking, active Folio sheet, and measuring tape.
    /// `below_hint` shifts the strip beneath `hud::first_hint` while the controls hint is visible.
    pub fn draw_hud(&self, ctx: &egui::Context, bindings: &Bindings, below_hint: bool) {
        let mut rows: Vec<(Option<String>, String)> = Vec::new();
        if self.staking {
            rows.push((
                Some("Click".into()),
                format!(
                    "Stake \"{}\" (Scroll: turn, Shift+Scroll: height, Right click: cancel)",
                    self.pad.folio.name
                ),
            ));
        } else if let Some(staked) = &self.staked {
            let sheet_text = match staked
                .active_sheet
                .and_then(|i| self.pad.folio.sheets.get(i))
            {
                Some(s) => format!("{} ({:+.2}m)", s.name, s.offset),
                None => format!("All {} sheets", self.pad.folio.sheets.len()),
            };
            let prev = bindings.name(Action::PrevSheet);
            let next = bindings.name(Action::NextSheet);
            let stake = bindings.name(Action::StakeFolio);
            rows.push((
                Some(format!("{prev}/{next}")),
                format!(
                    "Folio \"{}\" · {sheet_text} · {stake}: move",
                    self.pad.folio.name
                ),
            ));
        }
        if self.measure.active {
            let txt = match self.measure.reading() {
                Some(r) => format!(
                    "Tape: {:.2} m  (horiz {:.2} m, vert {:+.2} m){}",
                    r.total,
                    r.horizontal,
                    r.vertical,
                    if self.measure.locked { " [locked]" } else { "" }
                ),
                None => "Tape: click Point A to measure".into(),
            };
            rows.push((Some(bindings.name(Action::Measure)), txt));
        }
        if rows.is_empty() {
            return;
        }
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("drafting_hud"),
        ));
        let built: Vec<Row<'_>> = rows
            .iter()
            .map(|(k, t)| Row {
                key: k.as_deref(),
                text: t.as_str(),
                colour: TEXT,
                size: BODY,
            })
            .collect();
        // `paint::strip` anchors its bottom-middle at `top`, so keep >= 48 px from the top edge
        // (and 100 px when `hud::first_hint` occupies y = 18..56).
        let y = if below_hint { 100.0 } else { 48.0 };
        let top = ctx.content_rect().center_top() + egui::vec2(0.0, y);
        paint::strip(&painter, top, &built);
    }
}

/// The absolute folio +X direction at `point` for a view `forward`: the forward
/// projected onto the planet horizon there (captured once when staking starts, so
/// later pans do not rotate the preview; near-vertical aims fall back to an arbitrary
/// horizon direction, captured once and therefore stable).
fn stake_anchor_at(point: DVec3, forward: DVec3) -> DVec3 {
    let up = point.normalize_or(DVec3::Y);
    (forward - up * forward.dot(up))
        .try_normalize()
        .unwrap_or_else(|| up.any_orthonormal_vector())
}

/// Builds a planet-horizon `Frame64` at `point + up * lift` whose +X is the captured
/// `anchor` direction turned by the wheel `yaw` offset about the local up.
fn horizon_frame_at(point: DVec3, anchor: DVec3, yaw: f64, lift: f64) -> Frame64 {
    let up = point.normalize_or(DVec3::Y);
    let base_x = (anchor - up * anchor.dot(up))
        .try_normalize()
        .unwrap_or_else(|| up.any_orthonormal_vector());
    let x = (DQuat::from_axis_angle(up, yaw) * base_x).normalize();
    let z = x.cross(up).normalize();
    let rot = DQuat::from_mat3(&DMat3::from_cols(x, up, z)).normalize();
    Frame64::new(point + up * lift, rot)
}

fn draw_origin_axes(lines: &mut DebugLines, origin: Frame64) {
    let p = origin.position;
    lines.line(
        p,
        p + origin.rotation * DVec3::X * 0.35,
        [0.85, 0.32, 0.28, 0.9],
    );
    lines.line(
        p,
        p + origin.rotation * DVec3::Y * 0.35,
        [0.32, 0.78, 0.38, 0.9],
    );
    lines.line(
        p,
        p + origin.rotation * DVec3::Z * 0.35,
        [0.30, 0.55, 0.90, 0.9],
    );
}

fn draw_slot_wireframe(lines: &mut DebugLines, slot: &WorldSlot, color: [f32; 4]) {
    let c = slot.corners();
    const EDGES: [(usize, usize); 12] = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (a, b) in EDGES {
        lines.line(c[a], c[b], color);
    }
}

#[cfg(test)]
#[path = "draft_site_tests.rs"]
mod tests;
