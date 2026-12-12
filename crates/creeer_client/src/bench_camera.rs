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
    /// The walking camera's pose when the view was entered: the blend's start.
    from_pos: DVec3,
    from_fwd: DVec3,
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
    /// Takes the bench view if the crosshair's solid measures as a work
    /// surface from here ([`bench_top`], the server's own predicate): the
    /// view rises at once (predicted, as a grab is), the stance is asked of
    /// the server, and the server's word — told back as [`Stance`] — confirms
    /// or ends it. Hands holding a body refuse (a held tool is fine, grip
    /// [`ItemLook::grip`] being what the server told of a made tool held at
    /// its balance). Returns whether the view was taken.
    ///
    /// [`Stance`]: creeer_net::message::ServerMessage::Stance
    /// [`ItemLook::grip`]: creeer_net::message::ItemLook::grip
    pub fn try_enter_bench(&mut self, camera: &Camera) -> bool {
        use creeer_net::message::{Command, ItemLook, Target as NetTarget};
        if !self.walking || self.bench.is_active() {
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
        let tool_in_hand = c
            .own_carried()
            .and_then(|carried| c.items.get(&carried.load))
            .is_some_and(|look: &ItemLook| look.grip.is_some());
        if self.carrying() && !tool_in_hand {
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
        self.bench.from_pos = camera.position;
        self.bench.from_fwd = camera.forward();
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

    /// The wheel at the bench: slides the anchor along the top.
    pub fn bench_wheel(&mut self, notches: f64) -> bool {
        self.bench.wheel(notches)
    }

    /// Puts the camera at the bench pose for this frame (`dt` seconds on),
    /// settling in and out over [`FADE`]. `Some(hide_own)` while the bench
    /// pose (or its blend) is what is drawn — the player's own body is not
    /// drawn, the camera standing where the leaning head would be — then `None`
    /// once the blend out is done and the walking camera resumes.
    ///
    /// [`FADE`]: FADE
    pub fn follow_bench(&mut self, camera: &mut Camera, dt: f64) -> Option<bool> {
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
        let (bench_pos, bench_fwd) = self.bench.pose(centre)?;
        let top_up = self.bench.top?.up;
        let s = smooth(self.bench.fade);
        let (pos, fwd) = if self.bench.exiting {
            // Bench pose easing back to the walking pose it was entered from.
            (
                bench_pos.lerp(self.bench.from_pos, 1.0 - s),
                bench_fwd
                    .lerp(self.bench.from_fwd, 1.0 - s)
                    .normalize_or(bench_fwd),
            )
        } else {
            (
                self.bench.from_pos.lerp(bench_pos, s),
                self.bench
                    .from_fwd
                    .lerp(bench_fwd, s)
                    .normalize_or(bench_fwd),
            )
        };
        let fov = camera.fov_y;
        *camera = crate::planet_camera::place_up(pos, fwd, top_up);
        camera.fov_y = fov;
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};

    fn top() -> BenchTop {
        BenchTop {
            point: DVec3::new(0.0, 0.9, 0.0),
            up: DVec3::Y,
            tangent: DVec3::X,
            area: 0.4,
            span_min: -0.4,
            span_max: 0.4,
        }
    }

    fn entered() -> BenchCam {
        BenchCam {
            top: Some(top()),
            body: Some(EntityId(3)),
            stance_centre: DVec3::new(0.0, 1.0, -0.55),
            ..BenchCam::default()
        }
    }

    #[test]
    fn the_wheel_slides_the_anchor_along_the_top_and_no_farther() {
        let mut cam = entered();
        assert!(cam.wheel(4.0));
        assert!((cam.anchor().expect("anchored").x - 0.2).abs() < 1e-12);
        assert!(cam.wheel(100.0));
        assert!(
            (cam.anchor().expect("anchored").x - 0.4).abs() < 1e-12,
            "clamped at the top's end"
        );
        assert!(cam.wheel(-100.0));
        assert!((cam.anchor().expect("anchored").x + 0.4).abs() < 1e-12);
        let mut off = BenchCam::default();
        assert!(!off.wheel(1.0), "no slide without a stance");
    }

    #[test]
    fn the_look_slows_to_the_bench_gain_as_it_settles() {
        let mut cam = entered();
        assert!(
            (cam.gain() - 1.0).abs() < 1e-12,
            "walking pace until settled"
        );
        cam.fade = 1.0;
        assert!(
            (cam.gain() - GAIN).abs() < 1e-12,
            "a third of the pace at the bench"
        );
        cam.look(1000.0, 0.0);
        assert!(
            cam.look_yaw <= -0.1 && cam.look_yaw >= -LOOK_MAX.0,
            "turned right, clamped: {}",
            cam.look_yaw
        );
        cam.look(0.0, -1000.0);
        assert!(cam.look_pitch > 0.0, "mouse up looks up about the anchor");
    }

    #[test]
    fn bench_rays_land_on_the_workpiece_where_the_aim_paths_agree() {
        // Aim accuracy at the bench (step 4's gate, at the aim seam): rays
        // from the bench camera pose, pitched down at the workpiece solid on
        // the top, meet the same surface the world-pose raycast (the server
        // aim's own transform) finds — the connection-level median is
        // measured in `creeer_server`'s aim tests.
        let slab = SolidBody::from_base(
            SolidBase::Box {
                half: DVec3::new(0.4, 0.05, 0.25),
                surface: FaceSurface::CutWood,
            },
            "spruce_c24",
            500.0,
            Some(DVec3::X),
        );
        let piece = SolidBody::from_base(
            SolidBase::Box {
                half: DVec3::new(0.15, 0.026, 0.15),
                surface: FaceSurface::CutWood,
            },
            "spruce_c24",
            500.0,
            Some(DVec3::X),
        );
        let feet = DVec3::ZERO;
        let measured = bench_top(
            &slab,
            DVec3::new(0.0, 0.85, 0.0),
            DQuat::IDENTITY,
            DVec3::new(0.0, 0.9, 0.0),
            feet,
            DVec3::new(0.0, 1.45, -0.4),
        )
        .expect("the slab is a bench top");
        let mut cam = BenchCam {
            top: Some(measured),
            body: Some(EntityId(1)),
            stance_centre: DVec3::new(0.0, 1.0, -0.55),
            fade: 1.0,
            ..BenchCam::default()
        };
        let avatar = DVec3::new(0.0, 1.0, -0.55);
        let (pos, fwd) = cam.pose(avatar).expect("bench pose");
        assert!(
            fwd.dot(measured.up) < -0.8,
            "pitched down at the anchor: {fwd}"
        );
        // A grid of rays about the bench forward, at the workpiece sitting
        // on the top (its centre at the anchor, top 0.026 over the slab).
        let piece_pos = measured.point + measured.up * 0.026;
        let depth = measured.up.cross(measured.tangent).normalize();
        let mut errors: Vec<f64> = Vec::new();
        for a in [-0.12, -0.06, 0.0, 0.06, 0.12] {
            for b in [-0.1, -0.05, 0.0, 0.05, 0.1] {
                let aim_at = piece_pos + measured.up * 0.026 + depth * a + measured.tangent * b;
                let dir = (aim_at - pos).normalize();
                // Client surface point: the solid raycast in world pose.
                let hit_world = piece
                    .raycast(pos - piece_pos, dir, 2.0)
                    .map(|h| piece_pos + h.point);
                let err = match hit_world {
                    Some(p) => (p - aim_at).length(),
                    None => f64::INFINITY,
                };
                if err.is_finite() {
                    errors.push(err);
                }
            }
        }
        errors.sort_by(|a, b| a.total_cmp(b));
        assert_eq!(errors.len(), 25, "every grid ray met the workpiece");
        let median = errors[errors.len() / 2];
        let max = *errors.last().expect("nonempty");
        println!(
            "bench ray grid: {} rays, median {median:.4} m, max {max:.4} m",
            errors.len()
        );
        assert!(median <= 0.005, "median {median} m over the 5 mm gate");
        assert!(max <= 0.005, "max {max} m: every ray met where aimed");
        // The entry snapshot blends from the walking pose: unblended until
        // aimed, the fade is what the follow applies (gain checked above).
        cam.fade = 0.0;
        assert!((cam.gain() - 1.0).abs() < 1e-12);
    }
}
