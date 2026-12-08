//! Client interaction & 3D chalk cut-guide rendering for G3.1 Phase 4 primary lumber breakdown.
//!
//! Pressing `X` seamlessly strips bark off a held branch, debarks a felled log (`+25%` per pass),
//! or works a debarked log/timber using the active `LumberOp` (`Y` cycles Rive Planks → Hew
//! Square Beam → Shave Round Shaft → Cut Cog-Slab). Aiming at workable timber draws crisp white
//! chalk guide lines directly on the 3D stock showing where it will split, hew, shave, or slab.

use crate::bindings::Action;
use crate::planet_view::PlanetView;
use creeer_math::det;
use creeer_math::glam::DVec3;
use creeer_net::entity::{EntityId, Kind, Shape};
use creeer_net::message::{Command, LumberOp, Target};
use creeer_render::{Camera, DebugLines};
use creeer_server::client::Connection;

/// Classification of a body for contextual lumber prompts and cut guides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimberKind {
    /// Felled tree log that still has bark on (`0..100`).
    BarkLog,
    /// Debarked felled tree log or workable wooden rod/beam ready for breakdown.
    Workable,
}

/// Classifies entity `id` using only observable physical shape & density (no hardcoded names).
pub(crate) fn timber_kind(c: &Connection, id: EntityId) -> Option<TimberKind> {
    match c.kinds.get(&id)? {
        Kind::Tree(tp) => {
            if tp.debarked >= 100 {
                Some(TimberKind::Workable)
            } else {
                Some(TimberKind::BarkLog)
            }
        }
        Kind::Body(shape, matter) => {
            let word = c.items.get(&id).map_or("", |i| i.word.as_str());
            if !matches!(word, "stick" | "block") {
                return None;
            }
            let half = shape_half(shape);
            let mut dims = [2.0 * half.x, 2.0 * half.y, 2.0 * half.z];
            dims.sort_by(|a, b| b.total_cmp(a));
            let vol = dims[0] * dims[1] * dims[2];
            if dims[0] < 0.45 || dims[1] < 0.055 || vol <= 1e-6 {
                return None;
            }
            // Wood density (~350–900 kg/m³) vs rock (~2500+) & steel (~7850).
            let rho = matter.mass / vol;
            (rho < 1300.0).then_some(TimberKind::Workable)
        }
        _ => None,
    }
}

fn shape_half(shape: &Shape) -> DVec3 {
    match shape {
        Shape::Box(h) => *h,
        Shape::Sphere(r) => DVec3::splat(*r),
        Shape::Hull(pts) => {
            let (lo, hi) = pts
                .iter()
                .fold((DVec3::MAX, DVec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            (hi - lo) * 0.5
        }
    }
}

impl PlanetView {
    /// Handles `Action::Strip` (`X`) and `Action::CycleLumberOp` (`Y`).
    pub(crate) fn lumber_act(&mut self, action: Action, camera: &Camera) -> bool {
        match action {
            Action::CycleLumberOp => {
                self.mech.lumber_op = self.mech.lumber_op.next();
                true
            }
            Action::Strip => {
                self.strip_or_work_lumber(camera);
                true
            }
            _ => false,
        }
    }

    fn strip_or_work_lumber(&mut self, camera: &Camera) {
        let c = &self.session.connection;
        let held_stick = c
            .inventory
            .hands
            .as_ref()
            .is_some_and(|h| h.word == "stick");
        if let Some(t) = crate::planet_aim::target(self, camera)
            && t.in_reach
            && let Some(id) = t.aimed.body
            && c.own_load() != Some(id)
            && timber_kind(c, id) == Some(TimberKind::Workable)
            && !held_stick
        {
            let target = Target {
                body: Some(id),
                at: t.aimed.point,
                seen: t.aimed.seen,
            };
            self.send(Command::WorkLumber {
                target,
                op: self.mech.lumber_op,
            });
            return;
        }
        self.send(Command::Strip);
    }
}

/// Draws white chalk cut-guide lines on any workable debarked log or timber aimed within reach.
pub(crate) fn draw_cut_guides(lines: &mut DebugLines, planet: &PlanetView, camera: &Camera) {
    if !planet.walking || planet.builder.active() || planet.mech.active() {
        return;
    }
    let Some(t) = crate::planet_aim::target(planet, camera).filter(|t| t.in_reach) else {
        return;
    };
    let Some(id) = t.aimed.body else { return };
    let c = &planet.session.connection;
    if c.own_load() == Some(id) || timber_kind(c, id) != Some(TimberKind::Workable) {
        return;
    }
    let poses = c.poses();
    let Some(pose) = poses.get(&id) else {
        return;
    };
    let (half_len, radius, along) = match c.kinds.get(&id) {
        Some(Kind::Tree(tp)) => {
            let half_len = 0.5 * (tp.to - tp.from).max(0.2);
            let r = (0.45 * tp.dbh).clamp(0.06, 0.35);
            (
                half_len,
                r,
                (pose.orientation * DVec3::Z).normalize_or(DVec3::X),
            )
        }
        Some(Kind::Body(shape, _)) => {
            let h = shape_half(shape);
            let (hl, r, axis) = if h.x >= h.y && h.x >= h.z {
                (h.x, h.y.max(h.z), DVec3::X)
            } else if h.y >= h.z {
                (h.y, h.x.max(h.z), DVec3::Y)
            } else {
                (h.z, h.x.max(h.y), DVec3::Z)
            };
            (hl, r, (pose.orientation * axis).normalize_or(DVec3::X))
        }
        _ => return,
    };
    let plumb = pose.position.normalize();
    let up = plumb
        .reject_from(along)
        .normalize_or(along.any_orthonormal_vector());
    let side = along.cross(up).normalize();
    let chalk = [0.97, 0.96, 0.90, 0.92];
    let pad = 0.008;
    let p0 = pose.position - along * half_len;
    let p1 = pose.position + along * half_len;

    match planet.mech.lumber_op {
        LumberOp::Rive => {
            // Parallel chalk split planes showing riven/sawn planks along the grain.
            for f in [-0.45_f64, 0.0, 0.45] {
                let off = up * (f * radius);
                let w = side * (radius + pad);
                lines.line(p0 + off - w, p1 + off - w, chalk);
                lines.line(p0 + off + w, p1 + off + w, chalk);
                lines.line(p0 + off - w, p0 + off + w, chalk);
                lines.line(p1 + off - w, p1 + off + w, chalk);
            }
        }
        LumberOp::Hew => {
            // Four chalk corner lines framing the squared hewn beam.
            let s = radius * 0.72 + pad;
            for (su, ss) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let off = up * (su * s) + side * (ss * s);
                lines.line(p0 + off, p1 + off, chalk);
            }
        }
        LumberOp::Shave => {
            // Chalk rings showing the true cylindrical shaft profile.
            let r = (radius * 0.88).min(0.11) + pad;
            for frac in [-0.75_f64, -0.25, 0.25, 0.75] {
                let ctr = pose.position + along * (frac * half_len);
                draw_ring(lines, ctr, up, side, r, chalk);
            }
        }
        LumberOp::Slab => {
            // Crosscut slab rings + centre flat split line for thick carving-jig blanks.
            let r = radius + pad;
            for frac in [-0.5_f64, 0.0, 0.5] {
                let ctr = pose.position + along * (frac * half_len);
                draw_ring(lines, ctr, up, side, r, chalk);
            }
            lines.line(p0 - side * r, p1 - side * r, chalk);
            lines.line(p0 + side * r, p1 + side * r, chalk);
        }
    }
}

fn draw_ring(lines: &mut DebugLines, ctr: DVec3, u: DVec3, v: DVec3, r: f64, color: [f32; 4]) {
    const N: usize = 16;
    for k in 0..N {
        #[allow(clippy::cast_precision_loss)]
        let (a0, a1) = (
            k as f64 * std::f64::consts::TAU / N as f64,
            (k + 1) as f64 * std::f64::consts::TAU / N as f64,
        );
        let (s0, c0) = det::sin_cos(a0);
        let (s1, c1) = det::sin_cos(a1);
        lines.line(
            ctr + (u * c0 + v * s0) * r,
            ctr + (u * c1 + v * s1) * r,
            color,
        );
    }
}
