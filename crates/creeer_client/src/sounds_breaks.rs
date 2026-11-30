//! A structure coming apart, heard (ADR-0037; G2.11 Q: a bridge collapsing under its test
//! weights made no sound).
//!
//! The client is told a structure came apart only as what changed: the structure keeps its entity
//! with fewer members (or is left a lone node), and its pieces come into view as new entities.
//! It is not told which element broke (ADR-0037, Limits), and a nail pulled out leaves no member
//! missing at all: the bridge's collapse is mostly its joints. So it is heard from what changed:
//! - the structure's largest member it no longer has cracks, where it was;
//! - each piece that appears where it was (within two seconds of the change, either side: they
//!   come in the order the server's paced queue sends them) cracks as its largest member, where it
//!   appears, as loud as that member's breaking (`happenings::crack`); a piece of a single member
//!   (a board come loose) comes as a body of its own and cracks as itself.
//!
//! Members the server tells broken (`Plastic::broken`, and whatever stream B2 adds to tell which
//! element broke) crack as told (`Sounds::breaks`), and a structure so told is not guessed at here
//! for two seconds after (`told`): what it then loses is what was told.
//! A structure is seen with what came into view with it; that is never its piece (on joining, the
//! loose timber beside the bridge).

use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::{EntityId, Frame};
use std::collections::{HashMap, HashSet};

/// A structure's node 0's pose (where it is, how it is turned).
pub(crate) type Pose = (DVec3, DQuat);

/// How long a piece and the change it came of may be apart (s), and how far a piece may lie
/// outside the structure it came of (m: they fall as they part).
const WINDOW: f64 = 2.0;
const AROUND: f64 = 0.5;

/// A member to crack: of which entity, as which frame and pose, which member.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Crack {
    pub id: EntityId,
    pub frame: Frame,
    pub pose: Pose,
    pub member: u32,
}

/// A structure that came apart: where it was (its nodes' middle and reach), when, and since when
/// it was in view (what came into view with it is not its piece: the structure itself, or what
/// is seen together on joining).
#[derive(Clone, Debug)]
struct Came {
    centre: DVec3,
    reach: f64,
    at: f64,
    first: f64,
}

/// A structure as last seen: its frame, its pose (if told yet), since when it is in view.
#[derive(Debug)]
struct Seen {
    frame: Frame,
    pose: Option<Pose>,
    first: f64,
}

/// What has been seen of the structures, to hear them come apart.
#[derive(Debug, Default)]
pub(crate) struct Apart {
    seen: HashMap<EntityId, Seen>,
    came: Vec<Came>,
    waiting: Vec<(EntityId, f64)>,
    /// Structures told broken members, and when (the change that follows is what was told).
    told: HashMap<EntityId, f64>,
    /// The lone pieces seen.
    loose: HashSet<EntityId>,
}

/// What is in view this frame: the structures, each with its pose if the snapshots have it yet;
/// and the lone pieces, where each is (a structure's piece of a single member comes as a body of
/// its own: a colourless hull, not an item).
pub(crate) type Now<'a> = (
    &'a [(EntityId, &'a Frame, Option<Pose>)],
    &'a [(EntityId, Option<DVec3>)],
);

impl Apart {
    /// One frame at `clock` (s): the structures now (`now`: each with its pose, if the snapshots
    /// have it yet), the lone pieces now (`lone`: where each is), those whose breaks were told
    /// (`told`). Returns the members that crack, and the lone pieces that crack as themselves.
    pub(crate) fn step(
        &mut self,
        (now, lone): Now<'_>,
        told: &HashSet<EntityId>,
        clock: f64,
    ) -> (Vec<Crack>, Vec<EntityId>) {
        let mut cracks = Vec::new();
        self.told.extend(told.iter().map(|&id| (id, clock)));
        self.told.retain(|_, at| clock - *at <= WINDOW);
        for &(id, frame, pose) in now {
            let Some(old) = self.seen.get_mut(&id) else {
                let frame = frame.clone();
                let first = clock;
                self.seen.insert(id, Seen { frame, pose, first });
                self.waiting.push((id, clock));
                continue;
            };
            // (By their count: a large structure's members compared each frame cost tens of µs.)
            if old.frame.members.len() != frame.members.len() {
                let fewer = frame.members.len() < old.frame.members.len();
                let guess = fewer && !self.told.contains_key(&id);
                if let (true, Some(was)) = (guess, old.pose) {
                    self.came.push(came(old, was, clock));
                    if let Some(member) = crate::sounds_things::gone(&old.frame, frame) {
                        let frame = old.frame.clone();
                        cracks.push(Crack {
                            id,
                            frame,
                            pose: was,
                            member,
                        });
                    }
                }
                old.frame.clone_from(frame);
            }
            if pose.is_some() {
                old.pose = pose;
            }
        }
        // Gone from the world (or from view) whole: its pieces may be what appears.
        let ids: HashSet<EntityId> = now.iter().map(|n| n.0).collect();
        for (id, old) in &self.seen {
            if let (false, Some(pose)) = (ids.contains(id), old.pose) {
                self.came.push(came(old, pose, clock));
            }
        }
        self.seen.retain(|id, _| ids.contains(id));
        self.came.retain(|c| clock - c.at <= WINDOW);
        // The lone pieces come into view now wait as the structures do.
        let loose: HashSet<EntityId> = lone.iter().map(|l| l.0).collect();
        for id in &loose {
            if self.loose.insert(*id) {
                self.waiting.push((*id, clock));
            }
        }
        self.loose.retain(|id| loose.contains(id));
        // What came into view: each a piece if it lies where a structure came apart.
        let mut pieces = Vec::new();
        let mut waiting = std::mem::take(&mut self.waiting);
        waiting.retain(|&(id, since)| {
            let structure = now.iter().find(|n| n.0 == id);
            let (at, frame) = match (structure, lone.iter().find(|l| l.0 == id)) {
                (Some(&(_, frame, Some(pose))), _) => (middle(frame, pose), Some((frame, pose))),
                (None, Some(&(_, Some(at)))) => (at, None),
                // (Not placed yet by the snapshots.)
                _ => return (ids.contains(&id) || loose.contains(&id)) && clock - since <= WINDOW,
            };
            let piece = (self.came.iter()).any(|c| {
                let near = (at - c.centre).length() <= c.reach + AROUND;
                near && since > c.first && (c.at - since).abs() <= WINDOW
            });
            match frame {
                Some((frame, pose)) if piece => {
                    if let Some(member) = largest(frame) {
                        let frame = frame.clone();
                        cracks.push(Crack {
                            id,
                            frame,
                            pose,
                            member,
                        });
                    }
                }
                None if piece => pieces.push(id),
                _ => {}
            }
            // (Not a piece yet: it may be, until the change it came of is told.)
            !piece && clock - since <= WINDOW
        });
        self.waiting = waiting;
        (cracks, pieces)
    }
}

/// Structure `seen` at `pose` came apart at `at`.
fn came(seen: &Seen, pose: Pose, at: f64) -> Came {
    let frame = &seen.frame;
    let centre = middle(frame, pose);
    let reach = (frame.nodes.iter())
        .map(|n| (pose.0 + pose.1 * *n - centre).length())
        .fold(0.0, f64::max);
    let first = seen.first;
    Came {
        centre,
        reach,
        at,
        first,
    }
}

/// The middle of `frame`'s nodes at `pose`.
fn middle(frame: &Frame, (p, q): Pose) -> DVec3 {
    #[allow(clippy::cast_precision_loss)] // a few hundred nodes
    let n = frame.nodes.len().max(1) as f64;
    p + q * (frame.nodes.iter().copied().sum::<DVec3>() / n)
}

/// `frame`'s largest member: the thickest, then the longest, then the first (none: a lone node).
fn largest(frame: &Frame) -> Option<u32> {
    let size = |k: usize| {
        let radius = frame.radii.get(k).copied().unwrap_or(frame.radius);
        let [a, b] = frame.members[k];
        let length = match (frame.nodes.get(a as usize), frame.nodes.get(b as usize)) {
            (Some(a), Some(b)) => (*a - *b).length(),
            _ => 0.0,
        };
        (radius, length)
    };
    // (Backwards: of equals, `max_by` keeps the last.)
    (0..frame.members.len())
        .rev()
        .filter(|&k| size(k).0 > 0.0)
        .max_by(|&a, &b| {
            size(a)
                .partial_cmp(&size(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .and_then(|k| u32::try_from(k).ok())
}

#[cfg(test)]
#[path = "sounds_breaks_tests.rs"]
mod tests;
