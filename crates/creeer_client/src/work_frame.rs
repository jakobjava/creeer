//! The work view's part in the game (`work_view.rs`): a click begins it, each frame draws the blade
//! as the hand does and tells the server, the eyes lean in, and the line is drawn.

use super::wood::{band, facing, laid_on, line};
use super::*;
use crate::holding::taking::Then;
use crate::planet_view::PlanetView;
use creeer_net::message::{Command, Stroke, Target};
use creeer_render::{Camera, DebugLines};

impl PlanetView {
    /// Whether the hands hold a blade to lay on wood and draw.
    pub(crate) fn has_blade(&self) -> bool {
        blade_in_hand(&self.session.connection).is_some()
    }

    /// Whether that is a point, which draws lines.
    pub(crate) fn has_point(&self) -> bool {
        blade_in_hand(&self.session.connection).is_some_and(|b| b.is_point())
    }

    /// Whether empty hands can rub that drawing down.
    pub(crate) fn may_rub(&self, on: &crate::planet_aim::Target) -> bool {
        let sheet = on.aimed.body.filter(|_| on.in_reach);
        sheet.is_some_and(|id| palm::over(&self.session.connection, id).is_some())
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
        if self.holding.takes_click() {
            return true;
        }
        let Some((blade, lie, stands)) = self.would_lay(camera) else {
            // (A point taps what it draws no line on, a blade is not swung.)
            return blade_in_hand(&self.session.connection).is_some_and(|b| !b.is_point());
        };
        let Some(avatar) = self.session.connection.avatar() else {
            return false;
        };
        let (facing, push) = held(&blade, &lie, camera, avatar.position);
        let file = self.file_at(&blade, &lie);
        if blade.files() && file.is_none() {
            return true;
        }
        self.leave_bench_now(camera);
        let mut at = At {
            blade,
            file,
            lie,
            facing,
            push,
            knocks: None,
            point: (blade.is_point()).then(|| Point::new(&blade, lie.on)),
            bore: Bore::new(&blade, lie.on),
            place: 0.0,
            meant: 0.0,
            held: false,
            sunk: 0.0,
            deep: Some(0.0),
            drawn: 0.0,
            told: 0.0,
            kerf: Kerf::default(),
            steadied: None,
            watched: lie.on,
            sight: sight::Sight::default(),
            round: standing::ROUND,
            over: 2.0 * OVER,
            fell: 0.0,
            stands,
            stepping: STEPPING,
            stood_to: lie.on,
            stance: None,
            first: false,
            way: DVec3::ZERO,
            centre: avatar.position,
        };
        if at.close() {
            at.sights(&self.session.connection);
        }
        at.chooses_stance(&self.session.connection);
        let far = (at.stands() - at.centre).length();
        at.first = at.close() || far > AFAR;
        at.stepping = STEPPING.max(far / STEPS + SLOWS);
        self.work = WorkView {
            at: Some(at),
            from: Some(camera.forward()),
            angle: self.work.angle,
            head: self.work.head,
            ..WorkView::default()
        };
        true
    }

    /// Where the blade in hand (or the hand, over a drawing) would be laid where the crosshair is.
    fn would_lay(&self, camera: &Camera) -> Option<(Blade, Lie, bool)> {
        let c = &self.session.connection;
        let target = self.aimed_now(camera).filter(|t| t.in_reach)?;
        let blade = blade_in_hand(c).or_else(|| palm::over(c, target.aimed.body?))?;
        let look = (camera.forward(), c.avatar()?.position.normalize());
        let (body, on) = (target.aimed.body?, target.aimed.point);
        let mut lie = laid_on(c, body, on, look, blade.edge.pushed)?;
        let over = (!blade.edge.pushed && !blade.is_point() && blade.edge.bit.is_none())
            .then(|| standing::over(c, &lie, look))
            .flatten();
        // (A file goes across what stands there too, but where it is aimed.)
        if let Some(over) = over.filter(|_| blade.files()) {
            lie.along = over.along;
            return Some((blade, lie, true));
        }
        Some((blade, over.unwrap_or(lie), over.is_some() || blade.files()))
    }

    /// A frame of the work: the blade drawn as the hand draws it, its strokes told.
    pub fn work_frame(&mut self, dt: f64, camera: &Camera) {
        match self.holding.now_due() {
            Some(Then::Works) => {
                self.begin_work(camera);
            }
            Some(Then::Lays { held }) => {
                self.grab_or_drop(camera);
                if !held {
                    self.holding.release_placing();
                }
            }
            None => {}
        }
        let mut work = std::mem::take(&mut self.work);
        let c = &self.session.connection;
        let (mut strokes, mut knock) = (Vec::new(), None);
        if let Some(at) = &mut work.at {
            if let Some(a) = c.avatar().filter(|_| at.stepping > 0.0) {
                at.centre = a.position;
            }
            at.steps(dt, c);
            let has = if at.blade.palm {
                palm::over(c, at.lie.body)
            } else {
                blade_in_hand(c)
            };
            let gone = has.is_none()
                || c.fallen
                || !self.walking
                || (c.avatar()).is_none_or(|a| (a.position - at.centre).length() > 0.3);
            if gone {
                work.leaving = true;
                at.held = false;
            }
            if at.file.is_none() && at.falls(c) {
                work.leaving = true;
                at.held = false;
            }
            if at.bore.is_some() {
                strokes.extend(at.bores(dt, c));
            } else if at.knocks.is_some() {
                if at.stands {
                    at.stays_with(c);
                }
                knock = at.swung(dt, c);
                at.swings_file();
            } else if at.file.is_some() {
                at.stays_with(c);
                strokes.extend(at.files(dt, c));
            } else {
                // The wood under the whole blade: it rests on the highest of it.
                let under = at.lie.under(c, at.blade.long());
                at.deep = under.map(|(_, d)| d.max(0.0));
                let saw = !at.close();
                if saw {
                    at.stops_through(c);
                }
                if at.stands {
                    at.stays_with(c);
                }
                if saw && !at.held {
                    at.settles(under, c);
                }
                let sinks = at.sinks(at.deep.unwrap_or(0.0));
                at.sunk += (sinks - at.sunk) * (20.0 * dt).min(1.0);
                let (over, soon) = match &at.point {
                    Some(_) if at.point_down() => (0.0, point::COMES_DOWN),
                    Some(_) if at.blade.palm => (palm::OVER_PALM, 14.0),
                    Some(_) => (point::OVER_POINT, 14.0),
                    None if at.held || at.kerf.holds || (!saw && sinks > HOLDS) => (0.0, 14.0),
                    None => (OVER, 14.0),
                };
                at.over += (over - at.over) * (soon * dt).min(1.0);
                if at.first && work.leant <= 0.0 {
                    // (On the way there no hand is at the work yet.)
                    at.meant = at.place;
                }
                let step = at.draws_by(dt);
                at.place += step;
                if at.point.is_some() {
                    strokes = at.draws_line(dt, c);
                } else if at.push.is_some() {
                    strokes.extend(at.pushes(dt, c));
                } else if let Some((body, deep)) = under.filter(|_| at.held) {
                    at.drawn += step.abs();
                    let now = c.drawn_at();
                    if at.drawn > TOLD && now >= at.told + EVERY {
                        strokes.push(Stroke {
                            target: Target {
                                body: Some(body),
                                at: at.lie.on + at.lie.into * deep,
                                seen: now,
                            },
                            into: at.lie.into,
                            along: at.lie.along,
                            travel: std::mem::take(&mut at.drawn),
                            swept: DVec3::ZERO,
                            narrow: false,
                        });
                        at.told = now;
                    }
                }
            }
            at.steadies(c);
            // (Over a point they are still until it has gone some way.)
            let still = at.point.as_ref().map_or(0.0, |_| point::STILL);
            let gone = at.lie.on - at.watched;
            let on = gone - gone.clamp_length_max(still);
            at.watched += on * (LOOKS_ALONG * dt).min(1.0);
            if at.close() && !at.bites() {
                at.keeps_sight((LOOKS_ALONG * dt).min(1.0), c);
            }
            at.round += (at.clears() - at.round) * (LOOKS_ALONG * dt).min(1.0);
            // (With a short tool, or from afar, they step up to it first, then lean over it.)
            let far = at.first
                && work.leant <= 0.0
                && at.stepping > 0.0
                && (at.stands() - at.centre).length() > BY_IT;
            let step = if far && !work.leaving {
                0.0
            } else {
                dt / LEANS
            };
            work.leant = (work.leant + if work.leaving { -step } else { step }).clamp(0.0, 1.0);
        }
        if work.leaving && work.leant <= 0.0 {
            work = WorkView {
                angle: work.angle(),
                ..WorkView::default()
            };
        }
        self.work = work;
        for stroke in strokes {
            self.send(Command::Stroke(stroke));
        }
        if let Some(knock) = knock {
            self.send(Command::Knock(knock));
        }
    }

    /// The eyes leaning in to the work, from where they are standing (`standing`).
    pub fn follow_work(&self, camera: &mut Camera, standing: DVec3) -> bool {
        let (Some(at), Some(way)) = (&self.work.at, self.work.from) else {
            return false;
        };
        let eyes = at.eyes();
        let s = smooth(self.work.leant);
        // (Straight again, the eyes stay on what was done; and on the way there on what is to be,
        // which was under the crosshair when it was clicked.)
        let way = if self.work.leaving || at.first {
            (at.watched - standing).normalize_or(way)
        } else {
            way
        };
        let look = way.lerp((at.looks_at() - eyes).normalize(), s);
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
        if self.work.knocks() {
            return self.work.draw_crack(lines, c);
        }
        if self.work.rubs() {
            return;
        }
        if let Some((at, b)) = (self.work.at.as_ref()).and_then(|a| Some((a, a.bore.as_ref()?))) {
            return at.draw_hole(b, lines, c);
        }
        if let Some((at, p)) = (self.work.at.as_ref()).and_then(|a| Some((a, a.point.as_ref()?))) {
            p.draw(lines, c, &at.lie);
            if !at.point_down() && !self.work.leaving {
                point::cross(lines, c, &at.lie);
            }
            return;
        }
        let edge = |lie: &Lie, blade: &Blade, push: Option<Push>| {
            let far = blade.edge.length;
            (*lie, far, push.map(|p| p.way(lie)))
        };
        // (In its kerf it shows where it goes on, but for as long as it is drawn.)
        let kerf = (self.work.at.as_ref()).is_some_and(|a| a.kerf.holds && !a.held);
        if let Some((at, f)) = (self.work.at.as_ref()).and_then(|a| Some((a, a.file.as_ref()?))) {
            if !at.held && !self.work.leaving {
                f.draws(lines, c);
            }
            return;
        }
        let at = match &self.work.at {
            Some(at) if at.push.is_some() && at.held => return,
            Some(at) if self.work.leaving || at.deep.is_none() => return,
            Some(_) if self.work.cutting() && !kerf => return,
            Some(at) => Some(edge(&at.lie, &at.blade, at.push)),
            None if self.walking => {
                let laid = self.would_lay(camera).filter(|(b, ..)| !b.palm);
                if let Some(f) = (laid.as_ref()).and_then(|(b, l, _)| self.file_at(b, l)) {
                    return f.draws(lines, c);
                }
                if let Some((l, bit)) = laid.and_then(|(b, l, _)| Some((l, b.edge.bit?))) {
                    return bore::ring(lines, c, &l, bit.radius);
                }
                laid.map(|(b, l, _)| {
                    let centre = c.avatar().map_or(l.on, |a| a.position);
                    edge(&l, &b, held(&b, &l, camera, centre).1)
                })
            }
            None => None,
        };
        match at {
            Some((lie, length, Some(way))) => band(lines, c, &lie, length, way),
            Some((lie, length, None)) if length <= 0.0 => point::cross(lines, c, &lie),
            Some((lie, length, None)) => line(lines, c, &lie, length, kerf),
            None => {}
        }
    }
}

/// How a blade laid at `lie` by someone at `centre` is held: what the mouse's up is on the
/// wood, and, if it is pushed, which way it goes first.
fn held(blade: &Blade, lie: &Lie, camera: &Camera, centre: DVec3) -> (DVec3, Option<Push>) {
    let away = || facing(-lie.into, (camera.forward(), centre.normalize())).unwrap_or(lie.along);
    if !blade.edge.pushed {
        let facing = if blade.palm || blade.edge.bit.is_some() {
            away()
        } else {
            lie.along
        };
        return (facing, None);
    }
    let facing = away();
    let push = Push::new(lie, facing.cross(-lie.into));
    (facing, Some(push))
}

/// Work that has gone down so far under the blade falls (m).
const FALLS: f64 = 0.06;

impl At {
    /// The blade goes with its wood; whether that falls, and they straighten up. (The eyes went
    /// down with half a blank to between their own feet.)
    fn falls(&mut self, c: &Connection) -> bool {
        if self.fell < FALLS {
            let before = self.lie.on;
            self.lie.follow(c, self.bites());
            let down = (before - self.lie.on).dot(self.centre.normalize());
            self.fell = (self.fell + down).max(0.0);
        }
        self.fell >= FALLS
    }

    /// Whether the feet still step to the work; and again when it has gone along the wood.
    pub(super) fn steps(&mut self, dt: f64, c: &Connection) {
        self.stepping = (self.stepping - dt).max(0.0);
        if (self.stands() - self.centre).length() < 0.02 {
            self.stepping = 0.0;
        }
        let gone = (self.lie.on - self.stood_to).dot(self.right()).abs();
        if self.stepping <= 0.0 && !self.held && gone > AGAIN {
            (self.stood_to, self.stepping) = (self.lie.on, STEPPING);
            self.chooses_stance(c);
        }
        if self.stepping > 0.0 {
            self.way = self.steps_towards(c);
        }
    }
}
