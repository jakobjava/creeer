//! What there is to draw, built once per frame stamp (m14): the same build as
//! before, over the frame's one shared pose map, with the built snapshot kept
//! in the session's cache — a second ask in the stamp reuses it, and the next
//! stamp refills its vectors (clear + refill) instead of allocating fresh ones.

use super::{PlanetSession, SnapshotCache};
use crate::animate::Body;
use crate::people::DrawnPerson;
use crate::physics_sandbox::{Look, PhysicsSnapshot};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::channel::TICK_RATE;
use creeer_net::entity::{EntityId, Kind, Shape};
use creeer_net::interp::Pose;
use creeer_server::Connection;
use creeer_sim::character::bones;
use std::collections::BTreeMap;

impl PlanetSession {
    /// What there is to draw: every entity in view where it is drawn now. Built
    /// once per frame stamp; a repeat ask in the stamp returns the build, and
    /// the next stamp refills the cached vectors. (The returned snapshot is
    /// still owned, as callers outside this slice expect; the build — poses
    /// sampling, the per-character source clones, the part generation — runs
    /// once, not once per ask.)
    pub fn snapshot(&self) -> PhysicsSnapshot {
        let stamp = snapshot_stamp(&self.connection);
        let mut cache = self.snapshot_cache.borrow_mut();
        if let Some(hit) = cache.as_ref()
            && hit.stamp == stamp
        {
            return hit.snap.clone();
        }
        self.snapshot_builds.set(self.snapshot_builds.get() + 1);
        let poses = self.connection.poses_shared();
        let mut out = cache
            .take()
            .map_or_else(PhysicsSnapshot::default, |c: SnapshotCache| c.snap);
        clear_snapshot(&mut out);
        build_snapshot(&self.connection, &poses, &mut out);
        let built = out.clone();
        *cache = Some(SnapshotCache { stamp, snap: out });
        built
    }

    /// Snapshots actually built (one per frame stamp at most; tests).
    #[cfg(test)]
    pub(crate) fn snapshot_builds(&self) -> u64 {
        self.snapshot_builds.get()
    }
}

/// A stamp of everything a snapshot build reads: the poses sample's own stamp
/// (generation, drawn tick, newest snapshot, prediction, the steered hold)
/// plus the counts of the tables the build walks (kinds, items, ages, broken
/// members, swing aims), whose insertions and removals move a build.
fn snapshot_stamp(c: &Connection) -> u64 {
    let mut h = c.poses_stamp();
    let mut mix = |v: u64| {
        h = (h ^ v).wrapping_mul(0x0100_0000_01b3);
    };
    mix(u64::try_from(c.kinds.len()).unwrap_or(u64::MAX));
    mix(u64::try_from(c.items.len()).unwrap_or(u64::MAX));
    mix(u64::try_from(c.ages.len()).unwrap_or(u64::MAX));
    mix(u64::try_from(c.broken.len()).unwrap_or(u64::MAX));
    mix(u64::try_from(c.swing_aims.len()).unwrap_or(u64::MAX));
    h
}

/// Empties every vector (keeping its capacity for the refill) and resets the
/// scalars a build does not set, so a reused snapshot reads as a fresh one.
fn clear_snapshot(out: &mut PhysicsSnapshot) {
    out.boxes.clear();
    out.spheres.clear();
    out.hulls.clear();
    out.beams.clear();
    out.walls.clear();
    out.box_heat.clear();
    out.box_look.clear();
    out.box_age.clear();
    out.people.clear();
    out.beam_heat.clear();
    out.things.clear();
    out.foliage.clear();
    out.trees.clear();
    out.fire = None;
    out.heat = None;
    out.drive = None;
    out.fluids = None;
    out.step_ms = 0.0;
    out.time = 0.0;
    out.counts = (0, 0, 0);
}

/// Fills `out` (already cleared) with every entity in view at its drawn pose
/// in `poses`, as the uncached build did.
fn build_snapshot(c: &Connection, poses: &BTreeMap<EntityId, Pose>, out: &mut PhysicsSnapshot) {
    // The made tools in hands, drawn in them, not as bodies (G1.10).
    let in_hand: std::collections::BTreeSet<EntityId> = (c.kinds.values())
        .filter_map(|k| match k {
            Kind::Character { carries, .. } => carries.map(|c| c.load),
            _ => None,
        })
        .filter(|t| c.items.get(t).is_some_and(|l| l.grip.is_some()))
        .collect();
    for (id, kind) in &c.kinds {
        let Some(pose) = poses.get(id) else { continue };
        let (p, q) = (pose.position, pose.orientation);
        match kind {
            Kind::Body(Shape::Box(half), matter) => {
                // Its age as of the moment drawn (G1.3c).
                let age = c.ages.get(id).map_or((0.0, 0.0), |a| {
                    let exposure = a.exposure_at(c.drawn_at(), TICK_RATE);
                    #[allow(clippy::cast_possible_truncation)] // years and a share
                    let drawn = (exposure as f32, a.wear as f32);
                    drawn
                });
                // An item (G2.11): a block of its material, as what it is (`part_view.rs`).
                if let Some(colour) = matter.colour {
                    let hollow = c.items.get(id).and_then(|l| l.hollow.as_ref());
                    if let Some(hollow) = hollow.filter(|h| 2.0 * h.wall < half.min_element()) {
                        crate::vessel_view::vessel(&mut out.things, (p, q), *half, colour, hollow);
                        continue;
                    }
                    out.things.push(crate::part_view::block(
                        id.0,
                        (p, q),
                        *half,
                        colour,
                        (age, matter.mass),
                    ));
                    continue;
                }
                out.boxes.push((p, q, *half));
                out.box_look.push(Look::Crate);
                out.box_age.push(age);
            }
            // An item (a cobble, G2.11) as a stone in its rock's colour; else the sandbox's ball.
            Kind::Body(Shape::Sphere(radius), matter) => match matter.colour {
                Some(colour) => out.things.push(crate::part_view::Thing {
                    form: crate::part_view::Form::Lump(DVec3::splat(*radius)),
                    ..crate::part_view::block(id.0, (p, q), DVec3::ZERO, colour, ((0.0, 0.0), 0.0))
                }),
                None => out.spheres.push((p, *radius)),
            },
            // A character (G1.3e): standing, its body's frame; fallen, its segments'.
            Kind::Character {
                look,
                fallen,
                carries,
                ..
            } => {
                let body = if *fallen {
                    fallen_bones(*id, (p, q), c, poses).map(Body::Fallen)
                } else {
                    Some(Body::Standing(p, q))
                };
                // A made tool in hand (G1.10), drawn there, not as its body.
                let made = (carries.and_then(|t| c.items.get(&t.load)))
                    .and_then(|l| Some((l.parts.clone(), l.grip?)));
                if let Some(body) = body {
                    let look = look.clone();
                    // Its drawn swing aims at its locked target's elevation.
                    let swing_pitch = c.swing_aims.get(id).map(|a| {
                        let up = q * DVec3::Y;
                        let to = a.point - creeer_sim::reach::shoulders(p, up);
                        creeer_math::det::atan2(to.dot(up), to.reject_from(up).length())
                    });
                    out.people.push(DrawnPerson {
                        key: id.0,
                        look,
                        body,
                        swing: c.swinging(*id),
                        captured: c.captured_swing(*id),
                        swing_pitch,
                        swing_aim: c.swing_aims.get(id).map(|a| a.point),
                        in_hand: Vec::new(),
                        holding: (carries.filter(|_| made.is_none())) // G2.10
                            .and_then(|h| crate::held_load::load(&h, &c.kinds, poses)),
                        steadying: carries.and_then(|h| {
                            crate::held_load::steadied(h.steadies?, &c.kinds, poses) // (or lying)
                        }),
                        made,
                    });
                }
            }
            // Drawn with its person.
            Kind::Segment { .. } => {}
            // An item's hull (a stone, a rod, a made thing's pieces: G1.6c, G2.11) as what it
            // is (`part_view.rs`); a colourless one, a broken structure's lone piece, fitted
            // as its member's piece (`part_fit.rs`).
            Kind::Body(Shape::Hull(corners), matter) => {
                if in_hand.contains(id) {
                    continue;
                }
                let parts = c.items.get(id).map_or(&[][..], |l| l.parts.as_slice());
                let at = (p, q);
                if let (Some(item), Some(colour)) = (c.items.get(id), matter.colour) {
                    let look = (colour, &item.heat);
                    let (things, grain) = (&mut out.things, item.grain);
                    if crate::heap_view::heap(things, at, corners, look, grain, id.0) {
                        continue;
                    }
                }
                if !parts.is_empty() || matter.colour.is_some() {
                    let colour = matter.colour.unwrap_or([128, 120, 110]);
                    crate::part_view::item(&mut out.things, at, corners, colour, parts, id.0);
                } else {
                    out.things.extend(crate::part_fit::piece(id.0, at, corners));
                }
            }
            // Drawn by `tree_view.rs` and `solid_view.rs`.
            Kind::Solid(_) => {}
            Kind::Structure(frame) => {
                let broken = c.broken.get(id);
                // Built by hand (it has fastened joints, radius 0, or rectangular timber
                // sections): its members as wood (`part_view::Made::Built`, G2.11), coalesced
                // along straight runs so subdivided planks look continuous (`member_runs.rs`);
                // else (a steel frame) as tubes.
                let built = frame.radii.contains(&0.0) || frame.boxes.iter().any(Option::is_some);
                #[allow(clippy::cast_possible_truncation)] // fewer than 4 billion
                let is_broken = |k: usize| broken.is_some_and(|set| set.contains(&(k as u32)));
                if built {
                    crate::member_runs::emit(&mut out.things, id.0, frame, (p, q), is_broken);
                }
                for (k, [a, b]) in frame.members.iter().enumerate() {
                    let (Some(na), Some(nb)) =
                        (frame.nodes.get(*a as usize), frame.nodes.get(*b as usize))
                    else {
                        continue;
                    };
                    let gone = is_broken(k);
                    // Each member at its own radius; fastened joints are not drawn (G2.3).
                    let radius = frame.radii.get(k).copied().unwrap_or(frame.radius);
                    if radius > 0.0 && (!built || gone) {
                        let ends = (p + q * *na, p + q * *nb);
                        out.beams.push((ends.0, ends.1, radius, 0.0, gone));
                    }
                }
            }
        }
    }
    for stream in c.streams() {
        crate::vessel_view::stream(&mut out.things, stream);
    }
    crate::people_held::take(&mut out.people, &mut out.things);
    let asleep = c
        .receiver()
        .newest()
        .map_or(0, |s| s.states.values().filter(|s| s.asleep).count());
    out.counts = (c.kinds.len(), asleep, 0);
    out.time = c.drawn_at() / f64::from(TICK_RATE);
}

/// The bones of the fallen person at `pelvis`: each segment's from its entity, none until all in view.
fn fallen_bones(
    id: EntityId,
    pelvis: (DVec3, DQuat),
    c: &Connection,
    poses: &BTreeMap<EntityId, Pose>,
) -> Option<Vec<Frame64>> {
    let mut at = vec![None; bones::SEGMENT_NAMES.len()];
    at[0] = Some(pelvis);
    for (segment, kind) in &c.kinds {
        if let Kind::Segment { person, index, .. } = kind
            && *person == id
            && let (Some(slot), Some(pose)) = (at.get_mut(usize::from(*index)), poses.get(segment))
        {
            *slot = Some((pose.position, pose.orientation));
        }
    }
    let at: Option<Vec<(DVec3, DQuat)>> = at.into_iter().collect();
    Some(bones::fallen_bones(&at?))
}
