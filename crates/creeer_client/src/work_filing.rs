//! What a file in the hand does (`work_held.rs`, ADR-0158): it is drawn to and fro and what that
//! files is told, and where it will cut is shown on the wood.

use super::*;
use crate::planet_view::PlanetView;
use creeer_net::message::{Stroke, Target};

/// Where it will cut is drawn on what is no farther before it than this, and so far down that (m).
const SHOWN: f64 = 0.05;
const DOWN: f64 = 0.008;
const DASH: f64 = 0.002;

impl PlanetView {
    /// A file or a saw brought there, as it is held (a file as it was last).
    pub(in crate::work_view) fn file_at(&self, blade: &Blade, lie: &Lie) -> Option<Held> {
        let c = &self.session.connection;
        let up = c.avatar()?.position.normalize();
        let angle = if blade.files() || blade.edge.pushed {
            self.work.angle()
        } else {
            Angle::default()
        };
        Held::new(c, *blade, (lie.on, lie.into, lie.along), up, angle)
    }
}

impl Held {
    /// What it will cut, on the wood before the side it is pressed with: both its edges over that and
    /// a little down its near face, and the line it will come to there.
    pub(in crate::work_view) fn draws(&self, lines: &mut DebugLines, c: &Connection) {
        if let Some(k) = &self.knife {
            return self.draws_shaving(k, lines, c);
        }
        let (into, half) = (self.way_in(), self.half().0 - HAIR);
        let aside = self.along.cross(into);
        let lie = |along: DVec3, into: DVec3| Lie::over(self.on, self.at, into, along);
        let (edge, cross) = (lie(self.along, into), lie(aside, self.along));
        #[allow(clippy::cast_possible_truncation)] // a hundred at most
        let many = (0.5 * self.blade.edge.length / DASH) as i32;
        let mut foot = Vec::new();
        for s in [-half, half] {
            let from = self.touches() + aside * s;
            let over = |k: f64| {
                let (_, p, n) = wood::cast(c, from + self.along * (DASH * k), into, SHOWN)?;
                Some(p + n * wood::OFF)
            };
            let mut first = None;
            for k in -many..many {
                // (Dashes as long as those of any blade's line.)
                let Some([a, b]) = wood::dash(over, k).filter(|_| k.rem_euclid(6) < 3) else {
                    continue;
                };
                wood::draw(lines, a, b, &edge);
                first = first.or(Some(a));
            }
            let Some(first) = first else { continue };
            let face = |k: f64| {
                let before = first + into * (DASH * k + 1e-4) - self.along * 0.05;
                let (_, p, n) = wood::cast(c, before, self.along, 0.08)?;
                Some(p + n * wood::OFF)
            };
            #[allow(clippy::cast_possible_truncation)] // a few
            let last = (DOWN / DASH) as i32;
            for k in 0..last {
                if let Some([a, b]) = wood::dash(face, k) {
                    wood::draw(lines, a, b, &edge);
                }
            }
            foot.extend(face(f64::from(last)));
        }
        if let [a, b] = foot[..] {
            wood::draw(lines, a, b, &cross);
        }
    }
}

impl WorkView {
    /// Whether it is a file in the hand.
    pub fn files(&self) -> bool {
        self.at.as_ref().is_some_and(|a| a.blade.files())
    }

    /// Turns a file a quarter over in the hand; whether it is one.
    pub fn turns_over(&mut self) -> bool {
        let Some(at) = (self.at.as_mut()).filter(|a| a.blade.files()) else {
            return false;
        };
        if let Some(f) = at.file.as_mut().filter(|_| !self.leaving && !at.held) {
            f.over();
        }
        true
    }

    /// How a file was last held.
    pub(in crate::work_view) fn angle(&self) -> Angle {
        let now = (self.at.as_ref().filter(|a| a.blade.files() || a.carves())).and_then(|a| a.file);
        now.map_or(self.angle, |f| f.angle)
    }
}

impl At {
    /// The button on a file pressed or let go.
    pub(in crate::work_view) fn press_file(&mut self, c: &Connection) {
        if let Some(mut f) = self.file {
            f.press(self.held, f.near(&f.feels(c, self.place, f.felt())));
            self.file = Some(f);
        }
    }

    /// Where the work is, is where the file is pressed.
    pub(super) fn is_there(&mut self, f: Held) {
        (self.lie.on, self.lie.into, self.lie.along) = (f.touches(), f.way_in(), f.along);
        if let Some(body) = f.on {
            self.lie.rests_on(body);
        }
        self.file = Some(f);
    }

    /// How far back the hand draws a file, the mouse gone `x` to the right and `y` down: along the
    /// file as it lies on the screen, slantwise mostly, and straight up and down as with a saw.
    /// Across it does nothing. (Its left and right slid the file over the wood: stroked the way it
    /// points it only wandered; the user, 2026-12-28: "it just continues to move the file around".)
    pub(in crate::work_view) fn strokes(&self, (x, y): (f64, f64)) -> f64 {
        let look = (self.looks_at() - self.eyes()).normalize_or_zero();
        let right = look.cross(self.centre.normalize()).normalize_or_zero();
        let (over, up) = (
            self.lie.along.dot(right),
            self.lie.along.dot(right.cross(look)),
        );
        let slant = if up.abs() > 1e-6 { over / up } else { 0.0 };
        y - x * slant.clamp(-1.0, 1.0)
    }

    /// A frame of a file in the hand, and what is to be told of it.
    pub(in crate::work_view) fn files(&mut self, dt: f64, c: &Connection) -> Option<Stroke> {
        if self.carves() {
            return self.carved(dt, c);
        }
        let mut f = self.file?;
        if !self.held {
            self.meant = 0.0;
        }
        let step = self.draws_by(dt);
        // (Its end stops at what stands there; what it only sank beside, it is lifted onto.)
        let mut round = f.without_loose(f.feels(c, self.place + step, f.felt()));
        let step = if step != 0.0 && !f.is_free(&round, self.held) {
            let now = f.without_loose(f.feels(c, self.place, f.felt()));
            // (What it is in as it is does not stop it.)
            if f.saws && !f.is_free(&now, self.held) {
                step
            } else {
                round = now;
                0.0
            }
        } else {
            step
        };
        self.place += step;
        if self.held {
            f.presses(dt, &round);
        } else {
            let was = f.at;
            f.follows(dt, &round);
            if !reach::within(self.centre, self.centre.normalize(), f.at) {
                (f.at, f.goes) = (was, DVec2::ZERO);
            }
        }
        self.is_there(f);
        if !self.blade.files() {
            let kerf = f.is_in_kerf(&round);
            self.kerf.holds = kerf;
            self.deep = Some(if kerf { 2.0 * HOLDS } else { 0.0 });
        }
        let Some(body) = f.on.filter(|_| self.held) else {
            self.drawn = 0.0;
            return None;
        };
        self.drawn += step.abs();
        let now = c.drawn_at();
        if self.drawn < TOLD || now < self.told + EVERY {
            return None;
        }
        self.told = now;
        Some(Stroke {
            target: Target {
                body: Some(body),
                at: f.touches(),
                seen: now,
            },
            into: f.way_in(),
            along: f.along,
            travel: std::mem::take(&mut self.drawn),
            swept: DVec3::ZERO,
            narrow: f.narrow(),
        })
    }

    /// How far the hand draws the blade along itself in a frame, never past where it is to be. (One
    /// long frame, and it was thrown clean out of the wood; filmed 2026-12-29.)
    pub(in crate::work_view) fn draws_by(&self, dt: f64) -> f64 {
        let most = if self.held { FASTEST } else { COMES_BACK };
        ((self.meant - self.place) * (FOLLOWS * dt).min(1.0)).clamp(-most * dt, most * dt)
    }

    /// A file is free in the hand to knock with (`work_knock.rs`): the side most nearly down is its
    /// lower edge then.
    pub(in crate::work_view) fn frees_file(&mut self) {
        let Some(mut f) = self.file else { return };
        let lower = |k: i32| -f.way_of(k).y;
        if f.saws {
            f.goes = DVec2::ZERO;
            return self.is_there(f);
        }
        f.side = (0..4)
            .max_by(|a, b| lower(*a).total_cmp(&lower(*b)))
            .unwrap_or(0);
        (f.goes, f.rolls, f.on) = (DVec2::ZERO, 0.0, None);
        self.blade = f.blade;
        if f.narrow() {
            self.blade = f.blade.turned_over();
        }
        self.is_there(f);
    }

    /// And it goes where the knock takes it.
    pub(in crate::work_view) fn swings_file(&mut self) {
        if let Some(f) = &mut self.file {
            f.at = self.lie.on - f.way_in() * (f.half().1 - HAIR);
        }
    }
}
