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
use creeer_net::message::Target;
use creeer_net::predict::MOST_BUFFER;
use creeer_sim::{reach, strike};

/// What a swing will strike: the ground at a point, or a point on a body's node (in its frame).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Aim {
    Ground(DVec3),
    Body(EntityId, usize, DVec3),
    /// A standing tree (G1.7, `felling.rs`), by its id, at its cut's height up its stem.
    Tree(u64, f64),
    /// What lies on the ground (G1.6c), by its id: made a body when the blow falls (`loose.rs`).
    Lying(u64),
}

/// A swing on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Swinging {
    by: EntityId,
    /// The catalogue's tool (creative), or none: what the hands hold (G1.6d).
    tool: Option<u8>,
    started: u64,
    /// The swing as it began (its raise, downswing and spin), timed by [`strike::swing_of`]
    /// from what was in hand then: the hand that lets go mid-swing still misses on this
    /// swing's clock, it does not retime it.
    swing: strike::Swing,
    /// The tick its blow falls (`started` + its `to_blow`, inside its cycle).
    due: u64,
    /// Whether its blow has fallen (landed or missed): a due tick passed while its cycle
    /// runs must not fall twice.
    done: bool,
    aim: Aim,
}

/// A blow that fell: by whom, with which tool, on what (none: the ground), where, the impulse it
/// gave (N·s; none on the ground) and its energy (J).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    pub by: EntityId,
    pub tool: Option<u8>,
    pub on: Option<EntityId>,
    pub at: DVec3,
    pub impulse: DVec3,
    pub energy: f64,
}

/// A swing whose blow fell on nothing (its point gone out of reach, its body gone, the
/// striker down): by whom, with which tool, and where it swung at (the aim as it stands when
/// the blow falls), for the striker to hear and see the miss.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Miss {
    pub by: EntityId,
    pub tool: Option<u8>,
    pub at: DVec3,
}

/// A blow's result as told to clients (`ServerMessage::Blow`): who struck, what it landed on
/// (none: the ground, or a miss), where, and whether it missed. Kept apart from
/// [`Blow`]/[`Miss`] (this tick's, for the play scenes) so telling every client who sees the
/// striker does not take those.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub by: EntityId,
    pub on: Option<EntityId>,
    pub at: DVec3,
    pub missed: bool,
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
        self.begin_swing(by, ready, aim);
        Ok(())
    }

    /// Whether avatar `by` may begin a swing at its tick `started`, `bare` hands allowed (on the
    /// ground, G1.5): what it strikes with (the catalogue's tool, or none: what its hands hold)
    /// and the world's tick it begins at.
    pub(super) fn ready_to_swing(
        &self,
        by: EntityId,
        started: f64,
        bare: bool,
    ) -> Result<(Option<u8>, u64), String> {
        let i = self.index(by).ok_or("no such avatar")?;
        let player = self.players[i].clone().ok_or("only a player strikes")?;
        // The catalogue's tool in hand, or what the hands hold (G1.6d): a stone, a made axe.
        let tool = self.wields.get(&player).copied();
        let held = self.carried(by).and_then(|c| self.items.bodies.get(&c));
        if !bare && tool.is_none() && held.and_then(creeer_sim::items::Item::swinging).is_none() {
            return Err("nothing in hand to strike with".into());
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
        let cycle = ticks(strike::CYCLE);
        let busy = (self.swings.iter()).any(|s| s.by == by && started < s.started + cycle);
        if busy {
            return Err("still swinging".into());
        }
        Ok((tool, started))
    }

    /// What avatar `by` swings with `tool` in hand aimed at `aim`, timed now: the catalogue's
    /// tool, or what the hands hold (G1.6d), bare hands on the ground. None only where
    /// `ready_to_swing` already refused (timed with bare hands so its blow still falls, as a
    /// miss, on schedule).
    pub(super) fn swing_for(
        &self,
        by: EntityId,
        tool: Option<u8>,
        aim: Aim,
    ) -> Option<strike::Swing> {
        match tool {
            Some(t) => self.tools.get(usize::from(t)).map(strike::swing),
            None => {
                let held = (self.carried(by))
                    .and_then(|c| self.items.bodies.get(&c))
                    .and_then(creeer_sim::items::Item::swinging);
                match (held, aim) {
                    (Some(h), _) => Some(strike::swing_of(h.mass, h.gyration, h.carry, h.strike)),
                    (None, Aim::Ground(_)) => Some(creeer_sim::dig::hands()),
                    (None, _) => None,
                }
            }
        }
    }

    /// Avatar `by`'s swing begins, `ready` as `ready_to_swing` found it, aimed at `aim`.
    pub(super) fn begin_swing(
        &mut self,
        by: EntityId,
        (tool, started): (Option<u8>, u64),
        aim: Aim,
    ) {
        let swing = self
            .swing_for(by, tool, aim)
            .unwrap_or_else(creeer_sim::dig::hands);
        // Its blow falls at its own raise + downswing, at least a tick on (a blow cannot
        // fall the tick it began, before any step) and inside its cycle (a swing retained
        // only until then must fall while it is kept).
        let cycle = ticks(strike::CYCLE).max(1);
        let due = started + ticks(swing.to_blow()).clamp(1, cycle - 1);
        self.started.push((by, started));
        self.swings.push(Swinging {
            by,
            tool,
            started,
            swing,
            due,
            done: false,
            aim,
        });
    }

    /// Where swing `s`'s aim stands now (m; its body point as it has moved with its body).
    pub(super) fn aim_point(&self, s: &Swinging) -> DVec3 {
        match s.aim {
            Aim::Ground(at) => at,
            Aim::Body(id, node, local) => self.index(id).map_or(DVec3::ZERO, |i| {
                let b = &self.world.bodies[i].structure;
                b.position[node] + b.orientation[node] * local
            }),
            Aim::Tree(tree, z) => self.standing(tree).map_or(DVec3::ZERO, |(standing, _)| {
                standing.base + standing.turn * DVec3::new(0.0, 0.0, z)
            }),
            Aim::Lying(_) => self
                .index(s.by)
                .map_or(DVec3::ZERO, |i| self.world.bodies[i].structure.position[0]),
        }
    }

    /// Whether a swing on its way is aimed at body `id` (it must stay a body for the blow).
    pub(super) fn aimed_at(&self, id: EntityId) -> bool {
        (self.swings.iter()).any(|s| matches!(s.aim, Aim::Body(a, ..) if a == id))
    }

    /// The swings started since last asked: who, and the world's tick.
    pub fn take_swings_started(&mut self) -> Vec<(EntityId, u64)> {
        std::mem::take(&mut self.started)
    }

    /// The blows that fall this tick (after the step): each swing's blow at its own due tick,
    /// landed or missed — a miss is recorded (`Miss`), never dropped silently.
    pub(super) fn blows_fall(&mut self) {
        // (Last tick's, if no one took them, are gone.)
        self.blows.clear();
        self.misses.clear();
        let mut falling: Vec<Swinging> = Vec::new();
        for s in &mut self.swings {
            if s.due <= self.tick && !s.done {
                s.done = true;
                falling.push(*s);
            }
        }
        for s in falling {
            match self.blow(&s) {
                Some(blow) => {
                    self.reports.push(Report {
                        by: blow.by,
                        on: blow.on,
                        at: blow.at,
                        missed: false,
                    });
                    self.blows.push(blow);
                }
                None => {
                    let at = self.aim_point(&s);
                    self.reports.push(Report {
                        by: s.by,
                        on: None,
                        at,
                        missed: true,
                    });
                    self.misses.push(Miss {
                        by: s.by,
                        tool: s.tool,
                        at,
                    });
                }
            }
        }
        let cycle = ticks(strike::CYCLE);
        self.swings.retain(|s| self.tick < s.started + cycle);
    }

    /// Swing `s`'s blow, if it lands: its point still within reach of the striker standing.
    fn blow(&mut self, s: &Swinging) -> Option<Blow> {
        let i = self.index(s.by)?;
        if self.people.get(&s.by).is_some_and(people::Person::fallen) {
            return None;
        }
        // The swing timed when it began; what it swings with is still judged now: a tool
        // put down mid-raise (nothing swinging in hand, not bare hands on the ground) or a
        // catalogue tool gone from the table lands on nothing.
        let swing = s.swing;
        match s.tool {
            Some(t) => {
                self.tools.get(usize::from(t))?;
            }
            None => {
                let held = (self.carried(s.by))
                    .and_then(|c| self.items.bodies.get(&c))
                    .and_then(creeer_sim::items::Item::swinging);
                if held.is_none() && !matches!(s.aim, Aim::Ground(_)) {
                    return None;
                }
            }
        }
        if let Aim::Tree(tree, z) = s.aim {
            let at = self.contact_standing_tree(s.by, tree, z, (&swing, s.tool))?;
            return Some(Blow {
                by: s.by,
                tool: s.tool,
                on: None,
                at,
                impulse: DVec3::ZERO,
                energy: swing.energy,
            });
        }
        let aim = match s.aim {
            Aim::Lying(lying) => {
                let (body, local) = self.rouse_struck(s.by, lying)?;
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
            self.dig(s.by, at, (&swing, s.tool));
            return Some(Blow {
                by: s.by,
                tool: s.tool,
                on: None,
                at,
                impulse: DVec3::ZERO,
                energy: swing.energy,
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
        let cut = self.contact_body(s.by, id, (at, way), (energy, s.tool));
        match cut {
            Some(cut) => {
                let contact = super::making::CONTACT;
                let force = creeer_sim::dig::peak_force(energy, cut, (j, contact));
                self.binding_bears(s.by, force);
            }
            None => {
                // Only the tool's hardness is spent here (the breakage law); the
                // workpiece id is the struck body's material where it has one.
                let workpiece = self
                    .solids
                    .bodies
                    .get(&id)
                    .map(|s| s.material.clone())
                    .or_else(|| {
                        self.items
                            .bodies
                            .get(&id)
                            .and_then(|i| i.head())
                            .map(|h| h.material.clone())
                    })
                    .unwrap_or_default();
                let hardness = self.work_tool_of(s.by, s.tool, energy, &workpiece).hardness;
                self.broken_by(s.by, id, energy, j, hardness);
            }
        }
        Some(Blow {
            by: s.by,
            tool: s.tool,
            on: Some(id),
            at,
            impulse: way * j,
            energy: swing.energy,
        })
    }

    /// The blows that fell this tick (G1.5 digs with them).
    pub fn take_blows(&mut self) -> Vec<Blow> {
        std::mem::take(&mut self.blows)
    }

    /// The swings that fell and missed this tick (where they swung at).
    pub fn take_misses(&mut self) -> Vec<Miss> {
        std::mem::take(&mut self.misses)
    }

    /// The blow results since last asked, to tell who sees the striker (accumulated like
    /// swings started, independent of this tick's [`Self::take_blows`]).
    pub fn take_reports(&mut self) -> Vec<Report> {
        std::mem::take(&mut self.reports)
    }
}
