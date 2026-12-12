//! Site staking, Litematica-style 3D chalk guides, and sheet cycling (G3.0, ADR-0044).

mod draw;

use crate::bindings::{Action, Bindings};
use crate::draft_snap_geom::slot_filled_in;
use crate::draft_ui::DraftPad;
use crate::measure::MeasureTape;
use creeer_building::draft::WorldSlot;
use creeer_math::Frame64;
use creeer_math::glam::DVec3;
use creeer_render::{Camera, DebugLines};
use creeer_server::client::Connection;
use creeer_ui::egui;
use creeer_ui::paint::{self, Row};
use creeer_ui::theme::{BODY, TEXT};
use draw::{draw_origin_axes, draw_slot_wireframe};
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
    /// Yaw (rad) dialled in with the wheel, turned about the local up from the
    /// direction captured at the stake's first aim (`stake_dir`); never re-derived
    /// from the live camera, so panning translates the folio without rotating it.
    stake_yaw: f64,
    /// The folio's `+X` direction (m: a unit vector) when staking began: the view
    /// direction at the first aim, or the pinned folio's own `+X` when re-staking to
    /// move it. `None` until the first aim of a stake.
    stake_dir: Option<DVec3>,
    stake_lift: f64,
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
    /// World slots built for one `(revision, origin, sheet filter)`, shared between
    /// the per-frame draw and the jig (`draft_slots`): rebuilding them (and cloning
    /// every part name) several times a frame was pure waste on a large folio.
    pub(crate) slots_cache: SlotsCache,
}

/// The world-slot cache's key and value: `(folio revision, stake origin, sheet
/// filter)` and the slots built for it, shared between draw and jig.
type SlotsCache =
    std::cell::RefCell<Option<(u64, Frame64, Option<usize>, std::sync::Arc<Vec<WorldSlot>>)>>;

impl Drafting {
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
        if self.pad.open && self.staking {
            self.staking = false;
            self.reset_stake_controls();
        }
    }

    /// Toggles staking mode (`L`): aim on site and click to pin the current Folio.
    pub fn toggle_stake(&mut self) {
        if self.staking {
            self.staking = false;
            self.reset_stake_controls();
        } else {
            self.enter_staking();
        }
    }

    /// Begins staking with fresh controls: no dialled yaw or lift leaks in from the
    /// last stake. A folio already staked lends its pinned `+X` as the reference
    /// direction, so re-staking to move it keeps the yaw it was pinned at; with none
    /// staked the first aim captures the reference from the view.
    fn enter_staking(&mut self) {
        self.staking = true;
        self.pad.open = false;
        self.reset_stake_controls();
        if let Some(staked) = &self.staked {
            self.stake_dir = Some(staked.origin.rotation * DVec3::X);
        }
    }

    /// Forgets the dialled yaw, lift and preview: they belong to one stake only.
    fn reset_stake_controls(&mut self) {
        self.stake_yaw = 0.0;
        self.stake_dir = None;
        self.stake_lift = 0.0;
        self.stake_preview = None;
    }

    /// Clears any staked Folio from the site.
    pub fn clear_stake(&mut self) {
        self.staked = None;
        self.staking = false;
        self.reset_stake_controls();
        self.clear_engaged();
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

    /// Left click in world: confirms stake or measuring point if active. The stake
    /// pins the frame recomputed from this click's camera (as the measuring tape
    /// re-aims), never a cached preview: what pins is where the crosshair is now.
    pub fn click(&mut self, camera: &Camera, connection: &Connection) -> bool {
        if self.staking {
            if let Some(origin) = self.stake_frame_now(camera, connection) {
                let sheet = self.staked.as_ref().and_then(|s| s.active_sheet);
                self.staked = Some(StakedFolio {
                    origin,
                    active_sheet: sheet,
                    snapping: true,
                });
                self.staking = false;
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
            if !self.staking {
                self.enter_staking();
            }
        }
        if self.pad.request_clear_stake {
            self.pad.request_clear_stake = false;
            self.clear_stake();
        }
        if self.staking {
            self.stake_preview = self.stake_frame_now(camera, connection);
        }
        self.measure.update(camera, connection);
    }

    /// The stake frame for the crosshair now: where the camera ray meets the ground
    /// (a body under the crosshair stakes the folio on the ground beneath it), at the
    /// captured yaw the player dialled in, settled onto the highest ground under its
    /// footprint plus the wheel lift. The first aim of a stake captures the yaw
    /// reference from the view direction there.
    fn stake_frame_now(&mut self, camera: &Camera, connection: &Connection) -> Option<Frame64> {
        let hit = connection.aim(camera.position, camera.forward(), STAKE_REACH)?;
        let anchor = match (hit.body, connection.terrain()) {
            (Some(_), Some(terrain)) => {
                crate::draft_stake::ground_below(hit.point, terrain).unwrap_or(hit.point)
            }
            _ => hit.point,
        };
        let up = anchor.normalize_or(DVec3::Y);
        if self.stake_dir.is_none() {
            let forward = camera.forward();
            self.stake_dir = Some(
                (forward - up * forward.dot(up))
                    .try_normalize()
                    .unwrap_or_else(|| up.any_orthonormal_vector()),
            );
        }
        let dir = self.stake_dir.unwrap_or(DVec3::X);
        let base = crate::draft_stake::stake_frame(anchor, dir, self.stake_yaw);
        let settle = connection.terrain().map_or(0.0, |terrain| {
            let slots = self.pad.folio.world_slots(base, None);
            crate::draft_stake::settle_lift(base, &slots, terrain)
        });
        Some(Frame64::new(
            base.position + up * (settle + self.stake_lift),
            base.rotation,
        ))
    }

    /// Draws staked (or previewed) chalk-white / charcoal-ink site guides and measuring tape.
    pub fn draw_world(&self, lines: &mut DebugLines, connection: &Connection) {
        if let Some(origin) = self.stake_preview.filter(|_| self.staking) {
            let slots = self.cached_slots(origin, None);
            draw_origin_axes(lines, origin);
            for slot in slots.iter() {
                draw_slot_wireframe(lines, slot, [0.95, 0.92, 0.72, 0.85]);
            }
        } else if let Some(staked) = &self.staked {
            draw_origin_axes(lines, staked.origin);
            let poses = connection.poses();
            let sheet = staked
                .active_sheet
                .filter(|&i| i < self.pad.folio.sheets.len());
            let slots = self.cached_slots(staked.origin, sheet);
            for slot in slots.iter() {
                let id = (slot.sheet, slot.member);
                let color = if self.highlighted == Some(id) || self.engaged == Some(id) {
                    [0.98, 0.88, 0.42, 1.0]
                } else if slot_filled_in(slot, &connection.kinds, &poses, None) {
                    [0.42, 0.78, 0.48, 0.45]
                } else {
                    [0.93, 0.92, 0.88, 0.78]
                };
                draw_slot_wireframe(lines, slot, color);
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

#[cfg(test)]
#[path = "draft_site_tests.rs"]
mod tests;
