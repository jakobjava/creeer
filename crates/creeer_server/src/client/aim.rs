//! What the player aims at (G1.4d, ADR-0027): the first thing a ray meets among the bodies as
//! the client draws them and the terrain, and the server tick it was seen at, so the server can
//! judge a reach for it as the player saw it (`world/reach.rs`). Bodies predicted with the
//! avatar are drawn at the avatar's own tick, the others a little in the past.

use super::Connection;
use creeer_math::glam::DVec3;
use creeer_net::entity::{EntityId, Kind, Shape as NetShape, SolidEntity};
use creeer_physics::world::hull::Hull;
use creeer_physics::world::ray::ground_ray;
use creeer_physics::world::shape::Shape;
use creeer_sim::TerrainGround;
use creeer_sim::character;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// What a ray met.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aimed {
    /// The body (none: the ground).
    pub body: Option<EntityId>,
    /// Where (the world's frame), and how far along the ray (m).
    pub point: DVec3,
    pub distance: f64,
    /// The server tick it was drawn at (fractional).
    pub seen: f64,
}

/// A swing as it began, captured at its start: its swing (timed by `creeer_sim`), its head
/// piece's mass (kg, for its sound's size).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapturedSwing {
    pub swing: creeer_sim::strike::Swing,
    pub head: f64,
}

/// The shapes rays are cast against, by entity: each one's reach about its pose (a ball it
/// lies within, from its kind's corners alone), and its shape, built the first time a ray
/// passes within that reach and kept while the entity is what it is (2026-10-28: a felled
/// part's hull of a few hundred corners took 0.7 ms to build, and every part's was built
/// anew at every aim, twice a frame: 6 ms a frame beside four felled trees). An editable
/// solid is likewise decoded once: its body kept under its spec's key (revision and byte
/// length — a cut bumps the revision, a spawn forgets the entry), rebuilt once per change
/// and culled by its own bounds radius on every aim after its decode. Before that first
/// decode it is not culled at all: a fixed blind reach missed long trunk solids on their
/// first aim across them, making strikes depend on aim history (review finding 1).
/// With the number built so far.
#[derive(Debug, Default)]
pub(crate) struct AimShapes(Mutex<BTreeMap<EntityId, AimCached>>, AtomicU64);

/// An entity's reach, and its shape once built (none: one aimed past). `spec_key` is a
/// solid's (revision, spec byte length) (0, 0 for other kinds, whose change forgets the
/// entry at spawn); a different key drops the built shape with it.
#[derive(Debug)]
struct AimCached {
    reach: f64,
    spec_key: (u32, usize),
    shape: Option<Option<Shape>>,
    solid: Option<Option<Vec<SolidPieceAim>>>,
}

/// One decoded piece of an editable solid for aiming: its exact body, the
/// bounding sphere about its own origin that culls it, and where it sits in
/// the entity's frame (identity for the root piece).
#[derive(Debug)]
struct SolidPieceAim {
    aim: SolidAim,
    local_pos: DVec3,
    local_turn: creeer_math::glam::DQuat,
}

/// A decoded editable solid for aiming: its exact body, and the bounding sphere about its
/// pose origin (m) that its local bounds lie within — the cull before its raycast.
#[derive(Debug)]
struct SolidAim {
    body: creeer_sim::solid::SolidBody,
    radius: f64,
}

/// A solid spec's cache key: its revision and spec byte length (O(1) — hashing the whole
/// spec on every aim kept per-aim cost O(spec bytes), review finding 2). Sound because a
/// solid's bytes for one entity only change two ways, both covered: a cut arrives as a
/// `SolidCut` that bumps the revision with the new bytes (`receive::solid_cut`), and a
/// whole-shape (re)spawn forgets this entry first (`receive.rs` Spawn, `held.rs` Despawn).
fn solid_key(sol: &SolidEntity) -> (u32, usize) {
    let total: usize = sol.spec.len() + sol.pieces.iter().map(|p| p.spec.len()).sum::<usize>();
    (sol.revision, total)
}

/// A decoded solid from its spec bytes, with the bounding sphere about its origin (m).
fn decode_solid(spec: &[u8]) -> Option<SolidAim> {
    let spec: creeer_sim::solid::codec::SolidSpec =
        creeer_math::codec::Reader::new(spec).get().ok()?;
    let body = creeer_sim::solid::SolidBody::from_spec(spec);
    let (lo, hi) = body.bounds()?;
    let mut radius = 0.0_f64;
    for x in [lo.x, hi.x] {
        for y in [lo.y, hi.y] {
            for z in [lo.z, hi.z] {
                radius = radius.max(DVec3::new(x, y, z).length());
            }
        }
    }
    Some(SolidAim { body, radius })
}

impl Connection {
    /// The shapes aimed at built so far (each once while its entity is what it is).
    pub fn aim_shapes_built(&self) -> u64 {
        self.aim_shapes.1.load(Ordering::Relaxed)
    }
}

impl AimShapes {
    /// Entity `id` is something else now, or gone.
    pub(crate) fn forget(&mut self, id: EntityId) {
        self.0
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id);
    }
}

/// A ball about an entity's pose that holds the shape `shape` gives it (m): never smaller than
/// that shape's own bounding radius, so a ray it keeps clear of misses the shape too.
fn reach_of(kind: &Kind) -> f64 {
    // A hull about its centroid: its corners are within twice their spread about their mean.
    let about_mean = |corners: &[DVec3]| {
        #[allow(clippy::cast_precision_loss)] // corners
        let mean = corners.iter().sum::<DVec3>() / corners.len().max(1) as f64;
        2.0 * corners
            .iter()
            .map(|c| (*c - mean).length())
            .fold(0.0, f64::max)
    };
    match kind {
        Kind::Body(shape, _) | Kind::Segment { shape, .. } => match shape {
            NetShape::Box(half) => half.length(),
            NetShape::Sphere(radius) => *radius,
            NetShape::Hull(corners) => about_mean(corners),
        },
        Kind::Character { .. } => character::torso().length(),
        Kind::Structure(_) => 0.0,
        // A solid's reach is its decoded bounds radius (set at decode); before that it is
        // not culled at all (see the aim loop) — any blind number here missed long solids.
        Kind::Solid(_) => 0.0,
    }
}

/// The shape an entity is drawn with, as the physics knows shapes (none: one aimed past).
fn shape(kind: &Kind) -> Option<Shape> {
    let net = match kind {
        Kind::Body(shape, _) | Kind::Segment { shape, .. } => shape,
        Kind::Character { fallen: false, .. } => {
            return Some(Shape::Box {
                half: character::torso(),
            });
        }
        // A fallen character's pelvis is among its segments; structures' members are not
        // aimed at yet.
        Kind::Character { .. } | Kind::Structure(_) => return None,
        // A felled stem is a born solid now, aimed cell-exact by `solid_ray` above.
        Kind::Solid(_) => return None,
    };
    Some(match net {
        NetShape::Box(half) => Shape::Box { half: *half },
        NetShape::Sphere(radius) => Shape::Sphere { radius: *radius },
        NetShape::Hull(corners) => Shape::Hull(Arc::new(Hull::new(corners).ok()?.0)),
    })
}

impl Connection {
    /// What the ray from `origin` along unit `direction` meets first within `length` (m): a
    /// body as drawn now (the player's own avatar left out), or the terrain.
    pub fn aim(&self, origin: DVec3, direction: DVec3, length: f64) -> Option<Aimed> {
        self.aim_skipping(origin, direction, length, None)
    }

    /// As [`Self::aim`], passing through `skip` too (what the hands hold, placing it).
    pub fn aim_skipping(
        &self,
        origin: DVec3,
        direction: DVec3,
        length: f64,
        skip: Option<EntityId>,
    ) -> Option<Aimed> {
        let own = self.welcome.as_ref().map(|w| w.avatar);
        let aside = |id: EntityId| Some(id) == own || Some(id) == skip;
        let predicted: Vec<EntityId> = (self.predicted.iter())
            .flat_map(|p| p.nearby().map(|(id, _)| id))
            .collect();
        let at_own = self.predicted.as_ref().and_then(|p| p.tick());
        let mut best: Option<Aimed> = None;
        let mut shapes = (self.aim_shapes.0.lock()).unwrap_or_else(PoisonError::into_inner);
        for (id, pose) in self.poses() {
            // A built structure (G2.3): rectangular timber against its exact box, round members
            // as capsules round their axes.
            if let Some(Kind::Structure(frame)) = self.kinds.get(&id)
                && !aside(id)
            {
                let hit = (frame.members.iter().zip(&frame.radii).enumerate())
                    .filter(|(_, (_, r))| **r > 0.0)
                    .filter_map(|(k, ([a, b], r))| {
                        let node = |idx: u32| {
                            frame
                                .nodes
                                .get(idx as usize)
                                .map(|n| pose.position + pose.orientation * *n)
                        };
                        let (wa, wb) = (node(*a)?, node(*b)?);
                        let rect = frame
                            .boxes
                            .get(k)
                            .copied()
                            .flatten()
                            .map(|(h, y)| (h, pose.orientation * y));
                        member_ray(origin, direction, (wa, wb), *r, rect)
                    })
                    .fold(None, |best: Option<f64>, t| {
                        Some(best.map_or(t, |b| b.min(t)))
                    });
                if let Some(t) = hit.filter(|t| *t <= length)
                    && best.is_none_or(|b| t < b.distance)
                {
                    best = Some(Aimed {
                        body: Some(id),
                        point: origin + direction * t,
                        distance: t,
                        seen: self.drawn_at,
                    });
                }
                continue;
            }
            let Some(kind) = (!aside(id)).then(|| self.kinds.get(&id)).flatten() else {
                continue;
            };
            // Too far from the line to reach it (its reach first, its shape's own radius
            // then) — except a solid not yet decoded: its true radius is unknown until
            // decoded, and any blind reach culls long trunk solids on a first aim across
            // them (history-dependent strikes, review finding 1). Such a solid decodes on
            // this aim (once per spec) and is culled by its true radius from then on.
            let along = (pose.position - origin).dot(direction);
            let off = (pose.position - origin - direction * along).length();
            let spec_key = match kind {
                Kind::Solid(sol) => solid_key(sol),
                _ => (0, 0),
            };
            let entry = shapes.entry(id).or_insert_with(|| AimCached {
                reach: reach_of(kind),
                spec_key,
                shape: None,
                solid: None,
            });
            if entry.spec_key != spec_key {
                *entry = AimCached {
                    reach: reach_of(kind),
                    spec_key,
                    shape: None,
                    solid: None,
                };
            }
            let solid_pending = matches!(kind, Kind::Solid(_)) && entry.solid.is_none();
            if !solid_pending && (off > entry.reach || along > length + entry.reach) {
                continue;
            }
            if let Kind::Solid(sol) = kind {
                let build = || {
                    self.aim_shapes.1.fetch_add(1, Ordering::Relaxed);
                    let root = decode_solid(&sol.spec)?;
                    let mut pieces = vec![SolidPieceAim {
                        aim: root,
                        local_pos: DVec3::ZERO,
                        local_turn: creeer_math::glam::DQuat::IDENTITY,
                    }];
                    for piece in &sol.pieces {
                        if let Some(aim) = decode_solid(&piece.spec) {
                            pieces.push(SolidPieceAim {
                                aim,
                                local_pos: piece.local_pos,
                                local_turn: piece.local_turn,
                            });
                        }
                    }
                    Some(pieces)
                };
                let Some(cached) = entry.solid.get_or_insert_with(build).as_ref() else {
                    continue;
                };
                let reach_all = cached
                    .iter()
                    .map(|p| p.local_pos.length() + p.aim.radius)
                    .fold(0.0, f64::max);
                let hit = (off <= reach_all && along <= length + reach_all).then(|| {
                    cached
                        .iter()
                        .filter_map(|p| {
                            let piece_pose = creeer_net::interp::Pose {
                                position: pose.position + pose.orientation * p.local_pos,
                                orientation: pose.orientation * p.local_turn,
                            };
                            solid_ray(&p.aim.body, piece_pose, origin, direction, length)
                        })
                        .fold(None, |best: Option<f64>, d| {
                            Some(best.map_or(d, |b| b.min(d)))
                        })
                });
                entry.reach = reach_all;
                if let Some(Some(d)) = hit
                    && best.is_none_or(|b| d < b.distance)
                {
                    best = Some(Aimed {
                        body: Some(id),
                        point: origin + direction * d,
                        distance: d,
                        seen: self.drawn_at,
                    });
                }
                continue;
            }
            let build = || {
                self.aim_shapes.1.fetch_add(1, Ordering::Relaxed);
                shape(kind)
            };
            let Some(shape) = entry.shape.get_or_insert_with(build).as_ref() else {
                continue;
            };
            if off > shape.bounding_radius() || along > length + shape.bounding_radius() {
                continue;
            }
            let Some((t, _)) = shape.ray(pose.position, pose.orientation, origin, direction) else {
                continue;
            };
            if t <= length && best.is_none_or(|b| t < b.distance) {
                let seen = match at_own {
                    Some(tick) if predicted.contains(&id) => f64::from(tick),
                    _ => self.drawn_at,
                };
                best = Some(Aimed {
                    body: Some(id),
                    point: origin + direction * t,
                    distance: t,
                    seen,
                });
            }
        }
        let within = best.map_or(length, |b| b.distance);
        if let Some(terrain) = &self.terrain
            && let Some(hit) = ground_ray(
                &TerrainGround(Arc::clone(terrain)),
                origin,
                direction,
                within,
            )
        {
            best = Some(Aimed {
                body: None,
                point: hit.point,
                distance: hit.distance,
                seen: self.drawn_at,
            });
        }
        best
    }
}

impl Connection {
    /// The load the player's own avatar carries, drawn in its hands: where it is from the
    /// avatar as both are drawn a little in the past (`interpolated`), from the avatar as
    /// predicted (`predicted`), so it moves with the hands (G1.4f: drawn in the past behind a
    /// predicted avatar, it floated behind them).
    pub(super) fn in_own_hands(
        &self,
        poses: &mut std::collections::BTreeMap<EntityId, creeer_net::interp::Pose>,
        interpolated: Option<creeer_net::interp::Pose>,
        predicted: creeer_net::interp::Pose,
    ) {
        let own = self.welcome.as_ref().map(|w| w.avatar);
        let carries = match own.and_then(|a| self.kinds.get(&a)) {
            Some(Kind::Character { carries, .. }) => carries.map(|c| c.load),
            _ => None,
        };
        let (Some(load), Some(from)) = (carries, interpolated) else {
            return;
        };
        if let Some(pose) = poses.get_mut(&load) {
            let back = from.orientation.conjugate();
            let (at, turn) = (
                back * (pose.position - from.position),
                back * pose.orientation,
            );
            pose.position = predicted.position + predicted.orientation * at;
            pose.orientation = (predicted.orientation * turn).normalize();
        }
    }
}

impl Connection {
    /// The fixed shapes the avatar's prediction meets (G1.7: the trunks about it, as the server
    /// lays them).
    pub fn set_statics(&mut self, statics: Vec<creeer_physics::world::shape::StaticShape>) {
        self.bump_poses();
        if let Some(p) = self.predicted.as_mut() {
            p.set_statics(statics);
        }
    }
}

#[path = "aim_strike.rs"]
mod strike_cmd;

#[path = "aim_rays.rs"]
mod rays;
use rays::{member_ray, solid_ray};

#[cfg(test)]
#[path = "aim_tests.rs"]
mod tests;
