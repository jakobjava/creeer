//! Where swings fall (the second half of `strikes.rs`): a swing's aim as it stands at its
//! blow, the blows and misses of the tick, and what is told of them.

use super::*;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::message::StruckMember;

/// A blow that down: by whom, on what (none: the ground), where, the impulse it
/// gave (N·s; none on the ground) and its energy (J). `member`: the member struck when that
/// is no entity (a standing tree's stem, its wood and radius).
#[derive(Clone, Debug, PartialEq)]
pub struct Blow {
    pub by: EntityId,
    pub on: Option<EntityId>,
    pub at: DVec3,
    pub impulse: DVec3,
    pub energy: f64,
    pub member: Option<StruckMember>,
}

/// A swing whose blow down on nothing (its point gone out of reach, its body gone, the
/// striker down): by whom, and where it swung at (the aim as it stands when
/// the blow falls), for the striker to hear and see the miss.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Miss {
    pub by: EntityId,
    pub at: DVec3,
}

/// A blow's result as told to clients (`ServerMessage::Blow`): who struck, what it landed on
/// (none: the ground, or a miss), where, and whether it missed. Kept apart from
/// [`Blow`]/[`Miss`] (this tick's, for the play scenes) so telling every client who sees the
/// striker does not take those.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub by: EntityId,
    pub on: Option<EntityId>,
    pub at: DVec3,
    pub missed: bool,
    pub member: Option<StruckMember>,
}

/// A percussion spark burst produced by a physical contact strike (`ServerMessage::Sparks`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SparkBurst {
    pub by: Option<EntityId>,
    pub at: DVec3,
    pub normal: DVec3,
    pub energy_j: f64,
}

impl ServerWorld {
    /// Where swing `s`'s aim stands now (m; its body point as it has moved with its body).
    /// Its target gone (body, tree, or lying thing taken), the miss falls where the swing
    /// began — the aim locked at its start — never the origin or the striker.
    pub(super) fn aim_point(&self, s: &Swinging) -> DVec3 {
        match s.aim {
            Aim::Ground(at) => at,
            Aim::Body(id, node, local) => self.index(id).map_or(s.at_start, |i| {
                let b = &self.world.bodies[i].structure;
                b.position[node] + b.orientation[node] * local
            }),
            // The aimed point itself, locked with the swing: where the crosshair pointed,
            // on the bowed surface — never the straight axis point.
            Aim::Tree(_, at, _) => at,
            Aim::Lying(id) => match self.lying_in_reach(s.by, id) {
                Ok((item, centre, turn, _)) => {
                    let up = centre.normalize();
                    let top = (turn.conjugate() * up).abs().dot(super::laid::half(&item));
                    centre + up * top
                }
                Err(_) => s.at_start,
            },
        }
    }

    /// The blows that fall this tick (after the step): each swing's blow at its own due tick,
    /// landed or missed — a miss is recorded (`Miss`), never dropped silently.
    pub(crate) fn blows_fall(&mut self) {
        // (Last tick's, if no one took them, are gone.)
        self.blows.clear();
        self.misses.clear();
        let mut falling: Vec<Swinging> = Vec::new();
        for s in &mut self.swings {
            if s.due <= self.tick && !s.done {
                s.done = true;
                falling.push(s.clone());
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
                        member: blow.member.clone(),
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
                        member: None,
                    });
                    self.misses.push(Miss { by: s.by, at });
                }
            }
        }
        // Reports nobody takes (a world stepped without sessions) must not grow for ever:
        // past 8192 the oldest half is dropped (told sessions drain theirs every tick).
        if self.reports.len() > 8192 {
            self.reports.drain(..4096);
        }
        self.swings
            .retain(|s| self.tick < s.started + ticks(s.swing.span()));
    }

    /// The blows that down this tick (G1.5 digs with them).
    pub fn take_blows(&mut self) -> Vec<Blow> {
        std::mem::take(&mut self.blows)
    }

    /// The swings that down and missed this tick (where they swung at).
    pub fn take_misses(&mut self) -> Vec<Miss> {
        std::mem::take(&mut self.misses)
    }

    /// The blow results since last asked, to tell who sees the striker (accumulated like
    /// swings started, independent of this tick's [`Self::take_blows`]).
    pub fn take_reports(&mut self) -> Vec<Report> {
        std::mem::take(&mut self.reports)
    }

    /// Records a percussion spark burst emitted by a real contact strike (bounded if undrained).
    pub(in crate::world) fn push_spark_burst(
        &mut self,
        by: Option<EntityId>,
        at: DVec3,
        normal: DVec3,
        energy_j: f64,
    ) {
        self.sparks.push(SparkBurst {
            by,
            at,
            normal,
            energy_j,
        });
        if self.sparks.len() > 1024 {
            self.sparks.drain(..512);
        }
    }

    /// The percussion spark bursts since last asked, to tell nearby clients.
    pub fn take_sparks(&mut self) -> Vec<SparkBurst> {
        std::mem::take(&mut self.sparks)
    }
}
