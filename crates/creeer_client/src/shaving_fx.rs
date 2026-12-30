//! Shavings (ADR-0137): what a pushed edge takes off curls up over the blade as it goes, as long
//! and as wide as the stroke was and wound as its thickness lets it, and drops when the stroke
//! is done. Their matter is the server's, laid down as chips below the work (`world/pare.rs`);
//! here is only how they look, so nothing can be done with one.
//!
//! Along the grain a shaving holds together; one of end grain is all short fibre and breaks up.

use crate::solid_meshes::SolidPaint;
use creeer_math::Frame64;
use creeer_math::det;
use creeer_math::glam::{DMat3, DQuat, DVec3, Vec3};
use creeer_net::entity::EntityId;
use creeer_render::{Instance, Material, MeshArena, MeshId, Scene};
use creeer_server::Connection;
use creeer_sim::solid::SolidBody;
use std::collections::VecDeque;

#[path = "shaving_shape.rs"]
mod shape;
use shape::{NEWEST, Size, curl, wound};

/// Shavings lying about at most: the oldest goes for a new one.
const MOST: usize = 80;
/// How long one of end grain gets before it breaks (m), and any (m).
const BREAKS: f64 = 0.014;
const LONGEST: f64 = 0.6;
/// Shorter than this it is dust (m).
const DUST: f64 = 2.5e-3;
/// A stroke that has not gone on for this long is done (s).
const DONE: f64 = 0.25;
/// How near before the edge, and to each side of its middle, it pushes others aside (m).
const SWEPT: (f64, f64) = (0.012, 0.06);
const GRAVITY: f64 = 9.81;
/// So light, the air holds it back (1/s).
const AIR: f64 = 3.5;
/// Farther from the work than this it is not looked after (m).
const FAR: f64 = 0.10;

/// A pushed edge at work: on which solid, where, along what, pressed into it, which way.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pushed {
    pub body: EntityId,
    pub on: DVec3,
    pub into: DVec3,
    pub way: DVec3,
    /// How thick a shaving it takes and half its edge, where it is laid out (m).
    pub takes: Option<(f64, DVec3)>,
}

/// The one on the blade.
#[derive(Debug)]
struct Growing {
    size: Size,
    material: Material,
    token: Option<u16>,
    /// The middle of the edge that takes it, its length's way, the wood's normal and the way it
    /// goes.
    at: DVec3,
    along: DVec3,
    out: DVec3,
    way: DVec3,
    idle: f64,
    brittle: bool,
    mesh: Option<MeshId>,
    /// How long it was when drawn (m).
    drawn: f64,
}

/// One come off.
#[derive(Debug)]
struct Loose {
    mesh: MeshId,
    material: Material,
    frame: Frame64,
    radius: f64,
    speed: DVec3,
    spin: f64,
    lies: bool,
}

/// All of them.
#[derive(Debug, Default)]
pub(crate) struct Shavings {
    growing: Option<Growing>,
    loose: VecDeque<Loose>,
    /// Where the server last had the edge (the world), on which solid.
    seen: Option<(EntityId, DVec3)>,
    /// The lying one looked after next.
    next: usize,
}

/// The newest strip of `solid` near `on` (its frame): its end, its half and its depth, and how
/// thick what comes off there is (none if that is not to be told).
fn newest(solid: &SolidBody, on: DVec3, way: DVec3) -> Option<(DVec3, DVec3, Option<f64>)> {
    let s = solid.shaved.last()?;
    if (s.to - on).length() > FAR {
        return None;
    }
    let normal = (s.to - s.from).cross(s.half).normalize_or_zero();
    let normal = if normal.dot(s.to)
        < solid
            .bounds()
            .map_or(0.0, |(lo, hi)| (lo + hi).dot(normal) * 0.5)
    {
        -normal
    } else {
        normal
    };
    let ahead = s.to + way * 2e-3;
    let thick = s.depth - solid.off_at(ahead, normal, normal.dot(s.to));
    Some((s.to, s.half, (thick > 1e-5).then_some(thick)))
}

impl Shavings {
    /// A frame of them: the one on the blade grows by what the server took (`edge`: the blade, if
    /// one is pushed now), the loose fall.
    pub fn frame(
        &mut self,
        (c, edge): (&Connection, Option<Pushed>),
        paint: impl Fn(EntityId) -> Option<SolidPaint>,
        arena: &mut MeshArena,
        dt: f64,
    ) {
        if let Some(e) = edge {
            self.sweep(&e);
            self.grow(c, e, paint);
        } else {
            self.seen = None;
        }
        if let Some(g) = &mut self.growing {
            g.idle += dt;
            let longest = if g.brittle { BREAKS } else { LONGEST };
            if edge.is_none() || g.idle > DONE || g.size.long > longest {
                self.drop_it(arena);
            } else if g.size.long > g.drawn + 1e-3 {
                let mesh = curl(g.size, g.token);
                g.mesh = Some(match g.mesh {
                    Some(id) => arena.replace(id, &mesh),
                    None => arena.add(&mesh),
                });
                g.drawn = g.size.long;
            }
        }
        self.fall(c, dt);
    }

    fn grow(&mut self, c: &Connection, e: Pushed, paint: impl Fn(EntityId) -> Option<SolidPaint>) {
        let (Some(solid), Some(pose)) = (c.solids.get(&e.body), c.poses().get(&e.body).copied())
        else {
            return;
        };
        let own = pose.orientation.inverse();
        let (on, way) = (own * (e.on - pose.position), own * e.way);
        let laid = (e.takes).map(|(thick, half)| (on, own * half, Some(thick)));
        let Some((to, half, thick)) = laid.or_else(|| newest(solid, on, way)) else {
            return;
        };
        let world = pose.position + pose.orientation * to;
        let was = self.seen.replace((e.body, world));
        // How far the server's edge has gone since: what came off meanwhile.
        let gone = match was {
            Some((id, was)) if id == e.body => (world - was).dot(e.way),
            _ => 0.0,
        };
        if let Some(g) = &mut self.growing {
            // It rides on the blade.
            g.at += (e.on - g.at).dot(e.way) * e.way;
            g.way = e.way;
        }
        if !(1e-4..FAR).contains(&gone) {
            return;
        }
        // What of the edge had wood under it, a little back.
        let under = solid.under_line(own * -e.into, to - way * (0.5 * gone), half);
        let (Some(first), Some(last)) = (under.first(), under.last()) else {
            return;
        };
        let wide = (last.1 - first.0) * half.length();
        let mid = to + half * (0.5 * (first.0 + last.1));
        let (at, along) = (
            pose.position + pose.orientation * mid,
            pose.orientation * half.normalize_or_zero(),
        );
        if let Some(g) = &mut self.growing {
            g.size.long += gone;
            g.size.wide = g.size.wide.max(wide);
            if let Some(t) = thick {
                g.size.thick += (t - g.size.thick) * 0.3;
            }
            (g.along, g.out, g.idle) = (along, -e.into, 0.0);
            g.at += (at - g.at).dot(along) * along;
        } else if let Some(paint) = paint(e.body) {
            self.growing = Some(Growing {
                size: Size {
                    long: gone,
                    wide,
                    thick: thick.unwrap_or(1e-4),
                },
                material: paint.fresh(),
                token: paint.cut_token,
                at: at + e.way * (e.on - at).dot(e.way),
                along,
                out: -e.into,
                way: e.way,
                idle: 0.0,
                brittle: solid
                    .grain
                    .is_some_and(|g| (own * e.into).dot(g).abs() > 0.7),
                mesh: None,
                drawn: 0.0,
            });
        }
    }

    /// What lies before the edge is pushed aside by it.
    fn sweep(&mut self, e: &Pushed) {
        let along = e.way.cross(e.into);
        for l in self.loose.iter_mut().filter(|l| l.lies) {
            let off = l.frame.position - e.on;
            let (ahead, beside) = (off.dot(e.way), off.dot(along));
            let near = (-l.radius..l.radius + SWEPT.0).contains(&ahead);
            if near && beside.abs() < SWEPT.1 && off.dot(e.into).abs() < 0.03 {
                let chance = (l.radius * 91_997.0).fract() - 0.5;
                l.speed = e.way * 0.5 - e.into * 0.5 + along * (0.9 * chance);
                l.lies = false;
            }
        }
    }

    /// The one on the blade comes off it.
    fn drop_it(&mut self, arena: &mut MeshArena) {
        let Some(g) = self.growing.take() else { return };
        let Some(mesh) = g.mesh else { return };
        if g.size.long < DUST {
            arena.remove(mesh);
            return;
        }
        if self.loose.len() >= MOST
            && let Some(old) = self.loose.pop_front()
        {
            arena.remove(old.mesh);
        }
        // (No two fall alike: by how long they came out.)
        let chance = (g.size.long * 7919.0).fract() - 0.5;
        self.loose.push_back(Loose {
            mesh,
            material: g.material,
            frame: g.frame(),
            radius: wound(g.size).1,
            speed: g.way * (0.25 + 0.2 * chance) + g.out * 0.45 + g.along * (0.25 * chance),
            spin: -9.0 - 8.0 * chance,
            lies: false,
        });
    }

    fn fall(&mut self, c: &Connection, dt: f64) {
        let dt = dt.min(0.05);
        let under = |from: DVec3, up: DVec3, far: f64| c.aim_skipping(from, -up, far, c.own_load());
        for l in self.loose.iter_mut().filter(|l| !l.lies) {
            let up = l.frame.position.normalize();
            l.speed = (l.speed - up * (GRAVITY * dt)) * det::exp(-AIR * dt);
            let step = l.speed * dt;
            let down = (-step.dot(up)).max(0.0);
            // (From a little over it: it may have touched already.)
            let hit = under(l.frame.position + up * l.radius, up, 2.0 * l.radius + down);
            if let Some(hit) = hit.filter(|_| l.speed.dot(up) < 0.0) {
                l.frame.position = hit.point + up * l.radius;
                l.lies = true;
                // It comes to lie on its side.
                let axis = l.frame.rotation * DVec3::Y;
                let flat = axis
                    .reject_from(up)
                    .normalize_or(up.any_orthonormal_vector());
                let round = DQuat::from_axis_angle(up, 1.6 * ((l.radius * 7919.0).fract() - 0.5));
                l.frame.rotation =
                    (round * DQuat::from_rotation_arc(axis, flat) * l.frame.rotation).normalize();
                continue;
            }
            l.frame.position += step;
            let turn = DQuat::from_axis_angle(DVec3::Y, l.spin * dt);
            l.frame.rotation = (l.frame.rotation * turn).normalize();
        }
        // What it lies on may have gone: one is looked after a frame.
        if !self.loose.is_empty() {
            self.next = (self.next + 1) % self.loose.len();
            let l = &mut self.loose[self.next];
            if l.lies {
                let up = l.frame.position.normalize();
                l.lies =
                    under(l.frame.position + up * l.radius, up, 2.0 * l.radius + 0.004).is_some();
                if !l.lies {
                    l.speed = DVec3::ZERO;
                }
            }
        }
    }

    /// Adds them to the scene.
    pub fn draw(&self, scene: &mut Scene) {
        let grown = (self.growing.iter()).filter_map(|g| Some((g.mesh?, g.frame(), g.material)));
        let loose = self.loose.iter().map(|l| (l.mesh, l.frame, l.material));
        for (mesh, frame, material) in grown.chain(loose) {
            scene.add(
                mesh,
                Instance {
                    frame,
                    scale: Vec3::ONE,
                    material,
                    heat: None,
                },
            );
        }
    }
}

impl Growing {
    /// Its middle and how it is turned: its y along the edge, its x the way it goes, wound up
    /// over the edge.
    fn frame(&self) -> Frame64 {
        let x = self.along.cross(self.out);
        let ahead = if x.dot(self.way) < 0.0 { -1.0 } else { 1.0 };
        let (x, y) = (x * ahead, self.along * ahead);
        let turn = DQuat::from_mat3(&DMat3::from_cols(x, y, self.out)).normalize();
        // The newest of it lies on the edge.
        let (s, c) = det::sin_cos(NEWEST);
        let r = wound(self.size).1;
        Frame64::new(self.at - (x * c + self.out * s) * r, turn)
    }
}

impl crate::solid_view::SolidView {
    /// The shavings a pushed edge takes, in the look of the wood it is on.
    pub(crate) fn draw_shavings(
        &mut self,
        work: (&Connection, Option<Pushed>),
        arena: &mut MeshArena,
        scene: &mut Scene,
        dt: f64,
    ) {
        let entities = &self.entities;
        let paint = |id: EntityId| {
            let of = |k: &(EntityId, u32)| k.0 == id;
            (entities.iter()).find(|(k, _)| of(k)).map(|(_, s)| s.paint)
        };
        self.shavings.frame(work, paint, arena, dt);
        self.shavings.draw(scene);
    }
}

#[cfg(test)]
#[path = "shaving_fx_tests.rs"]
mod tests;
