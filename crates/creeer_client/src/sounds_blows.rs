//! Blows heard (ADR-0037): the player's own tool's, when its swing reaches the aim locked
//! when the swing began — its raise and downswing are that tool's own ([`Swing::to_blow`]),
//! the same law the server times by — corrected by the server's blow reports; a miss heard
//! as the head sweeping air; and a fastener's driver's over a fastening told of.
//!
//! [`Swing::to_blow`]: creeer_sim::strike::Swing::to_blow

use crate::sounds::{Blow, Heard, Sounds};
use creeer_math::glam::DVec3;
use creeer_net::entity::{EntityId, Kind};
use creeer_server::client::BlowReport;

/// A swing as it is timed and sounded: its swing numbers, its head's mass (kg)
/// and size (m) — from the held item's told parts (W3-4), or bare hands'.
type OwnSwing = (creeer_sim::strike::Swing, f64, f64);

impl Sounds {
    /// The player's own swing: what the hands hold, derived from its told parts;
    /// bare hands dig with the forearm's swing (a fist's size at its tip).
    fn own_swing(&self, h: &Heard<'_>) -> Option<OwnSwing> {
        let c = h.connection;
        let held = c.own_load().and_then(|id| c.items.get(&id));
        if let Some(swing) = held.and_then(crate::sounds_things::swing_of_look) {
            return Some(swing);
        }
        let hands = creeer_sim::dig::hands();
        Some((hands, hands.mass, 0.06))
    }

    /// Another player's swing, from what their hands hold as told; none it has
    /// no held tool told (bare hands make no tool sound at a distance).
    fn their_swing(c: &creeer_server::Connection, who: EntityId) -> Option<OwnSwing> {
        let Kind::Character {
            carries: Some(t), ..
        } = c.kinds.get(&who)?
        else {
            return None;
        };
        c.items
            .get(&t.load)
            .and_then(crate::sounds_things::swing_of_look)
    }

    /// The head of `swing` sweeping past `point`: whoosh for its downswing, then stopped.
    fn whoosh(&mut self, h: &Heard<'_>, swing: &OwnSwing, point: DVec3) {
        let seed = self.next_seed();
        let Some(lib) = &self.lib else { return };
        let Some(spec) = crate::sounds_things::tool_whoosh(
            lib,
            &self.extra,
            &swing.0,
            swing.2,
            point,
            seed,
            seed,
        ) else {
            return;
        };
        let span = swing.0.strike.clamp(0.08, 0.5);
        self.stops.push((seed, self.clock + span));
        self.play(spec, h.ears.0);
    }

    /// `swing`'s blow sound on `(point, body)`.
    fn blow_sound(
        &mut self,
        h: &Heard<'_>,
        swing: &OwnSwing,
        point: DVec3,
        body: Option<EntityId>,
    ) {
        let seed = self.next_seed();
        let Some(lib) = &self.lib else { return };
        if let Some(spec) = crate::sounds_things::tool_blow_for(
            lib,
            &self.extra,
            h,
            &swing.0,
            swing.2,
            (point, body),
            seed,
        ) {
            self.play(spec, h.ears.0);
        }
    }

    /// The blow predicted for the player's swing: landed on the aim locked at its start,
    /// that aim carried with its body to now (gone, or out of reach of the predicted
    /// avatar, and it is a miss through air where the aim was).
    fn predicted(&self, h: &Heard<'_>) -> Option<(bool, DVec3, Option<EntityId>)> {
        let c = h.connection;
        let (point, body, at_capture) = match self.locked {
            Some(locked) => locked,
            None => {
                let (point, body) = (h.aimed)()?;
                (point, body, None)
            }
        };
        let avatar = c.avatar()?;
        let (point, present) = match (body, at_capture) {
            (Some(id), Some(was)) => match c.poses().get(&id) {
                Some(pose) => (point + (pose.position - was), true),
                None => (point, false),
            },
            _ => (point, true),
        };
        let up = avatar.orientation * DVec3::Y;
        let landed = present && creeer_sim::reach::within(avatar.position, up, point);
        Some((landed, point, body))
    }

    /// The server's blow reports since last frame: another player's sounded on what it
    /// struck (or whooshed); the player's own held to correct its prediction (above), or
    /// stored to sound at the crossing if it beat the prediction here.
    fn reports(&mut self, h: &Heard<'_>, avatar: EntityId) {
        let c = h.connection;
        let fresh: Vec<BlowReport> =
            c.blow_reports[self.blow_seen.min(c.blow_reports.len())..].to_vec();
        self.blow_seen = c.blow_reports.len();
        for r in fresh {
            if r.who == avatar {
                match self.sounded {
                    Some(true) if r.missed => {
                        if let Some(swing) = self.own_swing(h) {
                            self.whoosh(h, &swing, r.at);
                        }
                    }
                    Some(false) if !r.missed => {
                        if let Some(swing) = self.own_swing(h) {
                            self.blow_sound(h, &swing, r.at, r.on);
                        }
                    }
                    _ => self.pending = Some(r),
                }
            } else {
                let Some(swing) = Self::their_swing(c, r.who) else {
                    continue;
                };
                if r.missed {
                    self.whoosh(h, &swing, r.at);
                } else {
                    self.blow_sound(h, &swing, r.at, r.on);
                }
            }
        }
    }

    /// The player's own blow, at its tool's own blow time, on the aim locked when the swing
    /// began (its body there as it stands now), the server's report correcting it: landed,
    /// its thunk on that material; missed, the head's whoosh through air.
    pub(crate) fn swings(&mut self, h: &Heard<'_>) {
        // Whooshes whose downswing is through stop.
        let due: Vec<u64> = (self.stops.iter())
            .filter(|(_, at)| *at <= self.clock)
            .map(|(key, _)| *key)
            .collect();
        self.stops.retain(|(_, at)| *at > self.clock);
        for key in due {
            if let Some(out) = &mut self.out {
                out.stop(key);
            }
        }
        let c = h.connection;
        let Some(avatar) = c.welcome.as_ref().map(|w| w.avatar) else {
            return;
        };
        self.reports(h, avatar);
        let now = c.swinging(avatar);
        let was = std::mem::replace(&mut self.swung, now);
        if was.is_none() && now.is_some() {
            // Locked at the swing's start (audit F7): what was aimed then, and where its
            // body stood then — never the crosshair at blow time.
            let aimed = c.swing_aims.get(&avatar).copied();
            self.locked = aimed.map(|a| {
                let was = a.body.and_then(|id| c.poses().get(&id).map(|p| p.position));
                (a.point, a.body, was)
            });
            self.sounded = None;
            self.pending = None;
        }
        let Some(own) = self.own_swing(h) else {
            return;
        };
        let swing = &own.0;
        let blow = swing.to_blow();
        if !(was.is_some_and(|w| w < blow) && now.is_some_and(|n| n >= blow)) {
            return;
        }
        if let Some(r) = self.pending.take() {
            self.sounded = Some(!r.missed);
            if r.missed {
                self.whoosh(h, &own, r.at);
            } else {
                self.blow_sound(h, &own, r.at, r.on);
            }
            return;
        }
        let Some((landed, point, body)) = self.predicted(h) else {
            return;
        };
        self.sounded = Some(landed);
        if landed {
            self.blow_sound(h, &own, point, body);
        } else {
            self.whoosh(h, &own, point);
        }
    }

    /// A fastening the player is told of ("nailing (nail_75, 2 blows): 1.0 s", "fastening
    /// (peg_25): 10.0 s"): its driver's blows over its time, each on the fastener and the part the
    /// crosshair was on. (The fastener is the note's: the one the hand reached for, G2.11.)
    pub(crate) fn fastenings(&mut self, h: &Heard<'_>) {
        let c = h.connection;
        if let Some((note, when)) = &c.noted
            && self.note != Some(*when)
        {
            self.note = Some(*when);
            let told = driving(note);
            let named = told.and_then(|t| t.0).or(h.fastener);
            let driver = named.and_then(|f| self.lib.as_ref()?.driver(f).cloned());
            if let (Some((_, blows, seconds)), Some(driver), Some((point, body))) =
                (told, driver, (h.aimed)())
            {
                let axis = (point - h.ears.0).normalize_or(DVec3::NEG_Y);
                let blows = blows.unwrap_or(driver.blows).max(1);
                for k in 0..blows {
                    self.blows.push(Blow {
                        at: self.clock + seconds * (f64::from(k) + 0.5) / f64::from(blows),
                        k,
                        fastener: driver.fastener.clone(),
                        point,
                        body,
                        axis,
                    });
                }
            }
        }
        let due: Vec<Blow> = (self.blows.iter())
            .filter(|b| b.at <= self.clock)
            .cloned()
            .collect();
        self.blows.retain(|b| b.at > self.clock);
        for b in due {
            let seed = self.next_seed();
            let Some(lib) = &self.lib else { return };
            let part = (b.body)
                .and_then(|id| crate::sounds_things::part(lib, &self.extra, c, id, b.point));
            let spec = crate::sounds_things::blow(
                lib,
                &self.extra,
                (&b.fastener, b.k),
                part,
                (b.point, b.axis),
                seed,
            );
            if let Some(spec) = spec {
                self.play(spec, h.ears.0);
            }
        }
    }
}

/// A note of driving a fastener: the fastener named in it, its blows if told, and its time (s).
/// "nailing (nail_75, 2 blows): 1.0 s", "fastening (peg_25): 10.0 s", "fastening: 2 s"; another
/// note (backfilling, tacking) is not.
fn driving(note: &str) -> Option<(Option<&str>, Option<u32>, f64)> {
    let (doing, rest) = note.rsplit_once(": ")?;
    let seconds = rest.strip_suffix(" s")?.parse::<f64>().ok()?;
    let (word, inside) = match doing.split_once(" (") {
        Some((word, inside)) => (word, inside.strip_suffix(')')),
        None => (doing, None),
    };
    if word != "nailing" && word != "fastening" {
        return None;
    }
    let mut parts = inside.into_iter().flat_map(|s| s.split(", "));
    let fastener = parts.next();
    let blows = parts.find_map(|p| p.strip_suffix(" blows").or(p.strip_suffix(" blow")));
    Some((fastener, blows.and_then(|b| b.parse().ok()), seconds))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_notes_of_driving_a_fastener_are_read() {
        let nail = super::driving("nailing (nail_75, 2 blows): 1.0 s");
        assert_eq!(nail, Some((Some("nail_75"), Some(2), 1.0)));
        let one = super::driving("nailing (nail_75, 1 blow): 0.5 s");
        assert_eq!(one, Some((Some("nail_75"), Some(1), 0.5)));
        let peg = super::driving("fastening (peg_25): 10.0 s");
        assert_eq!(peg, Some((Some("peg_25"), None, 10.0)));
        assert_eq!(super::driving("fastening: 2 s"), Some((None, None, 2.0)));
        assert_eq!(super::driving("backfilling: 8 s"), None);
        assert_eq!(super::driving("fastened with nail_75"), None);
    }
}
