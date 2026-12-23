//! The work view's part in the game (`work_view.rs`): a click begins it, each frame draws the blade
//! as the hand does and tells the server, the eyes lean in, and the line is drawn.

use super::wood::{laid_on, line};
use super::*;
use crate::planet_view::PlanetView;
use creeer_net::message::{Command, Stroke, Target};
use creeer_render::{Camera, DebugLines};

impl PlanetView {
    /// Whether the hands hold a blade to lay on wood and draw.
    pub(crate) fn has_blade(&self) -> bool {
        blade_in_hand(&self.session.connection).is_some()
    }

    /// Whether that is wood to lay it on.
    pub(crate) fn may_lay(&self, on: &crate::planet_aim::Target) -> bool {
        let solids = &self.session.connection.solids;
        self.has_blade() && on.in_reach && on.aimed.body.is_some_and(|id| solids.contains_key(&id))
    }

    /// A click with a blade in hand: on wood within reach, leans in and lays it there. Whether
    /// the click was the blade's (it is never swung).
    pub fn begin_work(&mut self, camera: &Camera) -> bool {
        if !self.walking || self.work.is_active() || self.session.connection.fallen {
            return false;
        }
        let Some((blade, lie)) = self.would_lay(camera) else {
            return self.has_blade();
        };
        let Some(avatar) = self.session.connection.avatar() else {
            return false;
        };
        self.leave_bench_now(camera);
        self.work = WorkView {
            at: Some(At {
                blade,
                lie,
                facing: lie.along,
                place: 0.0,
                meant: 0.0,
                held: false,
                sunk: 0.0,
                deep: Some(0.0),
                drawn: 0.0,
                told: 0.0,
                aside: 0.0,
                watched: lie.on,
                over: 2.0 * OVER,
                stepping: STEPPING,
                stood_to: lie.on,
                centre: avatar.position,
            }),
            from: Some(camera.forward()),
            head: self.work.head,
            ..WorkView::default()
        };
        true
    }

    /// Where the blade in hand would be laid where the crosshair is.
    fn would_lay(&self, camera: &Camera) -> Option<(Blade, Lie)> {
        let c = &self.session.connection;
        let blade = blade_in_hand(c)?;
        let target = self.aimed_now(camera).filter(|t| t.in_reach)?;
        let lie = laid_on(c, target.aimed.body?, target.aimed.point, camera.forward())?;
        Some((blade, lie))
    }

    /// A frame of the work: the blade drawn as the hand draws it, its strokes told.
    pub fn work_frame(&mut self, dt: f64) {
        let mut work = std::mem::take(&mut self.work);
        let c = &self.session.connection;
        let mut stroke = None;
        if let Some(at) = &mut work.at {
            if let Some(a) = c.avatar().filter(|_| at.stepping > 0.0) {
                at.centre = a.position;
            }
            at.steps(dt);
            let gone = blade_in_hand(c).is_none()
                || c.fallen
                || !self.walking
                || (c.avatar()).is_none_or(|a| (a.position - at.centre).length() > 0.3);
            if gone {
                work.leaving = true;
                at.held = false;
            }
            at.lie.follow(c);
            // The wood under the whole blade: it rests on the highest of it.
            let under = at.lie.under(c, at.blade.edge.length);
            at.deep = under.map(|(_, d)| d.max(0.0));
            let sinks = at.deep.unwrap_or(0.0);
            at.sunk += (sinks - at.sunk) * (20.0 * dt).min(1.0);
            let over = if at.held || sinks > HOLDS { 0.0 } else { OVER };
            at.over += (over - at.over) * (14.0 * dt).min(1.0);
            let speed = ((at.meant - at.place) * FOLLOWS).clamp(-FASTEST, FASTEST);
            let step = speed * dt;
            at.place += step;
            if let Some((body, deep)) = under.filter(|_| at.held) {
                at.drawn += step.abs();
                let now = c.drawn_at();
                if at.drawn > TOLD && now >= at.told + EVERY {
                    stroke = Some(Stroke {
                        target: Target {
                            body: Some(body),
                            at: at.lie.on + at.lie.into * deep,
                            seen: now,
                        },
                        into: at.lie.into,
                        along: at.lie.along,
                        travel: std::mem::take(&mut at.drawn),
                    });
                    at.told = now;
                }
            }
            at.watched += (at.lie.on - at.watched) * (LOOKS_ALONG * dt).min(1.0);
            let step = dt / LEANS;
            work.leant = (work.leant + if work.leaving { -step } else { step }).clamp(0.0, 1.0);
        }
        if work.leaving && work.leant <= 0.0 {
            work = WorkView::default();
        }
        self.work = work;
        if let Some(stroke) = stroke {
            self.send(Command::Stroke(stroke));
        }
    }

    /// The eyes leaning in to the work, from where they are standing (`standing`).
    pub fn follow_work(&self, camera: &mut Camera, standing: DVec3) -> bool {
        let (Some(at), Some(way)) = (&self.work.at, self.work.from) else {
            return false;
        };
        let (out, right) = (-at.lie.into, at.right());
        let eyes = at.watched + out * EYES.x - at.facing * EYES.y - right * EYES.z;
        let s = smooth(self.work.leant);
        // (Straight again, the eyes stay on what was done.)
        let way = if self.work.leaving {
            (at.watched - standing).normalize_or(way)
        } else {
            way
        };
        let look = way.lerp((at.watched - eyes).normalize(), s);
        let fov = camera.fov_y;
        let standing = self.work.head.unwrap_or(standing);
        let up = standing.normalize();
        *camera = crate::planet_camera::place_up(standing.lerp(eyes, s), look, up);
        camera.fov_y = fov;
        true
    }

    /// The line the blade will cut, before it does.
    pub fn draw_cut_line(&self, lines: &mut DebugLines, camera: &Camera) {
        let c = &self.session.connection;
        let at = match &self.work.at {
            Some(at) if self.work.leaving || self.work.cutting() || at.deep.is_none() => return,
            Some(at) => Some((at.lie, at.blade)),
            None if self.walking => self.would_lay(camera).map(|(b, l)| (l, b)),
            None => None,
        };
        if let Some((lie, blade)) = at {
            line(lines, c, &lie, blade.edge.length);
        }
    }
}
