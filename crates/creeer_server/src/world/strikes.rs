//! Strikes (G1.4e, ADR-0027 decision 5): a player strikes what they reach (`reach.rs`) with the
//! tool in hand. The swing starts when they ask and its blow falls when this swing's own raise
//! and downswing are done (`strike::Swing::to_blow`, from the tool in hand when it began —
//! the same law the client draws and hears by: one function in `creeer_sim`), on the point as
//! it has moved with its body, if still within reach; a swing that lands on nothing is a
//! [`Miss`] told to the striker, never a silent nothing. A swing at a time, one a
//! `strike::CYCLE`. The blow is a collision of the tool's effective mass at its striking point,
//! moving at its swing's speed, with the body's effective mass there (`creeer_sim::strike`): an
//! impulse along the head's path, in the plane through the shoulders, the point and up. On the
//! ground it digs (G1.5, `digging.rs`): bare hands too, in loose ground.

use super::*;
use creeer_math::glam::DQuat;
use creeer_net::message::Target;
use creeer_net::predict::MOST_BUFFER;
use creeer_sim::{reach, strike};

#[path = "strikes_fall.rs"]
mod fall;
pub use fall::{Blow, Miss, Report, SparkBurst};

/// What a swing will strike: the ground at a point, or a point on a body's node (in its frame).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Aim {
    Ground(DVec3),
    Body(EntityId, usize, DVec3),
    /// A standing tree (G1.7, `felling.rs`), by its id: the aimed point (m, world) and
    /// the player's look (unit, world), locked with the swing as a body's point is.
    Tree(u64, DVec3, DVec3),
    /// What lies on the ground (G1.6c), by its id: made a body when the blow falls (`loose.rs`).
    Lying(u64),
}

/// A swing on its way.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Swinging {
    by: EntityId,
    /// The head it strikes with, locked when it began (W3-4): the swing's numbers
    /// were already locked by the strike-timing law; its head is locked with them,
    /// so a tool swapped mid-raise changes neither (a blow with empty hands still
    /// misses, as that law has it).
    locked: Option<super::locked_head::LockedHead>,
    started: u64,
    /// The swing as it began (its raise, downswing and spin), timed by [`strike::swing_of`]
    /// from what was in hand then: the hand that lets go mid-swing still misses on this
    /// swing's clock, it does not retime it.
    swing: strike::Swing,
    /// The tick its blow falls (`started` + its `to_blow`, inside its cycle).
    due: u64,
    /// Whether its blow has fallen (landed or missed): a due tick passed while its span
    /// runs must not fall twice.
    done: bool,
    aim: Aim,
    /// Where it was aimed when it began (m, world): where its miss falls if its target
    /// is gone by the blow.
    at_start: DVec3,
}

// [`Blow`], [`Miss`] and [`Report`] live in `strikes_fall` (where swings land).

impl Swinging {
    pub(super) fn striker(&self) -> EntityId {
        self.by
    }

    /// The tick its span is over and the next may begin.
    pub(super) fn over(&self) -> u64 {
        self.started + ticks(self.swing.span())
    }

    /// The body it is aimed at, until its blow has fallen, and the tick it is over.
    pub(super) fn on_body(&self) -> Option<(EntityId, u64)> {
        match self.aim {
            Aim::Body(id, ..) if !self.done => Some((id, self.over())),
            _ => None,
        }
    }
}

/// Ticks in `seconds`, rounded.
fn ticks(seconds: f64) -> u64 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // seconds, not ages
    let n = (seconds / DT).round() as u64;
    n
}

impl ServerWorld {
    /// Avatar `by` strikes `target` with the tool its player holds, the swing begun at tick
    /// `started` (both the world's): its player's own tick, a few ahead of the server's while its
    /// inputs wait; taken as now if it is past, and at most the jitter buffer's ticks ahead.
    pub(super) fn strike(
        &mut self,
        by: EntityId,
        target: &Target,
        started: f64,
    ) -> Result<(), String> {
        let ready = self.ready_to_swing(by, started, target.body.is_none())?;
        let reached = self.reached(by, target.body, target.at, target.seen)?;
        let aim = match (target.body, reached.body) {
            (Some(id), Some((index, node))) => {
                let s = &self.world.bodies[index].structure;
                let local = s.orientation[node].conjugate() * (reached.point - s.position[node]);
                Aim::Body(id, node, local)
            }
            _ => Aim::Ground(reached.point),
        };
        self.begin_swing(by, ready, aim, reached.point);
        Ok(())
    }

    /// The head avatar `by` holds now, as a swing locks it (W3-4): the held item's
    /// head piece — its contact profile, its material's hardness from pack data
    /// (0 where no densities loaded, as the former held-head reader had it), its
    /// material id. None: bare hands (or a bulk, which has no head).
    pub(super) fn lock_head(&self, by: EntityId) -> Option<super::locked_head::LockedHead> {
        let held = self.carried(by)?;
        let item = self.held_item(by)?;
        let head = item.head()?.clone();
        let profile = head.contact();
        // GS-3: the head piece's edge axis in the locked entity's frame,
        // captured now (a made tool's head-part turn folded in; a single
        // piece's body frame is its piece frame). The pose it is read
        // under is the entity's at the blow (`locked_edge_world`).
        let (axis_form, axis_turn) = match &item {
            creeer_sim::items::Item::Made(a) => {
                let part = &a.parts[a.swinging().head];
                (part.piece.form, part.turn)
            }
            creeer_sim::items::Item::Piece(p, _) => (p.form, DQuat::IDENTITY),
            creeer_sim::items::Item::Bulk(_) => (head.form, DQuat::IDENTITY),
        };
        Some(super::locked_head::LockedHead {
            entity: Some(held),
            profile,
            hardness_pa: self
                .items
                .densities
                .as_ref()
                .and_then(|d| d.hardness(&head.material))
                .unwrap_or(0.0),
            material: head.material.clone(),
            edge_axis_piece: super::locked_head::edge_axis_of(axis_form, profile, axis_turn),
            mark_style: head.working.as_ref().and_then(|w| w.mark_style()),
        })
    }

    /// The locked head's edge axis in the world at the blow along `drive` (GS-3): the
    /// locked entity's pose now composed with its locked piece axis — the
    /// same "follow the body" rule `Aim::Body` applies to the aim point, so
    /// rolling the held tool during the raise turns the edge, while a tool
    /// swapped in hand changes no head (identity stayed locked). None: no
    /// wedge edge, or the locked entity's body is gone — callers keep their
    /// across-grain fallback then, exactly as before GS-3.
    pub(super) fn locked_edge_world(
        &self,
        locked: &super::locked_head::LockedHead,
        drive: DVec3,
    ) -> Option<DVec3> {
        if locked.edge_axis_piece == DVec3::ZERO {
            return None;
        }
        let entity = locked.entity?;
        let i = self.index(entity)?;
        let pose = self.world.bodies[i].structure.orientation[0];
        let haft = (pose * locked.edge_axis_piece).normalize_or_zero();
        // (A made thing's edge faces its frame's +y: `items/assembly.rs`.)
        let drive = drive.try_normalize()?;
        let edge = super::locked_head::edge_struck(haft, pose * DVec3::Y, drive);
        (haft != DVec3::ZERO).then_some(edge)
    }

    /// Whether avatar `by` may begin a swing at its tick `started`, `bare` hands allowed (on the
    /// ground, G1.5): the world's tick it begins at.
    pub(super) fn ready_to_swing(
        &self,
        by: EntityId,
        started: f64,
        bare: bool,
    ) -> Result<u64, String> {
        let i = self.index(by).ok_or("no such avatar")?;
        self.players[i].clone().ok_or("only a player strikes")?;
        // What the hands hold (G1.6d): a stone, a made axe — the one striking source
        // (a loose grainless solid held counts as the piece it is).
        let held = self.held_item(by);
        if !bare && held.as_ref().and_then(|i| i.swinging()).is_none() {
            return Err("nothing in hand to strike with".into());
        }
        // No silent hardness fallback (review minor 4): a held head whose material
        // the packs do not know refuses the swing outright.
        let head_piece = held.as_ref().and_then(|i| i.head()).cloned();
        if let Some(head) = &head_piece
            && self
                .items
                .densities
                .as_ref()
                .and_then(|d| d.hardness(&head.material))
                .is_none()
        {
            return Err(format!("no material data for {}", head.material));
        }
        if self.people.get(&by).is_some_and(people::Person::fallen) {
            return Err("down".into());
        }
        if !started.is_finite() {
            return Err("a tick that is not finite".into());
        }
        #[allow(clippy::cast_precision_loss)]
        let now = self.tick as f64;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // within a few ticks
        let started = self.tick + (started - now).round().clamp(0.0, MOST_BUFFER as f64) as u64;
        let busy =
            (self.swings.iter()).any(|s| s.by == by && started < s.started + ticks(s.swing.span()));
        if busy {
            return Err("still swinging".into());
        }
        Ok(started)
    }

    /// What avatar `by` swings aimed at `aim`, timed now: what the hands hold
    /// (G1.6d), bare hands on the ground. None only where `ready_to_swing`
    /// already refused (timed with bare hands so its blow still falls, as a
    /// miss, on schedule).
    pub(super) fn swing_for(&self, by: EntityId, aim: Aim) -> Option<strike::Swing> {
        let held = self.held_item(by).and_then(|i| i.swinging());
        match (held, aim) {
            (Some(h), _) => Some(strike::swing_of(h.mass, h.gyration, h.carry, h.strike)),
            (None, Aim::Ground(_)) => Some(creeer_sim::dig::hands()),
            (None, _) => None,
        }
    }

    /// Avatar `by`'s swing begins at tick `started`, aimed at `aim` (its point then,
    /// `at_start`): its swing numbers and its striking head are locked from what
    /// the hands hold now.
    pub(super) fn begin_swing(&mut self, by: EntityId, started: u64, aim: Aim, at_start: DVec3) {
        let locked = self.lock_head(by);
        let swing = self
            .swing_for(by, aim)
            .unwrap_or_else(creeer_sim::dig::hands);
        // Its blow falls at its own raise + downswing, at least a tick on (a blow cannot
        // fall the tick it began, before any step) and inside its span (a swing retained
        // only until then must fall while it is kept). A very heavy held thing blows
        // after the cycle (`Swing::span`), on the same span the client draws by.
        let gate = ticks(swing.span()).max(2);
        let due = started + ticks(swing.to_blow()).clamp(1, gate - 1);
        self.started.push((by, started));
        self.swings.push(Swinging {
            by,
            locked,
            started,
            swing,
            due,
            done: false,
            aim,
            at_start,
        });
    }

    /// Whether a swing on its way is aimed at body `id` (it must stay a body for the blow).
    pub(super) fn aimed_at(&self, id: EntityId) -> bool {
        (self.swings.iter()).any(|s| matches!(s.aim, Aim::Body(a, ..) if a == id))
    }

    /// Whether avatar `by` has a swing inside its span now (the state a refusal's kind
    /// is judged by: inside it, a refused strike is `StillSwinging` whatever its reason).
    pub fn swing_active(&self, by: EntityId) -> bool {
        self.swings
            .iter()
            .any(|s| s.by == by && self.tick < s.started + ticks(s.swing.span()))
    }

    /// The swings started since last asked: who, and the world's tick.
    pub fn take_swings_started(&mut self) -> Vec<(EntityId, u64)> {
        std::mem::take(&mut self.started)
    }

    /// Swing `s`'s blow, if it lands: its point still within reach of the striker standing.
    fn blow(&mut self, s: &Swinging) -> Option<Blow> {
        let i = self.index(s.by)?;
        if self.people.get(&s.by).is_some_and(people::Person::fallen) {
            return None;
        }
        // The swing timed when it began, its head locked with it (W3-4): a tool
        // swapped mid-raise does not retime or re-head this blow, and wear/binding
        // are charged to the locked entity (review blocker 3). But empty hands at
        // the blow land nothing (review blocker 2): a tool dropped mid-raise
        // misses, however it was locked. Bare hands begun on the ground still dig.
        let swing = s.swing;
        if self.carried(s.by).is_none() && s.locked.is_some() {
            return None;
        }
        if s.locked.is_none() && !matches!(s.aim, Aim::Ground(_)) {
            return None;
        }
        if let Aim::Tree(tree, at, way) = s.aim {
            let locked = s.locked.as_ref()?;
            let (at, member) = self.contact_standing_tree(s.by, tree, at, way, (&swing, locked))?;
            return Some(Blow {
                by: s.by,
                on: None,
                at,
                impulse: DVec3::ZERO,
                energy: swing.energy,
                member: Some(member),
            });
        }
        let aim = match s.aim {
            Aim::Lying(lying) => {
                let (body, local) = self.rouse_struck(s.by, lying)?;
                self.steady(s.by, body, s.over(), true);
                Aim::Body(body, 0, local)
            }
            aim => aim,
        };
        let (on, at) = match aim {
            Aim::Ground(at) => (None, at),
            Aim::Tree(..) | Aim::Lying(_) => return None,
            Aim::Body(id, node, local) => {
                let b = &self.world.bodies[self.index(id)?].structure;
                (
                    Some((id, node)),
                    b.position[node] + b.orientation[node] * local,
                )
            }
        };
        let centre = self.world.bodies[i].structure.position[0];
        let up = character::plumb(&self.world, centre);
        if !reach::within(centre, up, at) {
            return None;
        }
        if let Some((id, _)) = on {
            self.mark_compound_dirty(id);
        }
        // The head's way: across the radius from the shoulders, forward and down, in the
        // plane of up and the point.
        let r = (at - reach::shoulders(centre, up)).normalize();
        let axis = r.cross(up).normalize_or_zero();
        let way = if axis == DVec3::ZERO {
            -up
        } else {
            axis.cross(r)
        };
        let way = if way.dot(up) > 0.0 { -way } else { way };
        let Some((id, node)) = on else {
            self.dig(s.by, at, &swing, s.locked.as_ref());
            return Some(Blow {
                by: s.by,
                on: None,
                at,
                impulse: DVec3::ZERO,
                energy: swing.energy,
                member: None,
            });
        };
        let index = self.index(id)?;
        let body = &self.world.bodies[index];
        let mass = self.world.effective_mass(index, node, at, way);
        let j = strike::impulse(swing.speed, swing.mass, mass, body.restitution);
        self.world.apply_impulse(index, node, way * j, at);
        // What the blow breaks (G1.6d, `making.rs`): its collision's energy into the struck.
        let reduced = swing.mass * mass / (swing.mass + mass);
        let energy = 0.5 * reduced * swing.speed * swing.speed;
        let locked = s.locked.as_ref();
        let done = locked.and_then(|l| self.work_entity(Some(s.by), id, (at, way), (energy, j, l)));
        // The binding bears either way: on matter worked, the peak force
        // of the energy spent; on anything else, the whole impulse
        // stopped over the contact time. (The handler returns the volume
        // removed; the blow charges the binding from it, as always.)
        let force = match done {
            Some(done) => {
                creeer_sim::dig::peak_force(energy, done.removed_m3, (j, super::making::CONTACT))
            }
            None => j / super::making::CONTACT,
        };
        if let Some(entity) = locked.and_then(|l| l.entity) {
            self.binding_bears(s.by, entity, force);
        }
        Some(Blow {
            by: s.by,
            on: Some(id),
            at,
            impulse: way * j,
            energy: swing.energy,
            member: None,
        })
    }
}
