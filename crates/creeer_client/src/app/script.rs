//! The game played by a script (`--play-script <file> --pictures <dir>`, after any start option):
//! the real client in a hidden window, its mouse, keys and wheel moved as a player's are
//! (`Running::mouse_moved`, `input`, `wheel`), its frames saved as pictures. So what a player
//! would see and feel is looked at before anyone is asked to play it (2026-12-23).
//!
//! One step a line: `wait 0.5`; `mouse 120 -40 0.3` (pixels, over seconds);
//! `circle 150 120 3 4` (the mouse goes round clockwise from the top: half as wide, half as high,
//! turns, over seconds); `face 0.1 0.9 0` (the mouse turns the view to that point of the bench: east, up, north); `walk 0.3 -0.9 2` (by the
//! walking keys, to stand there: east, north, within so long); `down Use`, `up Use`,
//! `tap Take` (actions by their names in the settings file); `wheel -2`; `shot name`;
//! `film name 2 6` (for seconds, every so many frames); `tell` (what the game says now);
//! `click 400 300` (on a window that is open, where a picture shows the place).

use super::*;
use crate::bindings::{Input, TABLE};
use creeer_server::play::cog::CogSite;
use std::collections::VecDeque;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

/// A frame of a scripted game (s).
const FRAME: f64 = 1.0 / 60.0;
/// The mouse to turn the view by a radian (pixels, at the shipped sensitivity).
const FACING: f64 = 400.0;

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Wait(f64),
    Mouse(f64, f64, f64),
    Circle((f64, f64), f64, f64),
    Face(DVec3, f64),
    Walk(DVec3, f64),
    Key(Input, bool),
    Wheel(f64),
    Shot(String),
    Film(String, f64, u32),
    Tell,
    Click(f64, f64, bool),
}

/// A script being played.
#[derive(Debug)]
pub(crate) struct Script {
    steps: VecDeque<Step>,
    pictures: PathBuf,
    /// How long the step under way has lasted (s), and the pictures still to be taken.
    into: f64,
    wanted: VecDeque<PathBuf>,
    film: Option<(String, u32, u32, u32)>,
    /// The frames since last told: how many, the longest and all of them (s).
    frames: (u32, f64, f64),
    /// When the last message on the screen came that was printed.
    said: Option<std::time::Instant>,
    /// The bench its places are measured from.
    pub(crate) site: Option<CogSite>,
}

fn parse(line: &str) -> Result<Option<Vec<Step>>, String> {
    let line = line.split('#').next().unwrap_or("").trim();
    let mut words = line.split_whitespace();
    let Some(what) = words.next() else {
        return Ok(None);
    };
    let rest: Vec<&str> = words.collect();
    let number = |k: usize| -> Result<f64, String> {
        (rest.get(k).and_then(|w| w.parse().ok())).ok_or_else(|| format!("`{line}`: number {k}?"))
    };
    let name = || rest.first().map(|w| (*w).to_owned()).ok_or("a name?");
    let key = || -> Result<Input, String> {
        let id = name()?;
        (TABLE.iter())
            .find(|e| e.id == id || format!("{:?}", e.action) == id)
            .and_then(|e| e.default.first().copied())
            .ok_or_else(|| format!("no action {id}"))
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few frames
    Ok(Some(match what {
        "wait" => vec![Step::Wait(number(0)?)],
        "mouse" => vec![Step::Mouse(number(0)?, number(1)?, number(2)?)],
        "circle" => vec![Step::Circle(
            (number(0)?, number(1)?),
            number(2)?,
            number(3)?,
        )],
        "face" => vec![Step::Face(
            DVec3::new(number(0)?, number(1)?, number(2)?),
            number(3).unwrap_or(0.8),
        )],
        "walk" => vec![Step::Walk(
            DVec3::new(number(0)?, 0.0, number(1)?),
            number(2)?,
        )],
        "down" => vec![Step::Key(key()?, true)],
        "up" => vec![Step::Key(key()?, false)],
        "tap" => vec![
            Step::Key(key()?, true),
            Step::Wait(0.08),
            Step::Key(key()?, false),
        ],
        "wheel" => vec![Step::Wheel(number(0)?)],
        "shot" => vec![Step::Shot(name()?)],
        "film" => vec![Step::Film(name()?, number(1)?, number(2)? as u32)],
        "tell" => vec![Step::Tell],
        "click" => {
            let (x, y) = (number(0)?, number(1)?);
            vec![
                Step::Click(x, y, true),
                Step::Wait(0.08),
                Step::Click(x, y, false),
                Step::Wait(0.08),
            ]
        }
        _ => return Err(format!("`{line}`: no such step")),
    }))
}

impl Script {
    /// The script the command line names, if any.
    pub(super) fn from_args() -> Result<Option<Self>, String> {
        let args: Vec<String> = std::env::args().collect();
        let after = |flag: &str| {
            let i = args.iter().position(|a| a == flag)?;
            args.get(i + 1).cloned()
        };
        let Some(file) = after("--play-script") else {
            return Ok(None);
        };
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
        let mut steps = VecDeque::new();
        for line in text.lines() {
            steps.extend(parse(line)?.into_iter().flatten());
        }
        let pictures = PathBuf::from(after("--pictures").unwrap_or_else(|| ".".into()));
        std::fs::create_dir_all(&pictures).map_err(|e| e.to_string())?;
        Ok(Some(Self {
            steps,
            pictures,
            into: 0.0,
            wanted: VecDeque::new(),
            frames: (0, 0.0, 0.0),
            said: None,
            film: None,
            site: None,
        }))
    }

    /// The file this frame's picture goes to, if one is wanted.
    pub(super) fn picture(&mut self) -> Option<PathBuf> {
        self.wanted.pop_front()
    }

    fn want(&mut self, name: &str) {
        self.wanted
            .push_back(self.pictures.join(format!("{name}.png")));
    }
}

/// Saves a picture taken of a scripted game.
pub(super) fn save(image: &creeer_render::Image, file: &Path) {
    if let Err(e) = image.save_png(file) {
        eprintln!("{}: {e}", file.display());
    }
}

impl Running {
    /// One frame of a scripted game: its step first, then the frame as ever.
    pub(super) fn scripted_frame(&mut self) {
        let Some(mut script) = self.script.take() else {
            return;
        };
        self.captured = true;
        self.looking = true;
        self.occluded = false;
        // (At a player's pace, for the server keeps real time; a picture taken takes longer.)
        let past = self.last_frame.elapsed().as_secs_f64();
        if past < FRAME {
            std::thread::sleep(Duration::from_secs_f64(FRAME - past));
        }
        let dt = self.last_frame.elapsed().as_secs_f64();
        script.frames.0 += 1;
        script.frames.1 = script.frames.1.max(dt);
        script.frames.2 += dt;
        let noted = (self.planet.as_ref()).and_then(|p| p.session.connection.noted.as_ref());
        if let Some((words, at)) = noted.filter(|n| script.said != Some(n.1)) {
            println!("said: {words}");
            script.said = Some(*at);
        }
        self.play_step(&mut script, dt);
        self.script = Some(script);
        self.frame();
    }

    fn play_step(&mut self, script: &mut Script, dt: f64) {
        if let Some((name, left, every, taken)) = script.film.take() {
            if left % every == 0 {
                script.want(&format!("{name}{taken:03}"));
            }
            let taken = taken + u32::from(left % every == 0);
            script.film = (left > 0).then(|| (name, left - 1, every, taken));
        }
        loop {
            let Some(step) = script.steps.front().cloned() else {
                self.quit = script.film.is_none() && script.wanted.is_empty();
                return;
            };
            let lasts = match step {
                Step::Wait(s)
                | Step::Mouse(_, _, s)
                | Step::Circle(_, _, s)
                | Step::Face(_, s)
                | Step::Walk(_, s) => s,
                _ => 0.0,
            };
            match step {
                Step::Wait(_) => {}
                Step::Mouse(x, y, s) => {
                    let share = (dt / s.max(dt)).min((s - script.into).max(0.0) / s.max(dt));
                    self.mouse_moved((x * share, y * share));
                }
                Step::Circle((wide, high), turns, s) => {
                    let at = |t: f64| {
                        let round = 2.0 * PI * turns * (t / s.max(dt)).min(1.0);
                        let (sin, cos) = creeer_math::det::sin_cos(round);
                        (wide * sin, -high * cos)
                    };
                    let (from, to) = (at(script.into), at(script.into + dt));
                    self.mouse_moved((to.0 - from.0, to.1 - from.1));
                }
                Step::Face(at, s) => {
                    let Some(site) = &script.site else {
                        return;
                    };
                    let to = site.at(at.x, at.y, at.z) - self.camera.position;
                    let to = self.camera.frame.inverse() * to.normalize();
                    let way = self.camera.frame.inverse() * self.camera.forward();
                    let angles = |v: DVec3| {
                        let yaw = creeer_math::det::atan2(-v.x, -v.z);
                        (yaw, creeer_math::det::asin(v.y.clamp(-1.0, 1.0)))
                    };
                    let ((y1, p1), (y0, p0)) = (angles(to), angles(way));
                    // (Evenly over its time, however many frames that has; over a long one as a
                    // person does, on and on: the eyes move as the view turns.)
                    let within = if s > 1.0 { 0.3 } else { s - script.into };
                    let share = (dt / within.max(dt)).min(1.0) * FACING;
                    // (The short way round: due south, it went once about.)
                    let round = (y1 - y0 + PI).rem_euclid(2.0 * PI) - PI;
                    self.mouse_moved((-round * share, -(p1 - p0) * share));
                }
                Step::Walk(to, s) => self.walk_to(script, to, script.into + dt >= s),
                Step::Key(input, pressed) => self.input(input, pressed),
                Step::Wheel(notches) => self.wheel(notches),
                Step::Shot(name) => script.want(&name),
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                Step::Film(name, s, every) => {
                    script.film = Some((name, (s / FRAME) as u32, every.max(1), 0));
                }
                Step::Click(x, y, pressed) => self.click(x, y, pressed),
                Step::Tell => {
                    let (n, worst, all) = std::mem::take(&mut script.frames);
                    println!(
                        "{n} frames in {all:.1} s, the longest {:.0} ms",
                        worst * 1e3
                    );
                    self.tell(script);
                }
            }
            script.into += dt;
            if script.into < lasts {
                return;
            }
            script.into = 0.0;
            script.steps.pop_front();
            if lasts > 0.0 || !script.wanted.is_empty() {
                return;
            }
        }
    }

    /// Where a script's places are measured from.
    pub(super) fn places(&mut self, site: CogSite) {
        if let Some(script) = &mut self.script {
            script.site = Some(site);
        }
    }

    /// The walking keys held that lead `to` a place by the bench, tapped as one steps up to it;
    /// `over`, none are.
    fn walk_to(&mut self, script: &Script, to: DVec3, over: bool) {
        let stands = (self.planet.as_ref())
            .and_then(|p| Some(p.session.connection.avatar()?.position))
            .zip(script.site.as_ref());
        let Some((stands, site)) = stands else {
            return;
        };
        let up = site.up();
        let off = (site.at(to.x, 0.0, to.z) - stands).reject_from(up);
        let ahead = self.camera.forward().reject_from(up).normalize();
        let aside = ahead.cross(up);
        // (A few frames of every ten near it: that is a short step.)
        let short = script.into % (1.0 / 3.0) < 0.07;
        for (way, key) in [
            (ahead, "forward"),
            (-ahead, "back"),
            (aside, "right"),
            (-aside, "left"),
        ] {
            let left = off.dot(way);
            let held = !over && (left > 0.4 || left > 0.03 && short);
            if let Some(input) =
                (TABLE.iter().find(|e| e.id == key)).and_then(|e| e.default.first())
            {
                self.input(*input, held);
            }
        }
    }

    /// The mouse's button on a window that is open, at a picture's place (pixels).
    fn click(&mut self, x: f64, y: f64, pressed: bool) {
        use creeer_ui::egui::{Event, Modifiers, PointerButton, pos2};
        #[allow(clippy::cast_possible_truncation)] // a place on the screen
        let pos = pos2(x as f32, y as f32) / self.egui_ctx.pixels_per_point();
        let events = &mut self.egui_state.egui_input_mut().events;
        events.push(Event::PointerMoved(pos));
        events.push(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        });
    }

    /// What the game shows and says now, on the console.
    fn tell(&self, script: &Script) {
        let Some(planet) = &self.planet else {
            return;
        };
        let c = &planet.session.connection;
        let place = |p: DVec3| {
            script.site.as_ref().map_or(p, |s| {
                let d = p - s.ground;
                DVec3::new(d.dot(s.east), d.dot(s.up()), d.dot(s.north))
            })
        };
        println!(
            "stands {:.2}, eyes {:.3} looking {:.2}; hands {:?}; refused {:?}; noted {:?}",
            c.avatar().map_or(DVec3::ZERO, |a| place(a.position)),
            place(self.camera.position),
            script.site.as_ref().map_or(DVec3::ZERO, |s| {
                let f = self.camera.forward();
                DVec3::new(f.dot(s.east), f.dot(s.up()), f.dot(s.north))
            }),
            c.inventory.hands.as_ref().map(|h| &h.word),
            c.refused.as_ref().map(|r| &r.0),
            c.noted.as_ref().map(|n| &n.0),
        );
        let ground = script.site.as_ref().map_or(DVec3::ZERO, |s| s.ground);
        for (id, look) in &c.items {
            if let Some(pose) = c.poses().get(id) {
                let (at, up) = (pose.position, ground + pose.orientation * DVec3::Y);
                let full = look.hollow.map_or((0.0, 0.0), |h| (1e3 * h.full, h.kelvin));
                let (at, up, (deep, k)) = (place(at), place(up), full);
                let word = &look.word;
                println!("  {word} at {at:.3}, up {up:.2}: {deep:.1} mm deep, {k} K");
            }
        }
        for (id, solid) in &c.solids {
            if let Some(pose) = c.poses().get(id) {
                println!(
                    "  solid {id:?} at {:.4}, along {:.3}: {:.4} kg, {} cells, revision {}",
                    place(pose.position),
                    place(ground + pose.orientation * DVec3::X),
                    solid.mass(),
                    solid.cells().len(),
                    solid.revision
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_reads_as_a_player_plays() {
        assert_eq!(parse("  # nothing").unwrap(), None);
        assert_eq!(
            parse("mouse 10 -4 0.5 # a draw").unwrap(),
            Some(vec![Step::Mouse(10.0, -4.0, 0.5)])
        );
        assert_eq!(parse("tap take").unwrap().unwrap().len(), 3);
        assert_eq!(parse("click 10 20").unwrap().unwrap().len(), 4);
        assert!(parse("dance").is_err() && parse("down nothing").is_err());
    }
}
