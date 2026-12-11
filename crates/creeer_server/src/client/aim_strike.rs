//! A swing commanded from here: begun at once on the player's own tick, its aim locked
//! and its swing captured (the catalogue tool in hand, or what the hands hold, as the
//! server times it), so the drawn swing and its blow sound on that swing's own clock.

use super::{Aimed, CapturedSwing, Connection};
use creeer_net::entity::{EntityId, Kind};

impl Connection {
    /// The swing character `id` would begin now, captured as the server captures it: what
    /// its hands hold (its item's swing params, as told), timed by
    /// `creeer_sim::strike::swing_of` (W3-4: a spawned catalogue tool is such an item,
    /// captured by this same path as a made one).
    pub(crate) fn capture_swing(&self, id: EntityId) -> Option<CapturedSwing> {
        let Kind::Character { carries, .. } = self.kinds.get(&id)? else {
            return None;
        };
        let load = carries.map(|c| c.load)?;
        let params = self.items.get(&load)?.swing?;
        Some(CapturedSwing {
            swing: creeer_sim::strike::swing_of(
                params.mass,
                params.gyration,
                params.carry,
                params.strike,
            ),
            head: params.head,
        })
    }

    /// Character `id`'s captured swing, if its swing was captured when it began.
    pub fn captured_swing(&self, id: EntityId) -> Option<CapturedSwing> {
        self.captured_swings.get(&id).copied()
    }

    /// Strikes `aimed` with the tool in hand (G1.4e): swings the player's own avatar at once,
    /// from its own tick, and asks the server to begin the swing then (the server's word of it
    /// is for the others).
    pub fn strike(&mut self, aimed: Aimed) {
        let command = self.strike_command(aimed);
        self.command_swing(command, Some(aimed));
    }

    /// Strikes loose thing `loose` lying on the ground (G1.6), as `strike` a body: its
    /// aim locked at the click when the strike named a point (`aimed`).
    pub fn strike_loose(&mut self, loose: u64, aimed: Option<Aimed>) {
        let command = self.strike_loose_command(loose);
        self.command_swing(command, aimed);
    }

    /// The command striking loose thing `loose` asks the server.
    pub fn strike_loose_command(&self, loose: u64) -> creeer_net::message::Command {
        let own = self.predicted.as_ref().and_then(|p| p.tick());
        let started = own.map_or(self.drawn_at, f64::from);
        creeer_net::message::Command::StrikeLoose { loose, started }
    }

    /// Strikes standing tree `tree` at the point `aimed` names, along the player's look
    /// `look` (G1.7), as `strike` a body: its aim locked at the click, its point carried in
    /// the command so the blow lands where the crosshair pointed.
    pub fn strike_tree(
        &mut self,
        tree: u64,
        aimed: Aimed,
        look: creeer_math::glam::DVec3,
    ) {
        let command = self.strike_tree_command(tree, aimed.point, look, aimed.seen);
        self.command_swing(command, Some(aimed));
    }

    /// The command striking standing tree `tree` at `at`, along `look`, seen at `seen`,
    /// asks the server (the swing begun at the player's own tick).
    pub fn strike_tree_command(
        &self,
        tree: u64,
        at: creeer_math::glam::DVec3,
        look: creeer_math::glam::DVec3,
        seen: f64,
    ) -> creeer_net::message::Command {
        let own = self.predicted.as_ref().and_then(|p| p.tick());
        let started = own.map_or(self.drawn_at, f64::from);
        creeer_net::message::Command::StrikeTree {
            tree,
            target: creeer_net::message::Target {
                body: None,
                at,
                seen,
            },
            look,
            started,
        }
    }

    /// Sends a swing's `command`, its swing drawn from now (and aimed at `aimed`, if the
    /// strike named a point, locked then), its swing captured then. A click inside the
    /// previous swing's span is refused by the server ("still swinging", its start clamped
    /// at most [`MOST_BUFFER`](creeer_net::predict::MOST_BUFFER) ticks ahead): drawing it
    /// anyway restarted the raise for a blow that never came, so a busy click leaves the
    /// drawn swing — its locked aim and captured swing — standing. The buffer is *added*
    /// to the span (a few ticks' gap at its end, arm already at rest).
    fn command_swing(&mut self, command: creeer_net::message::Command, aimed: Option<Aimed>) {
        self.command(command);
        let own = self.predicted.as_ref().and_then(|p| p.tick());
        let Some(tick) = own else { return };
        let Some(avatar) = self.welcome.as_ref().map(|w| w.avatar) else {
            return;
        };
        let captured = self.capture_swing(avatar);
        // Busy is the PREVIOUS swing's span (the server gates on the swing it kept),
        // never the new tool's: swapped axe → heavy rod, a click past the axe's span
        // begins the rod's swing; swapped back, a click inside the rod's span is busy.
        let span = self.captured_swings.get(&avatar).map_or_else(
            || {
                captured
                    .as_ref()
                    .map_or(creeer_sim::strike::CYCLE, |c| c.swing.span())
            },
            |c| c.swing.span(),
        );
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // ticks in a span
        let span = (span * f64::from(creeer_net::channel::TICK_RATE)) as u32;
        #[allow(clippy::cast_possible_truncation)] // the buffer is a few ticks
        let buffer = creeer_net::predict::MOST_BUFFER as u32;
        let busy = self
            .swings
            .get(&avatar)
            .is_some_and(|old| tick.saturating_sub(*old) < span + buffer);
        if !busy {
            self.swings.insert(avatar, tick);
            match aimed {
                Some(a) => {
                    self.swing_aims.insert(avatar, a);
                }
                None => {
                    self.swing_aims.remove(&avatar);
                }
            }
            match captured {
                Some(c) => {
                    self.captured_swings.insert(avatar, c);
                }
                None => {
                    self.captured_swings.remove(&avatar);
                }
            }
        }
    }

    /// The command striking `aimed` asks the server (the swing begun at the player's own tick).
    pub fn strike_command(&self, aimed: Aimed) -> creeer_net::message::Command {
        let own = self.predicted.as_ref().and_then(|p| p.tick());
        let started = own.map_or(self.drawn_at, f64::from);
        let target = creeer_net::message::Target {
            body: aimed.body,
            at: aimed.point,
            seen: aimed.seen,
        };
        creeer_net::message::Command::Strike { target, started }
    }

    /// Whether this player's next swing would begin now: the previous one's span and the
    /// send buffer past (as `command_swing` gates it), so a held button swings again as soon
    /// as the server takes it, and never sends a swing it refuses.
    pub fn ready_to_swing(&self) -> bool {
        let own = self.predicted.as_ref().and_then(|p| p.tick());
        let (Some(tick), Some(avatar)) = (own, self.welcome.as_ref().map(|w| w.avatar)) else {
            return false;
        };
        let span = (self.captured_swings.get(&avatar))
            .map_or(creeer_sim::strike::CYCLE, |c| c.swing.span());
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // ticks in a span
        let span = (span * f64::from(creeer_net::channel::TICK_RATE)) as u32;
        #[allow(clippy::cast_possible_truncation)] // the buffer is a few ticks
        let buffer = creeer_net::predict::MOST_BUFFER as u32;
        !(self.swings.get(&avatar)).is_some_and(|old| tick.saturating_sub(*old) < span + buffer)
    }

    /// How long ago character `id` began the swing it is in (s), as it is drawn: the player's
    /// own avatar at its own tick, any other a little in the past; none past its span (its
    /// captured swing's, else the cycle).
    pub fn swinging(&self, id: EntityId) -> Option<f64> {
        let started = f64::from(*self.swings.get(&id)?);
        let own = self.welcome.as_ref().is_some_and(|w| w.avatar == id);
        let now = match self.predicted.as_ref().and_then(|p| p.tick()) {
            Some(tick) if own => f64::from(tick),
            _ => self.drawn_at,
        };
        let seconds = (now - started) / f64::from(creeer_net::channel::TICK_RATE);
        let span = self
            .captured_swings
            .get(&id)
            .map_or(creeer_sim::strike::CYCLE, |c| c.swing.span());
        (0.0..span).contains(&seconds).then_some(seconds)
    }
}
