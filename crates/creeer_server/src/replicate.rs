//! What clients are told of the entities: what each is when it comes into view, its state in
//! snapshots (its node 0's, quantised), and how a structure's shape changed for good.
//!
//! A structure is drawn from its node 0's state and its nodes' places relative to it (in
//! node 0's frame). Those are sent when it comes into view, and again for the nodes that
//! moved by more than [`SHAPE_TOLERANCE`] since they were last told, at most every
//! [`SHAPE_EVERY`] ticks, to everyone who has it: a frame bent in a crash is drawn bent,
//! while a frame swaying by a millimetre is drawn rigid. Every client is told the same
//! shape (the one [`Shapes`] keeps), so the changes fit what each has.

use crate::world::looks::Drawn;
use creeer_math::glam::DVec3;
use creeer_net::entity::{EntityId, Frame, Kind, Matter, Shape as NetShape};
use creeer_net::message::Plastic;
use creeer_net::quant::{BodyState, POSITION_SCALE, Quantised};
use creeer_physics::structure::Structure;
use creeer_physics::world::Body;
use creeer_physics::world::hull::Hull;
use creeer_physics::world::shape::Shape;
use std::collections::{HashMap, HashSet};

/// How far a node of a structure moves from where clients were told before they are told
/// again (m).
pub const SHAPE_TOLERANCE: f64 = 0.01;
/// Ticks between two shape changes of one structure at least.
pub const SHAPE_EVERY: u64 = 6;

/// What a client draws a body as (as `drawn`; `joined`: a joint's side).
pub fn kind(body: &Body, drawn: &Drawn, joined: bool) -> Kind {
    match drawn {
        Drawn::Person {
            player,
            look,
            fallen,
            carries,
        } => {
            return Kind::Character {
                player: player.clone(),
                look: look.clone(),
                fallen: *fallen,
                carries: *carries,
            };
        }
        Drawn::Segment { person, index } => {
            if let [(0, shape)] = body.shapes.as_slice() {
                return Kind::Segment {
                    person: *person,
                    index: *index,
                    shape: net_shape(shape),
                };
            }
        }
        Drawn::Solid {
            spec,
            revision,
            colour,
            foliage_seed,
            pieces,
            local_pos,
            glow,
        } => {
            return Kind::Solid(creeer_net::entity::SolidEntity {
                spec: spec.clone(),
                revision: *revision,
                // A compound is never client-predicted: its pieces move as one
                // body the client does not simulate.
                matter: Matter {
                    glow: *glow,
                    ..matter(body, joined || !pieces.is_empty(), *colour)
                },
                foliage_seed: *foliage_seed,
                pieces: pieces.clone(),
                local_pos: *local_pos,
            });
        }
        Drawn::Thing | Drawn::Item { .. } => {}
    }
    let colour = match drawn {
        Drawn::Item { colour } => Some(*colour),
        _ => None,
    };
    match body.shapes.as_slice() {
        [(0, shape)] if body.structure.element_count() == 0 => {
            Kind::Body(net_shape(shape), matter(body, joined, colour))
        }
        // One stiff thing of several shapes (a hooked bar): the hull about them, which a client
        // draws and aims by; it does not simulate it.
        shapes if body.structure.node_count() == 1 && shapes.len() > 1 => {
            match about(shapes) {
                // (An open box of a floor and walls is to clients the box about them, which they
                // may simulate as any other: they put nothing in it themselves.)
                NetShape::Hull(corners) if let Some(half) = boxed(&corners) => {
                    Kind::Body(NetShape::Box(half), matter(body, joined, colour))
                }
                shape => Kind::Body(shape, matter(body, true, colour)),
            }
        }
        _ => Kind::Structure(frame(&body.structure, &offsets(&body.structure))),
    }
}

/// What clients are told `body` is made of (as [`kind`] tells it), where its shape goes without it.
pub fn matter_of(body: &Body, drawn: &Drawn, joined: bool) -> Option<Matter> {
    match drawn {
        Drawn::Solid {
            colour,
            pieces,
            glow,
            ..
        } => Some(Matter {
            glow: *glow,
            ..matter(body, joined || !pieces.is_empty(), *colour)
        }),
        _ => match kind(body, drawn, joined) {
            Kind::Body(_, matter) => Some(matter),
            _ => None,
        },
    }
}

/// The hull about all of `shapes`, on one node.
fn about(shapes: &[(usize, Shape)]) -> NetShape {
    let corners = |shape: &Shape| match shape {
        Shape::Hull(hull) => hull.vertices().to_vec(),
        Shape::Box { half } => Hull::cuboid(*half).vertices().to_vec(),
        Shape::Sphere { radius } => Hull::cuboid(DVec3::splat(*radius)).vertices().to_vec(),
    };
    let points: Vec<DVec3> = shapes.iter().flat_map(|(_, s)| corners(s)).collect();
    let (hull, centre) = Hull::new(&points).expect("shapes make a hull");
    NetShape::Hull(hull.about(-centre).vertices().to_vec())
}

/// The half extents of the box these are the corners of, about its middle; none if they are not.
fn boxed(corners: &[DVec3]) -> Option<DVec3> {
    let half = corners.iter().fold(DVec3::ZERO, |m, c| m.max(c.abs()));
    let at = |c: &DVec3| (c.abs() - half).abs().max_element() < 1e-9;
    (corners.len() == 8 && corners.iter().all(at)).then_some(half)
}

/// A shape as clients are told it.
pub(crate) fn net_shape(shape: &Shape) -> NetShape {
    match shape {
        Shape::Box { half } => NetShape::Box(*half),
        Shape::Sphere { radius } => NetShape::Sphere(*radius),
        Shape::Hull(hull) => NetShape::Hull(hull.vertices().to_vec()),
    }
}

/// What a rigid body is made of, for a client's prediction (ADR-0025): a lone rigid body may
/// be predicted; a joint's side (a ragdoll's) or a held one (a character's) is the server's
/// alone.
fn matter(body: &Body, joined: bool, colour: Option<[u8; 3]>) -> Matter {
    let s = body.surface;
    Matter {
        mass: body.structure.total_mass(),
        friction: body.friction,
        restitution: body.restitution,
        surface: [s.youngs_modulus, s.poisson_ratio, s.rounding],
        predicted: !joined && !body.held && !body.structure.held_fast(0),
        colour,
        glow: None,
    }
}

/// A body's state as snapshots send it.
pub fn state(body: &Body) -> BodyState {
    let s = &body.structure;
    BodyState::new(
        s.position[0],
        s.orientation[0],
        (s.velocity[0], s.angular_velocity[0]),
        body.sleep.asleep,
    )
}

/// Each node's place relative to node 0, in node 0's frame, quantised.
fn offsets(s: &Structure) -> Vec<Quantised> {
    let back = s.orientation[0].conjugate();
    s.position
        .iter()
        .map(|p| Quantised::new(back * (*p - s.position[0]), POSITION_SCALE))
        .collect()
}

fn members(s: &Structure) -> (Vec<[u32; 2]>, Vec<bool>, f64) {
    let all = s.members();
    #[allow(clippy::cast_possible_truncation)] // fewer than 4 billion nodes
    let pairs = all.iter().map(|m| [m.0 as u32, m.1 as u32]).collect();
    let radius = all.iter().map(|m| m.2).fold(0.0, f64::max);
    (pairs, all.iter().map(|m| m.3).collect(), radius)
}

fn frame(s: &Structure, nodes: &[Quantised]) -> Frame {
    let (members, _, radius) = members(s);
    Frame {
        nodes: nodes.iter().map(|q| q.value(POSITION_SCALE)).collect(),
        members,
        radius,
        radii: s.members().iter().map(|m| m.2).collect(),
        boxes: s.member_boxes(),
    }
}

/// What clients were told of a structure's shape.
#[derive(Clone, Debug)]
struct Told {
    nodes: Vec<Quantised>,
    members: Vec<[u32; 2]>,
    broken: Vec<bool>,
    at: u64,
}

/// The shapes of the structures as clients were told them.
#[derive(Debug, Default)]
pub struct Shapes {
    told: HashMap<EntityId, Told>,
}

impl Shapes {
    /// What a client is told when structure `id` (`body`) comes into view: its shape as
    /// every client was told it (the changes since come to all alike).
    pub fn kind(
        &mut self,
        id: EntityId,
        body: &Body,
        (drawn, joined): (&Drawn, bool),
        tick: u64,
    ) -> Kind {
        let s = &body.structure;
        if *drawn != Drawn::Thing || s.element_count() == 0 {
            return kind(body, drawn, joined);
        }
        let told = self.told.entry(id).or_insert_with(|| {
            let (members, broken, _) = members(s);
            Told {
                nodes: offsets(s),
                members,
                broken,
                at: tick,
            }
        });
        let mut f = frame(s, &told.nodes);
        f.members.clone_from(&told.members);
        Kind::Structure(f)
    }

    /// The shape changes since clients were last told, of every structure they were told of
    /// in `bodies` (by id), updating what they are told.
    pub fn changes<'a>(
        &mut self,
        bodies: impl Iterator<Item = (EntityId, &'a Body)>,
        tick: u64,
    ) -> Vec<(EntityId, Plastic)> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for (id, body) in bodies {
            let Some(told) = self.told.get_mut(&id) else {
                continue;
            };
            seen.insert(id);
            // (Asleep ones too: one may have changed since it was last told and then slept.)
            let s = &body.structure;
            // (At once where a piece came off: drawn on as it was, a bench followed its broken
            // stub about for a tenth of a second.)
            if tick < told.at + SHAPE_EVERY && s.node_count() == told.nodes.len() {
                continue;
            }
            let now = offsets(s);
            let (members, broken, _) = members(s);
            let tolerance = SHAPE_TOLERANCE * POSITION_SCALE;
            #[allow(clippy::cast_precision_loss)] // steps of a millimetre
            let moved = |a: &Quantised, b: &Quantised| {
                let d = DVec3::from_array(std::array::from_fn(|k| (a.0[k] - b.0[k]) as f64));
                d.length() > tolerance
            };
            #[allow(clippy::cast_possible_truncation)] // fewer than 4 billion nodes
            let nodes: Vec<(u32, Quantised)> = now
                .iter()
                .enumerate()
                .filter(|(i, q)| told.nodes.get(*i).is_none_or(|t| moved(q, t)))
                .map(|(i, q)| (i as u32, *q))
                .collect();
            let new_members = (members != told.members).then(|| members.clone());
            let radii_if_new = new_members
                .is_some()
                .then(|| s.members().iter().map(|m| m.2).collect());
            let boxes_if_new = new_members.is_some().then(|| s.member_boxes());
            #[allow(clippy::cast_possible_truncation)]
            let newly_broken: Vec<u32> = broken
                .iter()
                .enumerate()
                .filter(|(i, b)| {
                    **b && (new_members.is_some() || !told.broken.get(*i).copied().unwrap_or(false))
                })
                .map(|(i, _)| i as u32)
                .collect();
            let shrunk = now.len() < told.nodes.len();
            if nodes.is_empty() && new_members.is_none() && newly_broken.is_empty() && !shrunk {
                continue;
            }
            told.nodes.resize(now.len(), Quantised::default());
            for (i, q) in &nodes {
                told.nodes[*i as usize] = *q;
            }
            told.members = members;
            told.broken = broken;
            told.at = tick;
            out.push((
                id,
                Plastic {
                    nodes,
                    members: new_members,
                    broken: newly_broken,
                    #[allow(clippy::cast_possible_truncation)] // fewer than 4 billion nodes
                    node_count: now.len() as u32,
                    radii: radii_if_new,
                    boxes: boxes_if_new,
                },
            ));
        }
        // Structures no longer in the world.
        self.told.retain(|id, _| seen.contains(id));
        out
    }
}

#[cfg(test)]
mod tests;
