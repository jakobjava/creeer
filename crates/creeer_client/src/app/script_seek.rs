//! A script's `seek stone 6 0.8` (the mouse turns the view to the nearest thing of that word at
//! least so long, cm, over seconds) and `go stick 40 0.8 9` (the same, walked to by the keys until
//! that near, m, for so long at most): things a player finds by looking, wherever they came to lie.
//! `get stone 6 9` does both and takes it.
//! `dark` is a dark stone, `tree` a trunk so thick, `bark` its side, to graze, `held` what the player's other hand has,
//! `log` a felled trunk where it is nearest, `logside` its upper edge as seen, to graze.

use super::script::Script;
use super::*;
use crate::bindings::TABLE;
use crate::loose_view::Thing;
use std::f64::consts::PI;

/// A stone darker than this (of 255) is `dark`.
const DARK: u8 = 60;

/// And a piece of something no longer than twice this (m) is a `flake`.
const CHIP: f64 = 0.04;

/// The mouse to turn the view by a radian (pixels, at the shipped sensitivity).
const FACING: f64 = 400.0;

impl Running {
    /// The nearest thing of `word` at least `long` (m) in its longest extent, as the player sees it.
    pub(super) fn sought(&self, word: &str, long: f64) -> Option<DVec3> {
        let planet = self.planet.as_ref()?;
        let c = &planet.session.connection;
        let (me, poses) = (c.avatar()?.position, c.poses());
        let (load, beside) = (c.own_load(), c.own_beside());
        if word == "held" {
            return Some(poses.get(&beside?)?.position);
        }
        if word.starts_with("log") || word == "stump" {
            return self.nearest_log(me, long, word);
        }
        let rocks = &planet.terrain.planet().geology.rocks;
        let is = |t: &Thing| {
            t.word.contains(word) || word == "dark" && t.colour.iter().all(|c| *c < DARK)
        };
        let lying = (planet.loose.as_ref()).map(|l| l.things(&c.taken, &c.laid, rocks));
        let lying = (lying.unwrap_or_default().into_iter())
            .filter(|t| is(t) && 2.0 * t.half.max_element() >= long)
            .map(|t| t.centre)
            .collect::<Vec<_>>();
        let laid = (c.laid.values())
            .filter(|l| l.word.contains(word) || l.material.contains(word))
            .filter(|l| 2.0 * l.half.max_element() >= long)
            .map(|l| l.centre);
        let bodies = (c.kinds.keys())
            .filter(|id| Some(**id) != load && Some(**id) != beside)
            .filter_map(|id| {
                let material = c.solids.get(id).map(|s| s.material.as_str());
                let called = c.items.get(id).map(|i| i.word.as_str());
                let is = [material, called]
                    .iter()
                    .flatten()
                    .any(|w| w.contains(word));
                let it = creeer_net::entity::Carried::new(*id, DVec3::ZERO, true);
                let load = crate::held_load::load(&it, &c.kinds, &poses)?;
                // (A piece struck off is known by its size.)
                let chip = word == "flake" && c.solids.contains_key(id);
                let is = is || chip && load.half.max_element() < CHIP;
                (is && 2.0 * load.half.max_element() >= long).then(|| load.held())
            });
        let up = me.normalize();
        let tree = (planet.trees.as_ref())
            .filter(|_| word == "tree" || word == "bark")
            .and_then(|trees| {
                let t = trees.nearest(me, long)?;
                Some((trees.axis(&t, 1.2), t))
            })
            .map(|(at, t)| {
                let aside = (at - me).cross(up).normalize_or_zero();
                let graze = if word == "bark" { 0.44 * t.dbh } else { 0.0 };
                at + aside * graze
            });
        (lying.into_iter().chain(laid).chain(bodies).chain(tree))
            .min_by(|a, b| (*a - me).length().total_cmp(&(*b - me).length()))
    }

    /// The nearest point to `me` of the middle line of a felled trunk so `long` (m), or its edge over it.
    fn nearest_log(&self, me: DVec3, long: f64, word: &str) -> Option<DVec3> {
        let c = &self.planet.as_ref()?.session.connection;
        let poses = c.poses();
        (c.kinds.iter())
            .filter_map(|(id, kind)| {
                let creeer_net::entity::Kind::Solid(told) = kind else {
                    return None;
                };
                let (solid, pose) = (c.solids.get(id)?, poses.get(id)?);
                let (lo, hi) = solid.bounds()?;
                let line = pose.orientation * DVec3::Z;
                let stump = line.dot(me.normalize()) > 0.95 && hi.z - lo.z < 1.6;
                if solid.pith.is_empty() || hi.z - lo.z < long || stump != (word == "stump") {
                    return None;
                }
                let from = pose.position + pose.orientation * told.local_pos;
                let along = (me - from).dot(line).clamp(lo.z + 0.3, hi.z - 0.3);
                let at = from + line * along;
                let aside = line.cross(at - self.camera.position).normalize_or_zero();
                let aside = aside * aside.dot(me).signum();
                let thick = (solid.volume() / (PI * (hi.z - lo.z))).sqrt();
                Some(at + aside * if word == "logside" { thick } else { 0.0 })
            })
            .min_by(|a, b| (*a - me).length().total_cmp(&(*b - me).length()))
    }

    /// The mouse moved a frame's part of the way that turns the view to point `to`.
    pub(super) fn turn_to(&mut self, to: DVec3, (s, into): (f64, f64), dt: f64) {
        let to = to - self.camera.position;
        let to = self.camera.frame.inverse() * to.normalize();
        let way = self.camera.frame.inverse() * self.camera.forward();
        let angles = |v: DVec3| {
            let yaw = creeer_math::det::atan2(-v.x, -v.z);
            (yaw, creeer_math::det::asin(v.y.clamp(-1.0, 1.0)))
        };
        let ((y1, p1), (y0, p0)) = (angles(to), angles(way));
        // (Evenly over its time, however many frames that has; over a long one as a
        // person does, on and on: the eyes move as the view turns.)
        let within = if s > 1.0 { 0.3 } else { s - into };
        let share = (dt / within.max(dt)).min(1.0) * FACING;
        // (The short way round: due south, it went once about.)
        let round = (y1 - y0 + PI).rem_euclid(2.0 * PI) - PI;
        self.mouse_moved((-round * share, -(p1 - p0) * share));
    }

    /// A frame's walking up to the nearest thing of `word`; whether it is `near` (m) by now.
    pub(super) fn go_to(
        &mut self,
        script: &mut Script,
        word: &str,
        long: f64,
        near: f64,
        dt: f64,
    ) -> bool {
        let me = (self.planet.as_ref())
            .and_then(|p| Some(p.session.connection.avatar()?.position))
            .unwrap_or(self.camera.position);
        let at = self.sought(word, long).unwrap_or(me);
        let left = (at - me).reject_from(me.normalize());
        let far = left.length();
        let speed = (std::mem::replace(&mut script.was, far) - far) / dt;
        // (Legs brake a walk at some 3 m/s².)
        let coasts = if (0.0..5.0).contains(&speed) {
            speed * speed / 6.0
        } else {
            0.0
        };
        // (Standing over it, it is stepped back from: at one's feet it is hard to see.)
        let over = far < 0.5 * near;
        let there = far < near + coasts && !over;
        self.turn_to(at, (9.0, 0.0), dt);
        // (A tree in the way is walked round.)
        let stuck = script.into % 2.0 > 1.4 && speed.abs() < 0.3;
        let aside = left.cross(me.normalize()).normalize_or_zero();
        let left = if stuck {
            aside
        } else if over {
            -left.normalize_or_zero() * 0.3
        } else {
            left
        };
        self.steps(left, script.into, there);
        there
    }

    /// A frame's fetching of the nearest thing of `word`; whether the hands have it by now.
    pub(super) fn get(&mut self, script: &mut Script, word: &str, long: f64, dt: f64) -> bool {
        let Some(planet) = self.planet.as_ref() else {
            return true;
        };
        let c = &planet.session.connection;
        let have = usize::from(c.own_load().is_some()) + usize::from(c.own_beside().is_some());
        let (had, pressed) = *script.got.get_or_insert((have, script.into));
        let on = (planet.aimed_now(&self.camera).filter(|t| t.in_reach))
            .zip(self.sought(word, long))
            .is_some_and(|(t, at)| {
                (t.loose.is_some() || t.aimed.body.is_some()) && t.aimed.point.distance(at) < 0.07
            });
        let key = (TABLE.iter().find(|e| e.id == "take")).and_then(|e| e.default.first().copied());
        let Some(key) = key else { return true };
        if have > had {
            self.input(key, false);
            script.got = None;
            return true;
        }
        let there = self.go_to(script, word, long, 0.8, dt);
        let since = script.into - pressed;
        if there && on && since > 1.2 {
            self.input(key, true);
            script.got = Some((had, script.into));
        } else if since > 0.08 {
            self.input(key, false);
        }
        false
    }

    /// The walking keys held that lead `off` from here.
    pub(super) fn steps(&mut self, off: DVec3, into: f64, over: bool) {
        let up = self.camera.frame * DVec3::Y;
        let ahead = self.camera.forward().reject_from(up).normalize();
        let aside = ahead.cross(up);
        // (A few frames of every ten near it: that is a short step.)
        let short = into % (1.0 / 3.0) < 0.07;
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

    /// What the game shows and says now, on the console.
    pub(super) fn tell(&self, script: &Script) {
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
        for laid in c.laid.values() {
            let size = laid.half * 2e3;
            let (word, at) = (&laid.word, place(laid.centre));
            println!("  laid {word} {} {size:.0} mm at {at:.3}", laid.material);
        }
        for (id, cut) in &c.trees {
            let (down, told) = (cut.down, cut.solid.len());
            println!(
                "  tree {id} cut at {:.2} m, down {down}, {told} bytes",
                cut.z
            );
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
