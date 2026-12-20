//! The dedicated bench view (ADR 00XX): while the stance at a measured bench
//! top is held, the camera leaves the boom and stands where a leaning player
//! stands — about 0.6 m over the surface, looking down at the stance anchor —
//! and the crosshair aims from there through the one aim path
//! (`planet_aim`), so a strike at the bench is judged exactly as anywhere
//! else. The wheel slides the anchor along the top; the mouse looks about
//! the anchor slowly (the research step-4 numbers: sensitivity x0.35,
//! smoothed over 0.15 s in and out). Take again, any movement key, or ending
//! up over half a metre from where the stance was taken leaves the view —
//! the movement itself is never swallowed. All of this is camera and input
//! only: the stance changes no physics (the server holds it as a transient
//! anchor, `creeer_server`'s `bench_stance`).

use crate::planet_view::PlanetView;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_render::Camera;
use creeer_sim::bench_top::{BenchTop, bench_top};
use creeer_sim::reach;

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

/// The camera pose `fade` of the way from the live walking pose to the bench
/// pose (both this frame's): at 0 exactly the live pose, at 1 exactly the
/// bench. Blending toward the live pose every frame (REVIEW #2) means the
/// fade-out lands wherever the boom/eyes are now — walking during the fade
/// moves the endpoint with the avatar, so there is no pop back to a stale
/// pose when the blend ends and the walking camera resumes.
fn blend_pose(live: (DVec3, DVec3), bench: (DVec3, DVec3), fade: f64) -> (DVec3, DVec3) {
    let s = smooth(fade);
    (
        live.0.lerp(bench.0, s),
        live.1.lerp(bench.1, s).normalize_or(bench.1),
    )
}

/// Whether the bench camera has arrived enough that the player's own body
/// should not be drawn (past the blend's midpoint): before that the camera
/// is still essentially the walking one, body and all.
fn arrived(fade: f64) -> bool {
    smooth(fade) > 0.5
}

/// Whether what the hands hold is a tool, as the client can tell it — aligned
/// with the server's `Carry::tool` (the held item is `Made`, REVIEW #3): a
/// made thing's look carries its pieces and its grip, either of which marks
/// it made; a look not yet arrived falls back to the server's inventory tell
/// (`hands_hold_item`: an item body is in the hands at all — a grabbed
/// physics body is not an item body, so it reads false there). A present
/// look that is neither gripped nor pieced is a single piece: a body.
fn holds_tool(look: Option<&creeer_net::message::ItemLook>, hands_hold_item: bool) -> bool {
    match look {
        Some(l) => l.grip.is_some() || !l.parts.is_empty(),
        None => hands_hold_item,
    }
}

/// The bench camera's state: the measured surface (predicted at entry from
/// the client's own measurement, then as the server confirms it), the slide
/// along its axis, the look offsets about the anchor, and the settle fades.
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

impl PlanetView {
    /// Share the stance's tool check with the input and inventory display.
    pub(crate) fn tool_in_hand(&self) -> bool {
        let c = &self.session.connection;
        holds_tool(
            c.own_carried()
                .and_then(|carried| c.items.get(&carried.load)),
            c.inventory.hands.as_ref().is_some_and(|h| h.word == "tool"),
        )
    }

    /// Takes the bench view if the crosshair's solid measures as a work
    /// surface from here ([`bench_top`], the server's own predicate): the
    /// view rises at once (predicted, as a grab is), the stance is asked of
    /// the server, and the server's word — told back as [`Stance`] — confirms
    /// or ends it. Hands holding a body refuse (a held tool is fine: see
    /// [`holds_tool`] for the client tell, aligned with the server's).
    /// Returns whether the view was taken.
    ///
    /// [`Stance`]: creeer_net::message::ServerMessage::Stance
    pub fn try_enter_bench(&mut self, camera: &Camera) -> bool {
        use creeer_net::message::{Command, Target as NetTarget};
        // Down, no predicted entry (m10): the server refuses it too, and the
        // round trip would only rise and fall back.
        if !self.walking || self.bench.is_active() || self.session.connection.fallen {
            return false;
        }
        let Some(target) = self.aimed_now(camera) else {
            return false;
        };
        let (Some(id), true, false, false) = (
            target.aimed.body,
            target.in_reach,
            target.loose.is_some(),
            target.tree.is_some(),
        ) else {
            return false;
        };
        let c = &self.session.connection;
        if self.carrying() && !self.tool_in_hand() {
            return false;
        }
        let (Some(avatar), Some(solid)) = (c.avatar(), c.solids.get(&id)) else {
            return false;
        };
        let centre = avatar.position;
        let up = centre.normalize();
        let Some(pose) = c.poses().get(&id).copied() else {
            return false;
        };
        let feet = centre - up * creeer_sim::character::heights().0;
        let shoulders = reach::shoulders(centre, up);
        let Some(top) = bench_top(
            solid,
            pose.position,
            pose.orientation,
            target.aimed.point,
            feet,
            shoulders,
        ) else {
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

    /// Leaves the bench view (Take again, a movement key, or drifted away):
    /// the camera blends back to walking, the stance is given up to the
    /// server explicitly, and the key that asked is never swallowed.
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

    /// Leaves at once, with no blend (m9): walking itself ended, so there is
    /// no live walking pose to blend back to in the fly frame; the stance is
    /// given up and the bench state cleared, that returning to walk cannot
    /// snap back to a stale bench pose.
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

    /// Puts the camera at the bench pose for this frame (`dt` seconds on),
    /// settling in and out over [`FADE`] toward this frame's live walking
    /// pose `live` (position, forward). `Some(hide_own)` while the bench
    /// view is what is drawn — the player's own body is not drawn once the
    /// camera has arrived ([`arrived`]), standing where the leaning head
    /// would be — then `None` once the blend out is done and the walking
    /// camera resumes (at the live pose it already blended onto).
    ///
    /// [`FADE`]: FADE
    pub fn follow_bench(
        &mut self,
        camera: &mut Camera,
        dt: f64,
        live: (DVec3, DVec3),
    ) -> Option<bool> {
        if !self.bench.is_active() {
            return None;
        }
        // The server's word, taken in as it arrives: a confirmed surface
        // replaces the prediction; none (refused, cleared) ends the view.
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
        // Knocked down at the bench: leave (m10), blending down with the
        // player rather than holding the leaning pose over the top.
        if !self.bench.exiting && self.session.connection.fallen {
            self.leave_bench(camera);
        }
        // Drifted (or pushed) away from where the stance was taken: leave.
        if !self.bench.exiting && (centre - self.bench.stance_centre).length() > AWAY {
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
