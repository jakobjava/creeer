//! The dedicated bench view (ADR 00XX): at a measured bench top, the camera
//! stands ~0.6 m overhead aiming through `planet_aim`. The wheel slides the
//! anchor along the top; the mouse looks slowly (x0.35, 0.15 s settle). Take
//! again, movement, or moving >0.5 m away exits without swallowing movement.
//! Camera and input only; the server holds `bench_stance` transiently.

use crate::planet_view::PlanetView;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::entity::{EntityId, Frame, Kind, Shape};
use creeer_net::interp::Pose;
use creeer_render::Camera;
use creeer_sim::bench_top::{BenchTop, bench_top, bench_top_box, bench_top_boxes};
use creeer_sim::reach;
use std::collections::BTreeSet;

const LOOK_SENS: f64 = 0.0025;
/// How long the look sensitivity and the camera blend take to settle (s).
const FADE: f64 = 0.15;
/// The sensitivity factor at the bench (step 4): a third of the walking pace.
const GAIN: f64 = 0.35;
/// How far the wheel slides the anchor per notch (m).
const SLIDE_STEP: f64 = 0.05;
/// How far about the anchor the mouse may look (rad yaw, pitch).
const LOOK_MAX: (f64, f64) = (0.7, 0.4);
/// Ending up this far (m) from where the stance was taken leaves the view:
/// the player has walked or been pushed away from the bench.
const AWAY: f64 = 0.5;

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Blend from this frame's live walking pose (0) to the bench pose (1).
/// Tracking live each frame avoids popping to a stale pose on exit (REVIEW #2).
fn blend_pose(live: (DVec3, DVec3), bench: (DVec3, DVec3), fade: f64) -> (DVec3, DVec3) {
    let s = smooth(fade);
    (
        live.0.lerp(bench.0, s),
        live.1.lerp(bench.1, s).normalize_or(bench.1),
    )
}

/// True past the blend midpoint, where the player's own body is hidden.
fn arrived(fade: f64) -> bool {
    smooth(fade) > 0.5
}

/// True if hands hold a tool, matching server `Carry::tool` (REVIEW #3):
/// a gripped/pieced look is made; missing look falls back to `hands_hold_item`.
fn holds_tool(look: Option<&creeer_net::message::ItemLook>, hands_hold_item: bool) -> bool {
    match look {
        Some(l) => l.grip.is_some() || !l.parts.is_empty(),
        None => hands_hold_item,
    }
}

/// Bench camera state: surface, slide, look offsets, fade, and stance anchor.
#[derive(Clone, Debug, Default)]
pub struct BenchCam {
    top: Option<BenchTop>,
    body: Option<EntityId>,
    slide: f64,
    look_yaw: f64,
    look_pitch: f64,
    /// 0 (walking camera) to 1 (bench camera), settled over [`FADE`] seconds.
    fade: f64,
    exiting: bool,
    /// The avatar's centre when the stance was taken (the stance anchor the
    /// [`AWAY`] exit is measured from).
    stance_centre: DVec3,
    /// The last server stance message this view has taken in.
    seq_seen: u64,
}

impl BenchCam {
    /// Whether the bench view is up (or on its way out).
    pub fn is_active(&self) -> bool {
        self.top.is_some()
    }

    /// Whether it is on its way out (blending back to the walking camera).
    pub fn exiting(&self) -> bool {
        self.exiting
    }

    /// The sensitivity factor now: walking pace easing to [`GAIN`] as the
    /// view settles in, and back out as it leaves.
    pub fn gain(&self) -> f64 {
        1.0 - (1.0 - GAIN) * smooth(self.fade)
    }

    /// The anchor the camera looks at: the stance point slid along the top.
    pub fn anchor(&self) -> Option<DVec3> {
        self.top.map(|t| t.point + t.tangent * self.slide)
    }

    /// Mouse motion about the anchor, at the bench sensitivity.
    pub fn look(&mut self, dx: f64, dy: f64) {
        if !self.is_active() || self.exiting {
            return;
        }
        let gain = LOOK_SENS * self.gain();
        self.look_yaw = (self.look_yaw - dx * gain).clamp(-LOOK_MAX.0, LOOK_MAX.0);
        self.look_pitch = (self.look_pitch - dy * gain).clamp(-LOOK_MAX.1, LOOK_MAX.1);
    }

    /// The wheel: slide the anchor along the measured top, clamped to where
    /// the surface actually runs. Returns whether it slid (the view is up).
    pub fn wheel(&mut self, notches: f64) -> bool {
        let Some(top) = self.top.as_ref().filter(|_| !self.exiting) else {
            return false;
        };
        self.slide = (self.slide + notches * SLIDE_STEP).clamp(top.span_min, top.span_max);
        true
    }

    /// Begins leaving: the camera blends back over [`FADE`] seconds.
    fn begin_exit(&mut self) {
        if self.is_active() && !self.exiting {
            self.exiting = true;
        }
    }

    /// The bench pose (position, forward) for `avatar_centre`, before the
    /// settle blend: the measured surface's own view, turned by the look
    /// offsets about the anchor.
    fn pose(&self, avatar_centre: DVec3) -> Option<(DVec3, DVec3)> {
        let top = self.top.as_ref()?;
        let (pos, fwd) = top.view_from(self.slide, avatar_centre);
        let turned = DQuat::from_axis_angle(top.up, self.look_yaw) * fwd;
        let right = turned.cross(top.up).try_normalize().unwrap_or(DVec3::X);
        let looked = DQuat::from_axis_angle(right, self.look_pitch) * turned;
        Some((pos, looked.normalize_or(-top.up)))
    }
}

/// World-space oriented boxes for unbroken rectangular members of `frame`
/// (matches `people_ground.rs` and `creeer_server`'s `bench_stance.rs`).
fn frame_boxes(
    frame: &Frame,
    pose: Pose,
    broken: Option<&BTreeSet<u32>>,
) -> Vec<(DVec3, DQuat, DVec3)> {
    frame
        .members
        .iter()
        .zip(&frame.radii)
        .enumerate()
        .filter_map(|(k, ([ai, bi], &r))| {
            if r <= 0.0 || u32::try_from(k).is_ok_and(|i| broken.is_some_and(|b| b.contains(&i))) {
                return None;
            }
            let (na, nb) = (
                frame.nodes.get(*ai as usize)?,
                frame.nodes.get(*bi as usize)?,
            );
            let ([hy, hz], y_local) = frame.boxes.get(k).copied().flatten()?;
            let (wa, wb) = (
                pose.position + pose.orientation * *na,
                pose.position + pose.orientation * *nb,
            );
            let along = wb - wa;
            let len = along.length();
            if len <= 1e-6 {
                return None;
            }
            let x = along / len;
            let yh = pose.orientation * y_local;
            let y = (yh - x * yh.dot(x))
                .try_normalize()
                .unwrap_or_else(|| x.any_orthonormal_vector());
            let rot = DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y)));
            Some((0.5 * (wa + wb), rot, DVec3::new(0.5 * len, hy, hz)))
        })
        .collect()
}

/// Measures `id`'s top surface at `point`, if it qualifies as a work surface.
pub(crate) fn measure_top(
    c: &creeer_server::Connection,
    id: EntityId,
    pose: Pose,
    point: DVec3,
    feet: DVec3,
    shoulders: DVec3,
) -> Option<BenchTop> {
    if let Some(solid) = c.solids.get(&id) {
        return bench_top(
            solid,
            pose.position,
            pose.orientation,
            point,
            feet,
            shoulders,
        );
    }
    match c.kinds.get(&id) {
        Some(Kind::Body(Shape::Box(half), _)) => bench_top_box(
            pose.position,
            pose.orientation,
            *half,
            point,
            feet,
            shoulders,
        ),
        Some(Kind::Structure(frame)) => {
            let boxes = frame_boxes(frame, pose, c.broken.get(&id));
            bench_top_boxes(&boxes, point, feet, shoulders)
        }
        _ => None,
    }
}

impl PlanetView {
    /// Share the stance's tool check with the input and inventory display.
    /// Before `ItemLook` arrives, `inventory.hands.word` comes from `kit::word` (`"tool"` for `Item::Made`).
    pub(crate) fn tool_in_hand(&self) -> bool {
        let c = &self.session.connection;
        holds_tool(
            c.own_carried()
                .and_then(|carried| c.items.get(&carried.load)),
            c.inventory.hands.as_ref().is_some_and(|h| h.word == "tool"),
        )
    }

    /// Enters the bench view if the aimed body measures as a work surface.
    pub fn try_enter_bench(&mut self, camera: &Camera) -> bool {
        use creeer_net::message::{Command, Target as NetTarget};
        if !self.walking || self.bench.is_active() || self.session.connection.fallen {
            return false;
        }
        let holding_tool = self.tool_in_hand();
        if self.carrying() && !holding_tool {
            return false;
        }
        let note = |this: &mut Self, msg: &str| {
            this.session.connection.noted = Some((msg.into(), std::time::Instant::now()));
        };
        let aimed = self.aimed_now(camera).and_then(|t| {
            let id = t
                .aimed
                .body
                .filter(|_| t.loose.is_none() && t.tree.is_none())?;
            let c = &self.session.connection;
            Some((t, id, c.avatar()?, c.poses().get(&id).copied()?))
        });
        let Some((target, id, avatar, pose)) = aimed else {
            if holding_tool {
                note(self, "Aim at a work surface to focus");
            }
            return false;
        };
        let c = &self.session.connection;
        let (centre, point) = (avatar.position, target.aimed.point);
        let up = centre.normalize();
        let feet = centre - up * creeer_sim::character::heights().0;
        let shoulders = reach::shoulders(centre, up);
        let top = target
            .in_reach
            .then(|| measure_top(c, id, pose, point, feet, shoulders))
            .flatten();
        let Some(top) = top else {
            let far = !target.in_reach
                || (point - reach::stooped(shoulders, up, point)).length() > reach::ARM;
            let near = feet + up * (shoulders - feet).dot(up) + (point - feet).reject_from(up);
            if far && measure_top(c, id, pose, point, feet, near).is_some() {
                note(self, "Step closer to focus");
            } else if holding_tool {
                note(self, "Aim at a work surface to focus");
            }
            return false;
        };
        self.bench.top = Some(top);
        self.bench.body = Some(id);
        self.bench.slide = 0.0;
        self.bench.look_yaw = 0.0;
        self.bench.look_pitch = 0.0;
        self.bench.fade = 0.0;
        self.bench.exiting = false;
        self.bench.stance_centre = centre;
        self.bench.seq_seen = c.stance_seq;
        let a = target.aimed;
        self.send(Command::Stance {
            target: NetTarget {
                body: a.body,
                at: a.point,
                seen: a.seen,
            },
            on: true,
        });
        true
    }

    /// Exits the bench view, blending out and clearing server stance.
    pub fn leave_bench(&mut self, _camera: &Camera) {
        use creeer_net::message::{Command, Target as NetTarget};
        if !self.bench.is_active() || self.bench.exiting {
            return;
        }
        self.bench.begin_exit();
        let (body, at) = (self.bench.body, self.bench.anchor());
        if let (Some(id), Some(at)) = (body, at) {
            self.send(Command::Stance {
                target: NetTarget {
                    body: Some(id),
                    at,
                    seen: self.session.connection.drawn_at(),
                },
                on: false,
            });
        }
    }

    /// Exits immediately without blending (m9) when walking ends.
    pub fn leave_bench_now(&mut self, camera: &Camera) {
        if !self.bench.is_active() {
            return;
        }
        if !self.bench.exiting {
            self.leave_bench(camera);
        }
        self.bench = BenchCam {
            seq_seen: self.bench.seq_seen,
            ..BenchCam::default()
        };
    }

    /// The wheel at the bench: slides the anchor along the top.
    pub fn bench_wheel(&mut self, notches: f64) -> bool {
        self.bench.wheel(notches)
    }

    /// Steps the bench camera toward `live` over [`FADE`]. Returns
    /// `Some(hide_own)` while active (hidden once [`arrived`]), else `None`.
    pub fn follow_bench(
        &mut self,
        camera: &mut Camera,
        dt: f64,
        live: (DVec3, DVec3),
    ) -> Option<bool> {
        if !self.bench.is_active() {
            return None;
        }
        // Confirm or exit from server stance updates; leave on fall or drift past AWAY.
        if self.session.connection.stance_seq != self.bench.seq_seen {
            self.bench.seq_seen = self.session.connection.stance_seq;
            match &self.session.connection.stance {
                Some(view) => {
                    self.bench.top = Some(BenchTop {
                        point: view.point,
                        up: view.up,
                        tangent: view.tangent,
                        area: 0.0,
                        span_min: view.span_min,
                        span_max: view.span_max,
                    });
                    self.bench.body = Some(view.body);
                    self.bench.slide = self.bench.slide.clamp(view.span_min, view.span_max);
                }
                None => self.bench.begin_exit(),
            }
        }
        let avatar = self.session.connection.avatar()?;
        let centre = avatar.position;
        if !self.bench.exiting
            && (self.session.connection.fallen
                || (centre - self.bench.stance_centre).length() > AWAY)
        {
            self.leave_bench(camera);
        }
        if self.bench.exiting {
            self.bench.fade -= dt / FADE;
            if self.bench.fade <= 0.0 {
                self.bench = BenchCam {
                    seq_seen: self.bench.seq_seen,
                    ..BenchCam::default()
                };
                return None;
            }
        } else {
            self.bench.fade = (self.bench.fade + dt / FADE).min(1.0);
        }
        let bench_pose = self.bench.pose(centre)?;
        let top_up = self.bench.top?.up;
        // One blend both ways: fade rises entering, falls leaving, and the
        // endpoint is always this frame's live walking pose (REVIEW #2).
        let (pos, fwd) = blend_pose(live, bench_pose, self.bench.fade);
        let fov = camera.fov_y;
        *camera = crate::planet_camera::place_up(pos, fwd, top_up);
        camera.fov_y = fov;
        Some(arrived(self.bench.fade))
    }
}

#[cfg(test)]
#[path = "bench_camera_tests.rs"]
mod tests;
