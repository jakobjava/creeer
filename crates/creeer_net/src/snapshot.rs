//! Snapshots: the state of everything in a client's view, written against what the client
//! is known to have (delta compression), within a budget of bytes.
//!
//! The server keeps, per client, the snapshots it sent (what the client has after each:
//! [`Sender`]). A new one is written against the newest the client acknowledged: a body
//! whose quantised state has not changed since costs nothing, one that moved costs the
//! difference (a few bytes for a body that moved little), one new to the client its whole
//! state, one that left view a removal. Bodies are taken in order of priority (grown by
//! how long they waited, `importance` a tick) until the budget is spent; the others keep the
//! state the client has, which the server records as such, and wait with a higher priority.
//! The client keeps the snapshots it received ([`Receiver`]) and rebuilds each from its
//! baseline.

use crate::entity::EntityId;
use crate::quant::{BodyState, Quantised, Rotation};
use creeer_math::codec::{DecodeError, Reader, Writer};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

/// Snapshots kept on either side (at 30 a second, a second's worth: a client acknowledging
/// none in that long gets whole states).
pub const HISTORY: usize = 32;

/// Every state in a snapshot, by entity.
pub type States = BTreeMap<EntityId, BodyState>;

/// A snapshot as the client has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// The server's tick it was taken at.
    pub tick: u32,
    /// The newest of the client's inputs it includes.
    pub last_input: u32,
    /// The states of everything in view.
    pub states: States,
    /// Those whose state here is older than its tick: changed, but left out by the budget
    /// (the client keeps an earlier one). A client predicting bodies takes its own for them
    /// (ADR-0025). In order.
    pub stale: Vec<EntityId>,
}

// Entry flags: which parts follow.
const POSITION: u8 = 1;
const ROTATION: u8 = 2;
const VELOCITY: u8 = 4;
const SPIN: u8 = 8;
const ASLEEP: u8 = 16;
const REMOVED: u8 = 32;

/// The server's side for one client.
#[derive(Debug, Default)]
pub struct Sender {
    sent: VecDeque<Snapshot>,
    acked: u32,
    priority: HashMap<EntityId, f64>,
    /// Bodies whose state has been sent at least once: a body never sent yet
    /// has a kind on the client but no pose, so it jumps the budget queue
    /// (once) ahead of bodies merely waiting their turn since the last ack.
    ever_sent: std::collections::HashSet<EntityId>,
    /// Bodies that left view whose removal has not been emitted yet, in id
    /// order. A body leaves `has`/`ever_sent` only when its removal is
    /// actually emitted: until then the receiver still has it.
    pending_removals: BTreeSet<EntityId>,
}

impl Sender {
    /// The client has the snapshot of `tick` (and so every older one it acknowledged).
    pub fn ack(&mut self, tick: u32) {
        self.acked = self.acked.max(tick);
    }

    /// Forget everything sent: history, acknowledgement, waiting bodies and
    /// queued removals, so the next write is whole states against no baseline.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The snapshot of `tick` for the entities in view, `(id, state, importance)`, the
    /// client's newest input `last_input` included, in at most `budget` bytes: removals
    /// queued from earlier rounds go first, then changed states fill what remains. Of the
    /// entities `near` the client's avatar (in order), those the budget leaves out are
    /// listed as stale ([`Snapshot::stale`]).
    pub fn write(
        &mut self,
        tick: u32,
        last_input: u32,
        view: &[(EntityId, BodyState, f64)],
        (budget, near): (usize, &[EntityId]),
    ) -> Vec<u8> {
        let base = self.sent.iter().find(|s| s.tick == self.acked).cloned();
        let empty = States::new();
        let base_states = base.as_ref().map_or(&empty, |b| &b.states);
        let mut has = base_states.clone();
        let mut entries: Vec<(EntityId, Option<BodyState>)> = Vec::new();
        // What left view joins the removal queue, in id order. A queued body
        // back in view never left, from the receiver's side, so it drops out;
        // one the baseline no longer has needs no removal.
        let seen: BTreeSet<EntityId> = view.iter().map(|v| v.0).collect();
        self.pending_removals
            .retain(|id| !seen.contains(id) && base_states.contains_key(id));
        self.pending_removals
            .extend(base_states.keys().filter(|id| !seen.contains(id)).copied());
        // What changed, most waited for first.
        let mut changed: Vec<&(EntityId, BodyState, f64)> = view
            .iter()
            .filter(|(id, state, _)| base_states.get(id) != Some(state))
            .collect();
        for (id, _, importance) in &changed {
            *self.priority.entry(*id).or_default() += importance.max(1e-9);
        }
        // Never-yet-sent bodies first: their kind may already be drawn, but
        // without a state they have no pose at all (an invisible entity
        // until the budget reaches them, however near they are).
        changed.sort_by(|a, b| {
            let (na, nb) = (self.ever_sent.contains(&a.0), self.ever_sent.contains(&b.0));
            na.cmp(&nb).then_with(|| {
                let (pa, pb) = (self.priority[&a.0], self.priority[&b.0]);
                pb.total_cmp(&pa).then(a.0.cmp(&b.0))
            })
        });
        // The bodies near the client that changed may be listed as stale: their room is kept
        // (few: `predict::NEARBY`).
        let is_near = |id: &EntityId| near.binary_search(id).is_ok();
        let listed = changed.iter().filter(|c| is_near(&c.0)).count();
        // The 16-byte header allowance, as before, plus room for stale ids.
        let mut size = 16 + 3 * listed;
        // Removals first: a ghost body is a correctness defect, a stale pose
        // is not. Each costs its true encoded size in a removals-only run
        // (delta varint from the previous removal, plus the flag byte);
        // changed entries interleaved by id in the final sort can only
        // shrink those deltas, so this accounting never undercounts.
        let mut previous = 0u32;
        let mut emitted: Vec<EntityId> = Vec::new();
        for &id in &self.pending_removals {
            let cost = varint_len(u64::from(id.0 - previous)) + 1;
            if size + cost > budget {
                break;
            }
            size += cost;
            previous = id.0;
            emitted.push(id);
        }
        for id in emitted {
            entries.push((id, None));
            has.remove(&id);
            self.ever_sent.remove(&id);
            self.pending_removals.remove(&id);
        }
        let mut stale = Vec::new();
        for &&(id, state, _) in &changed {
            let cost = entry_size(base_states.get(&id), &state);
            if size + cost > budget {
                if is_near(&id) {
                    stale.push(id);
                }
                continue;
            }
            size += cost;
            entries.push((id, Some(state)));
            has.insert(id, state);
            self.ever_sent.insert(id);
            self.priority.remove(&id);
        }
        self.priority.retain(|id, _| seen.contains(id));
        entries.sort_by_key(|e| e.0);
        stale.sort_unstable();
        let bytes = encode(
            tick,
            base.as_ref().map(|b| b.tick),
            last_input,
            base_states,
            (&entries, &stale),
        );
        self.sent.push_back(Snapshot {
            tick,
            last_input,
            states: has,
            stale: Vec::new(),
        });
        while self.sent.len() > HISTORY {
            self.sent.pop_front();
        }
        bytes
    }
}

/// Bytes `Writer::varint` writes for `v`: LEB128, seven bits a byte.
fn varint_len(mut v: u64) -> usize {
    let mut n = 1;
    while v >= 0x80 {
        n += 1;
        v >>= 7;
    }
    n
}

/// About how many bytes an entry takes (for the budget).
fn entry_size(base: Option<&BodyState>, state: &BodyState) -> usize {
    let mut w = Writer::new();
    write_entry(&mut w, base, state);
    w.bytes().len() + 2
}

fn write_entry(w: &mut Writer, base: Option<&BodyState>, state: &BodyState) {
    let none = BodyState::default();
    let b = base.unwrap_or(&none);
    let mut flags = 0;
    // Whole states for what the client does not have; else only the parts that changed.
    if base.is_none() || state.position != b.position {
        flags |= POSITION;
    }
    if base.is_none() || state.rotation != b.rotation {
        flags |= ROTATION;
    }
    if base.is_none() || state.velocity != b.velocity {
        flags |= VELOCITY;
    }
    if base.is_none() || state.spin != b.spin {
        flags |= SPIN;
    }
    if state.asleep {
        flags |= ASLEEP;
    }
    w.u8(flags);
    if flags & POSITION != 0 {
        state.position.write(w, b.position);
    }
    if flags & ROTATION != 0 {
        state.rotation.write(w);
    }
    if flags & VELOCITY != 0 {
        state.velocity.write(w, b.velocity);
    }
    if flags & SPIN != 0 {
        state.spin.write(w, b.spin);
    }
}

fn encode(
    tick: u32,
    base: Option<u32>,
    last_input: u32,
    base_states: &States,
    (entries, stale): (&[(EntityId, Option<BodyState>)], &[EntityId]),
) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(u64::from(tick));
    // The baseline as how many ticks back (0: none).
    w.varint(base.map_or(0, |b| u64::from(tick - b)));
    w.varint(u64::from(last_input));
    w.varint(entries.len() as u64);
    let mut previous = 0u32;
    for (id, state) in entries {
        w.varint(u64::from(id.0 - previous));
        previous = id.0;
        match state {
            None => w.u8(REMOVED),
            Some(state) => write_entry(&mut w, base_states.get(id), state),
        }
    }
    // (Protocol 6 on.) What the budget left out, as id gaps.
    w.varint(stale.len() as u64);
    let mut previous = 0u32;
    for id in stale {
        w.varint(u64::from(id.0 - previous));
        previous = id.0;
    }
    w.finish()
}

/// The client's side.
#[derive(Debug, Default)]
pub struct Receiver {
    received: VecDeque<Snapshot>,
}

impl Receiver {
    /// Reads a snapshot and keeps it: the newest received if it is newer than all before.
    /// One older than the newest is kept too (for interpolation), unless its baseline is
    /// gone.
    ///
    /// # Errors
    /// If the bytes are not a snapshot, or its baseline is not here (it then is dropped:
    /// the server writes the next against what the client acknowledged).
    pub fn read(&mut self, bytes: &[u8]) -> Result<&Snapshot, DecodeError> {
        let mut r = Reader::new(bytes);
        let tick = small(&mut r)?;
        let back = small(&mut r)?;
        let last_input = small(&mut r)?;
        let base = if back == 0 {
            None
        } else {
            let at = tick
                .checked_sub(back)
                .ok_or_else(|| r.error("baseline before tick 0"))?;
            Some(
                self.received
                    .iter()
                    .find(|s| s.tick == at)
                    .ok_or_else(|| r.error("baseline not here"))?
                    .states
                    .clone(),
            )
        };
        let mut states = base.unwrap_or_default();
        let count = r.count(2)?;
        let mut id = 0u32;
        for _ in 0..count {
            id = id
                .checked_add(small(&mut r)?)
                .ok_or_else(|| r.error("entity id"))?;
            let id = EntityId(id);
            let flags = r.u8()?;
            if flags & REMOVED != 0 {
                states.remove(&id);
                continue;
            }
            let b = states.get(&id).copied().unwrap_or_default();
            let state = BodyState {
                position: part(&mut r, flags, POSITION, b.position, |r| {
                    Quantised::read(r, b.position)
                })?,
                rotation: part(&mut r, flags, ROTATION, b.rotation, Rotation::read)?,
                velocity: part(&mut r, flags, VELOCITY, b.velocity, |r| {
                    Quantised::read(r, b.velocity)
                })?,
                spin: part(&mut r, flags, SPIN, b.spin, |r| Quantised::read(r, b.spin))?,
                asleep: flags & ASLEEP != 0,
            };
            states.insert(id, state);
        }
        let count = r.count(1)?;
        let mut stale = Vec::with_capacity(count);
        let mut id = 0u32;
        for _ in 0..count {
            id = id
                .checked_add(small(&mut r)?)
                .ok_or_else(|| r.error("entity id"))?;
            stale.push(EntityId(id));
        }
        r.end()?;
        let snapshot = Snapshot {
            tick,
            last_input,
            states,
            stale,
        };
        let at = self.received.partition_point(|s| s.tick < tick);
        if self.received.get(at).is_some_and(|s| s.tick == tick) {
            self.received[at] = snapshot;
        } else {
            self.received.insert(at, snapshot);
        }
        while self.received.len() > HISTORY {
            self.received.pop_front();
        }
        self.received
            .iter()
            .find(|s| s.tick == tick)
            .ok_or_else(|| r.error("older than every snapshot kept"))
    }

    /// The newest snapshot received.
    pub fn newest(&self) -> Option<&Snapshot> {
        self.received.back()
    }

    /// The snapshots kept, oldest first.
    pub fn snapshots(&self) -> impl Iterator<Item = &Snapshot> {
        self.received.iter()
    }
}

fn small(r: &mut Reader<'_>) -> Result<u32, DecodeError> {
    u32::try_from(r.varint()?).map_err(|_| r.error("beyond 32 bits"))
}

fn part<T>(
    r: &mut Reader<'_>,
    flags: u8,
    bit: u8,
    unchanged: T,
    read: impl FnOnce(&mut Reader<'_>) -> Result<T, DecodeError>,
) -> Result<T, DecodeError> {
    if flags & bit != 0 {
        read(r)
    } else {
        Ok(unchanged)
    }
}

#[cfg(test)]
mod tests;
