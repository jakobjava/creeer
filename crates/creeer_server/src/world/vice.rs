//! Bench vices (ADR-0149): a jaw drawn up to a bench's front edge by screws. What is let go of
//! between the two is gripped: drawn flat against the edge and held there until it is taken out.
//! Held so it is worked as it is anywhere (`stroke.rs`, `pare.rs`); sawn in two, what is still
//! between the jaws stays and the rest falls.
//!
//! What it holds, and the jaw itself, stand fast on the bench: screwed up, a joiner's vice holds
//! with some kilonewtons of friction, tens of times what a hand puts on a saw. They go where the
//! bench goes.

use super::*;
use creeer_math::Frame64;
use creeer_math::glam::DQuat;
use creeer_physics::structure::Support;
use creeer_sim::vices::Measures;

#[path = "vice_hands.rs"]
mod hands;
#[path = "vice_mount.rs"]
mod mount;
#[path = "vice_save.rs"]
mod save;

/// Let go of so nearly level with the edge (the cosine: 25 degrees), a piece is drawn flat to it.
const NEARLY: f64 = 0.9;
/// So far beyond the open jaws its middle may still be (m): a hand sets it down a hair off.
const BESIDE: f64 = 0.02;
/// The jaws hold what has wood between them at places so far apart (m), down to this under the top.
const FELT: f64 = 0.02;
const EDGE: f64 = 0.05;
/// How far off a vice a piece is looked for that was sawn off what it holds (m).
const NEAR: f64 = 0.8;
/// How soon a piece is drawn flat (1/s).
const DRAWS: f64 = 10.0;

/// A piece in it: how it is held (off the mouth), and the revision of its shape seen last.
#[derive(Clone, Debug)]
struct Held {
    id: EntityId,
    at: Frame64,
    /// How it lies flat to the edge, while it is drawn there.
    flat: Frame64,
    revision: u32,
}

/// A vice on a bench.
#[derive(Clone, Debug)]
pub(super) struct Vice {
    /// The bench, and the part of it that the vice is on.
    host: (EntityId, usize),
    /// Its mouth there (that part's frame): the middle of the edge's top; x along the edge,
    /// y up, z out to the jaw.
    mouth: Frame64,
    measures: Measures,
    /// The jaw, then its screws.
    parts: Vec<EntityId>,
    /// How far open the jaw is (m), and how far it goes for what is in it.
    open: f64,
    holds: Vec<Held>,
    grips: f64,
    /// Where the mouth was last (the world).
    seen: Option<Frame64>,
}

/// The vices of a world.
pub(super) type Vices = Vec<Vice>;

impl ServerWorld {
    pub(super) fn pose_of(&self, id: EntityId) -> Option<Frame64> {
        self.node_pose((id, 0))
    }

    fn node_pose(&self, (id, node): (EntityId, usize)) -> Option<Frame64> {
        let s = &self.world.bodies[self.index(id)?].structure;
        Some(Frame64::new(*s.position.get(node)?, s.orientation[node]))
    }

    /// Held, `id` goes by the bench and the vice that grip it: they touch it all over.
    fn grips(&mut self, v: &Vice, id: EntityId) {
        self.stands_fast(id, true);
        for by in v.parts.iter().chain([&v.host.0]) {
            if let (Some(i), Some(j)) = (self.index(*by), self.index(id)) {
                self.world.let_pass(i, j);
            }
        }
    }

    /// Freed, it goes by them until it is clear of them (`parting.rs`).
    fn frees(&mut self, by: &[EntityId], id: EntityId) {
        self.stands_fast(id, false);
        self.changes_hands(id);
        for by in by {
            self.part((*by, id));
        }
    }

    /// Body `id` stands fast from now on, or is free again. (Who calls says if clients
    /// are told: one that is worked is another body after every cut, held anew.)
    fn stands_fast(&mut self, id: EntityId, fast: bool) {
        let Some(i) = self.index(id) else { return };
        let b = &mut self.world.bodies[i];
        if b.structure.held_fast(0) == fast {
            return;
        }
        let support = if fast {
            Support::Clamped
        } else {
            Support::Free
        };
        b.structure.set_support(0, support);
        b.solver.refactor(&b.structure);
        b.solver.reset_history(&b.structure);
        b.wake();
    }

    pub(super) fn stand_at(&mut self, id: EntityId, at: Frame64) {
        let Some(i) = self.index(id) else { return };
        let b = &mut self.world.bodies[i];
        (b.structure.position[0], b.structure.orientation[0]) = (at.position, at.rotation);
        (b.structure.velocity[0], b.structure.angular_velocity[0]) = (DVec3::ZERO, DVec3::ZERO);
        b.solver.reset_history(&b.structure);
        b.wake();
    }

    /// The jaws of a vice's jaw `id`, for clients to put something between them.
    pub(super) fn jaws_of(&self, id: EntityId) -> Option<creeer_net::message::Jaws> {
        let v = self.vices.iter().find(|v| v.parts.first() == Some(&id))?;
        let screws = v.measures.screws;
        Some(creeer_net::message::Jaws {
            half: 0.5 * v.measures.jaw,
            opens: v.measures.opens,
            between: screws.aside - screws.radius,
            over: screws.under - screws.radius,
        })
    }

    /// Whether `id` is a part of a vice.
    pub(super) fn is_vice(&self, id: EntityId) -> bool {
        self.vices.iter().any(|v| v.parts.contains(&id))
    }

    /// Whether `id` is a vice's: the bench it is on, a part of it, or what it holds.
    pub(super) fn of_a_vice(&self, id: EntityId) -> bool {
        let on = |v: &Vice| v.host.0 == id;
        self.vices.iter().any(on) || self.is_vice(id) || self.in_vice(id)
    }

    /// Whether a vice holds `id`.
    pub(super) fn in_vice(&self, id: EntityId) -> bool {
        (self.vices.iter()).any(|v| v.holds.iter().any(|h| h.id == id))
    }

    /// Before the step: every vice where its bench is, its jaw wound to what is in it.
    pub(super) fn vices_before(&mut self) {
        let mut vices = std::mem::take(&mut self.vices);
        // (Gone with its bench: what it held is free.)
        vices.retain(|v| {
            let stays = self.node_pose(v.host).is_some();
            if !stays {
                for id in v.parts.iter().chain(v.holds.iter().map(|h| &h.id)) {
                    self.stands_fast(*id, false);
                    self.changes_hands(*id);
                }
            }
            stays
        });
        for v in &mut vices {
            self.vice_step(v);
            self.lets_in(v);
        }
        self.vices = vices;
    }

    fn vice_step(&mut self, v: &mut Vice) {
        let Some(mouth) = self.node_pose(v.host).map(|h| h * v.mouth) else {
            return;
        };
        // (It stands off the mouth as that was: the bench has given since.)
        self.worked_in(v, v.seen.unwrap_or(mouth));
        let to = if v.holds.is_empty() {
            v.measures.opens
        } else {
            v.grips
        };
        let step = (to - v.open).clamp(-v.measures.closes * DT, v.measures.closes * DT);
        let moved = v.seen.is_none_or(|s| {
            (s.position - mouth.position).length() > 1e-9
                || s.rotation.dot(mouth.rotation).abs() < 1.0 - 1e-15
        });
        v.open += step;
        if moved || step.abs() > 0.0 {
            let places = v.measures.places(v.open);
            for (id, at) in v.parts.iter().zip(places) {
                self.stand_at(*id, mouth * at);
            }
            v.seen = Some(mouth);
        }
        for h in &mut v.holds {
            let drawn = h.at != h.flat;
            if drawn {
                let near = (h.flat.position - h.at.position).length() < 1e-5
                    && h.flat.rotation.dot(h.at.rotation).abs() > 1.0 - 1e-10;
                let share = if near { 1.0 } else { DRAWS * DT };
                h.at = Frame64::new(
                    h.at.position.lerp(h.flat.position, share),
                    h.at.rotation.slerp(h.flat.rotation, share).normalize(),
                );
            }
            if moved || drawn {
                self.stand_at(h.id, mouth * h.at);
            }
        }
    }

    /// Worked since, or sawn in two, what is still between the jaws of `v` is held where it is, and
    /// the rest is free.
    fn worked_in(&mut self, v: &mut Vice, mouth: Frame64) {
        let same =
            |h: &Held| (self.solids.bodies.get(&h.id)).is_some_and(|s| s.revision == h.revision);
        if v.holds.iter().all(same) {
            return;
        }
        let near: Vec<EntityId> = (self.solids.bodies.keys().copied())
            .filter(|id| !self.in_hands(*id) && !self.building.built.contains_key(id))
            .filter(|id| {
                (self.pose_of(*id)).is_some_and(|p| (p.position - mouth.position).length() < NEAR)
            })
            .collect();
        let was = std::mem::take(&mut v.holds);
        for id in near {
            let known = was.iter().any(|h| h.id == id);
            let Some(at) = self.pose_of(id).map(|p| mouth.inverse() * p) else {
                continue;
            };
            let fast = self.is_between(id, at, v);
            if fast {
                let revision = self.solids.bodies[&id].revision;
                v.holds.push(Held {
                    id,
                    at,
                    flat: at,
                    revision,
                });
            }
            if fast {
                self.grips(v, id);
                if !known {
                    self.changes_hands(id);
                }
            } else if known {
                let by: Vec<EntityId> = v.parts.iter().copied().chain([v.host.0]).collect();
                self.frees(&by, id);
            }
        }
    }

    /// Whether solid `id`, `at` off the mouth, has wood between the jaws.
    fn is_between(&self, id: EntityId, at: Frame64, v: &Vice) -> bool {
        let Some(solid) = self.solids.bodies.get(&id) else {
            return false;
        };
        let off = at.inverse();
        let way = off.rotation * DVec3::Z;
        #[allow(clippy::cast_possible_truncation)] // some thirty places
        let many = (0.5 * v.measures.jaw.x / FELT) as i32;
        (-many..=many).any(|k| {
            [0.3, 0.6, 0.9].iter().any(|deep| {
                let from = DVec3::new(FELT * f64::from(k), -EDGE * deep, -0.005);
                let from = off.transform_point(from);
                solid.raycast(from, way, v.grips + 0.01).is_some()
            })
        })
    }

    /// Solid `id` was let go of: between the jaws of a vice that is empty, it is gripped.
    pub(super) fn vice_takes(&mut self, id: EntityId) {
        let Some(at) = self.pose_of(id) else { return };
        let mut vices = std::mem::take(&mut self.vices);
        for v in vices.iter_mut().filter(|v| v.holds.is_empty()) {
            let Some(mouth) = self.node_pose(v.host).map(|h| h * v.mouth) else {
                continue;
            };
            let at = mouth.inverse() * at;
            let Some((flat, thick)) = self.flat_in(id, at) else {
                continue;
            };
            let open = v.measures.opens;
            let mid = at.position.z;
            if thick > open || !(-BESIDE..open + BESIDE).contains(&mid) {
                continue;
            }
            v.grips = thick;
            if !self.is_between(id, flat, v) {
                continue;
            }
            v.holds.push(Held {
                id,
                at,
                flat,
                revision: self.solids.bodies[&id].revision,
            });
            self.grips(v, id);
            self.changes_hands(id);
            break;
        }
        self.vices = vices;
    }

    /// How solid `id`, `at` off a mouth, lies flat to the edge there, and how thick it is so (m):
    /// if its broad side is nearly along it already.
    fn flat_in(&self, id: EntityId, at: Frame64) -> Option<(Frame64, f64)> {
        let solid = self.solids.bodies.get(&id)?;
        let (lo, hi) = solid.bounds()?;
        let size = hi - lo;
        let thin = [DVec3::X, DVec3::Y, DVec3::Z]
            .into_iter()
            .min_by(|a, b| size.dot(*a).total_cmp(&size.dot(*b)))?;
        let way = at.rotation * thin;
        let way = if way.z < 0.0 { -way } else { way };
        if way.z < NEARLY {
            return None;
        }
        let turn = (DQuat::from_rotation_arc(way, DVec3::Z) * at.rotation).normalize();
        let cells = solid.cells();
        let deep = || (cells.iter().flat_map(|c| &c.vertices)).map(|p| (turn * *p).z);
        let (near, far) = (
            deep().fold(f64::MAX, f64::min),
            deep().fold(f64::MIN, f64::max),
        );
        let on = DVec3::new(at.position.x, at.position.y, -near);
        Some((Frame64::new(on, turn), far - near))
    }

    /// `id` is to be taken: out of the vice that holds it and all else there, unless it is one itself.
    pub(super) fn vice_lets_go(&mut self, id: EntityId) -> Result<(), String> {
        if self.is_vice(id) {
            return Err("it is fixed to the bench".into());
        }
        let mut out = Vec::new();
        for v in &mut self.vices {
            if v.holds.iter().any(|h| h.id == id) {
                let by: Vec<_> = v.parts.iter().copied().chain([v.host.0]).collect();
                // (The jaw is opened for it: whatever else was between them is held by nothing.)
                out.extend(
                    std::mem::take(&mut v.holds)
                        .iter()
                        .map(|h| (by.clone(), h.id)),
                );
            }
        }
        for (by, id) in out {
            self.frees(&by, id);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "vice_save_tests.rs"]
mod save_tests;
#[cfg(test)]
#[path = "vice_tests.rs"]
pub(crate) mod tests;
