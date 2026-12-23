//! The planet's ground, built structures, walkable bodies and sea as the characters' feet find
//! them (G1.3g; G3.0).
//!
//! Terrain is queried by marching a ray along `-up` (`creeer_physics::world::ray::ground_ray`)
//! rather than unconstrained 3D Newton steps: above a dug capsule or pit (such as the bridge
//! site's gully) the brush gradient points downward (`-up`) above its axis, which sent blind
//! Newton steps back up into thin air with an inverted normal. Walkable structures (bridge decks,
//! beams) and bodies (crates, loose boards) are collected once a frame from `Connection` so a
//! character standing or walking on a bridge stays planted on its deck, spanning gaps narrower
//! than a boot (`BOOT_SPAN`) as the physics footprint does (ADR-0042).

use crate::animate::feet::Ground;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::entity::{EntityId, Kind, Shape as NetShape};
use creeer_physics::world::ray::{capsule_ray, ground_ray};
use creeer_physics::world::shape::Shape;
use creeer_server::client::Connection;
use creeer_sim::solid::SolidBody;
use creeer_terrain::Terrain;
use std::collections::BTreeSet;

/// How far down from `at` a ground ray searches (m).
const MAX_DEPTH: f64 = 1.5;
/// Minimum distance below `at` for a body/structure hit (m): callers pass `at = foot + 0.5 * up`,
/// so anything nearer than 0.20 m is more than 0.30 m above the foot (an overhead handrail or
/// diagonal brace) and must not occlude the deck underneath.
const MIN_BODY_DEPTH: f64 = 0.20;
/// Half-boot horizontal span for bridging narrow gaps between deck boards (m).
const BOOT_SPAN: f64 = 0.10;
/// Minimum upward normal dot product for a walkable surface (rejects walls and undersides).
const MIN_FLOOR_UP: f64 = 0.25;

/// Hulls within this of a character are there to be stood on (m).
const STOOD_ON: f64 = 3.0;

/// Zero-allocation physics ground adapter over a borrowed [`Terrain`].
#[derive(Debug)]
struct TerrainRef<'a>(&'a Terrain);

impl creeer_physics::world::ground::Ground for TerrainRef<'_> {
    fn density_gradient(&self, p: DVec3) -> (f64, DVec3) {
        self.0.density_gradient(p)
    }
}

/// One walkable solid surface collected from the client's world snapshot for this frame.
#[derive(Clone, Debug)]
enum Walkable<'a> {
    Box {
        centre: DVec3,
        rot: DQuat,
        half: DVec3,
        radius: f64,
    },
    Sphere {
        centre: DVec3,
        radius: f64,
    },
    Capsule {
        a: DVec3,
        b: DVec3,
        radius: f64,
        mid: DVec3,
        bound: f64,
    },
    /// A stone, a branch, a slab: its hull.
    Hull {
        shape: Shape,
        centre: DVec3,
        rot: DQuat,
    },
    /// Worked wood or stone: its cells as they are now.
    Solid {
        body: &'a SolidBody,
        centre: DVec3,
        rot: DQuat,
        radius: f64,
    },
}

impl Walkable<'_> {
    /// Ray from `origin` along unit `dir` against this surface within `[min_t, max_t]`: `(t, normal)`.
    fn ray(&self, origin: DVec3, dir: DVec3, min_t: f64, max_t: f64) -> Option<(f64, DVec3)> {
        let (centre, bound) = match *self {
            Self::Box { centre, radius, .. } | Self::Sphere { centre, radius } => (centre, radius),
            Self::Capsule { mid, bound, .. } => (mid, bound),
            Self::Hull {
                ref shape, centre, ..
            } => (centre, shape.bounding_radius()),
            Self::Solid { centre, radius, .. } => (centre, radius),
        };
        let to = centre - origin;
        let along = to.dot(dir);
        if along < min_t - bound || along > max_t + bound {
            return None;
        }
        if (to - dir * along).length_squared() > bound * bound {
            return None;
        }
        let hit = match *self {
            Self::Box {
                centre, rot, half, ..
            } => Shape::Box { half }.ray(centre, rot, origin, dir),
            Self::Sphere { centre, radius } => {
                Shape::Sphere { radius }.ray(centre, DQuat::IDENTITY, origin, dir)
            }
            Self::Capsule { a, b, radius, .. } => capsule_ray(origin, dir, (a, b), radius),
            Self::Hull {
                ref shape,
                centre,
                rot,
            } => shape.ray(centre, rot, origin, dir),
            Self::Solid {
                body, centre, rot, ..
            } => {
                let back = rot.conjugate();
                body.raycast(back * (origin - centre), back * dir, max_t)
                    .map(|h| (h.distance, rot * h.normal))
            }
        }?;
        (hit.0 >= min_t && hit.0 <= max_t).then_some(hit)
    }
}

/// A planet's ground and walkable structures/bodies for the character animation.
pub struct PlanetGround<'a> {
    pub terrain: &'a Terrain,
    surfaces: Vec<Walkable<'a>>,
}

impl<'a> PlanetGround<'a> {
    /// Terrain only (for tests and scenes without built structures).
    pub fn terrain(terrain: &'a Terrain) -> Self {
        Self {
            terrain,
            surfaces: Vec::new(),
        }
    }

    /// Terrain plus every walkable structure member and rigid body drawn by `connection` this
    /// frame (skipping characters, ragdoll segments, broken members and loads currently carried).
    pub fn new(terrain: &'a Terrain, connection: &'a Connection) -> Self {
        let mut carried: BTreeSet<EntityId> = BTreeSet::new();
        for kind in connection.kinds.values() {
            if let Kind::Character {
                carries: Some(c), ..
            } = kind
            {
                carried.insert(c.load);
            }
        }
        let mut surfaces = Vec::new();
        let poses = connection.poses_shared();
        for (&id, pose) in poses.iter() {
            if carried.contains(&id) {
                continue;
            }
            let Some(kind) = connection.kinds.get(&id) else {
                continue;
            };
            match kind {
                Kind::Structure(frame) => {
                    let broken = connection.broken.get(&id);
                    for (k, ([ai, bi], &r)) in frame.members.iter().zip(&frame.radii).enumerate() {
                        if r <= 0.0
                            || u32::try_from(k)
                                .is_ok_and(|idx| broken.is_some_and(|b| b.contains(&idx)))
                        {
                            continue;
                        }
                        let Some(na) = frame.nodes.get(*ai as usize) else {
                            continue;
                        };
                        let Some(nb) = frame.nodes.get(*bi as usize) else {
                            continue;
                        };
                        let wa = pose.position + pose.orientation * *na;
                        let wb = pose.position + pose.orientation * *nb;
                        if let Some(([hy, hz], y_local)) = frame.boxes.get(k).copied().flatten() {
                            let along = wb - wa;
                            let len = along.length();
                            if len <= 1e-6 {
                                continue;
                            }
                            let x = along / len;
                            let yh = pose.orientation * y_local;
                            let y = (yh - x * yh.dot(x))
                                .try_normalize()
                                .unwrap_or_else(|| x.any_orthonormal_vector());
                            let rot = DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y)));
                            let half = DVec3::new(0.5 * len, hy, hz);
                            surfaces.push(Walkable::Box {
                                centre: 0.5 * (wa + wb),
                                rot,
                                half,
                                radius: half.length(),
                            });
                        } else {
                            let mid = 0.5 * (wa + wb);
                            surfaces.push(Walkable::Capsule {
                                a: wa,
                                b: wb,
                                radius: r,
                                mid,
                                bound: 0.5 * (wb - wa).length() + r,
                            });
                        }
                    }
                }
                Kind::Body(NetShape::Box(half), _) => {
                    surfaces.push(Walkable::Box {
                        centre: pose.position,
                        rot: pose.orientation,
                        half: *half,
                        radius: half.length(),
                    });
                }
                Kind::Body(NetShape::Sphere(radius), _) => {
                    surfaces.push(Walkable::Sphere {
                        centre: pose.position,
                        radius: *radius,
                    });
                }
                Kind::Body(NetShape::Hull(_), _) => {
                    if let Some(shape) = connection.hull_near(id, pose.position, STOOD_ON) {
                        surfaces.push(Walkable::Hull {
                            shape,
                            centre: pose.position,
                            rot: pose.orientation,
                        });
                    }
                }
                Kind::Solid(sol) => {
                    let pieces = sol.pieces.iter().map(|p| {
                        let at = pose.position + pose.orientation * p.local_pos;
                        (EntityId(p.id), at, pose.orientation * p.local_turn)
                    });
                    let root = (id, pose.position, pose.orientation);
                    for (id, centre, rot) in std::iter::once(root).chain(pieces) {
                        let Some(body) = connection.solids.get(&id) else {
                            continue;
                        };
                        let Some((lo, hi)) = body.bounds() else {
                            continue;
                        };
                        surfaces.push(Walkable::Solid {
                            body,
                            centre,
                            rot,
                            radius: lo.abs().max(hi.abs()).length(),
                        });
                    }
                }
                Kind::Character { .. } | Kind::Segment { .. } => {}
            }
        }
        Self { terrain, surfaces }
    }

    /// Nearest walkable body or structure surface below `at` along `-up` within
    /// `[MIN_BODY_DEPTH, max_depth]`.
    fn body_under(&self, at: DVec3, up: DVec3, max_depth: f64) -> Option<(f64, DVec3)> {
        let dir = -up;
        let mut best: Option<(f64, DVec3)> = None;
        for surface in &self.surfaces {
            let within = best.map_or(max_depth, |(t, _)| t);
            if let Some((t, n)) = surface.ray(at, dir, MIN_BODY_DEPTH, within)
                && n.dot(up) > MIN_FLOOR_UP
            {
                best = Some((t, n));
            }
        }
        best
    }

    /// Terrain surface below `at` along `-up` within `(0, max_depth]`.
    fn terrain_under(&self, at: DVec3, up: DVec3, max_depth: f64) -> Option<(f64, DVec3)> {
        let hit = ground_ray(&TerrainRef(self.terrain), at, -up, max_depth)?;
        (hit.distance > 0.0 && hit.normal.dot(up) > MIN_FLOOR_UP)
            .then_some((hit.distance, hit.normal))
    }
}

impl Ground for PlanetGround<'_> {
    fn under(&self, at: DVec3, up: DVec3) -> Option<(DVec3, DVec3)> {
        let mut best = self.body_under(at, up, MAX_DEPTH);
        let terrain_max = best.map_or(MAX_DEPTH, |(t, _)| t);
        if let Some(t_hit) = self.terrain_under(at, up, terrain_max) {
            best = Some(t_hit);
        }
        // If a foot sits over a narrow gap between deck boards (e.g. a 10 cm bridge deck gap),
        // span it when both sides of the boot rest on a higher walkable surface (ADR-0042).
        let centre_t = best.map_or(MAX_DEPTH, |(t, _)| t);
        if !self.surfaces.is_empty() && centre_t > 0.52 {
            let u = up.any_orthonormal_vector();
            let v = up.cross(u);
            let mut spanned: Option<(f64, DVec3)> = None;
            for axis in [u * BOOT_SPAN, v * BOOT_SPAN] {
                let Some((ta, na)) = self.body_under(at + axis, up, centre_t) else {
                    continue;
                };
                let Some((tb, nb)) = self.body_under(at - axis, up, centre_t) else {
                    continue;
                };
                let lower = if tb > ta { (tb, nb) } else { (ta, na) };
                if lower.0 < centre_t - 0.01 && spanned.is_none_or(|s| lower.0 < s.0) {
                    spanned = Some(lower);
                }
            }
            if let Some(hit) = spanned {
                best = Some(hit);
            }
        }
        best.map(|(t, n)| (at - up * t, n))
    }

    fn depth(&self, at: DVec3) -> f64 {
        let planet = self.terrain.planet();
        if planet.ocean.is_none() {
            return f64::NEG_INFINITY;
        }
        planet.datum.radius(at) - at.length()
    }
}

#[cfg(test)]
#[path = "people_ground_tests.rs"]
mod tests;
