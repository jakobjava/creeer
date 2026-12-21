//! Blows heard (ADR-0037): the player's own tool's, when its captured swing reaches the
//! aim locked when the swing began — its raise and downswing are that swing's own
//! ([`Swing::to_blow`], the same law the server times by) — corrected by the server's
//! blow reports (a wrong prediction replaced, never double-sounded); a miss heard as the
//! head sweeping air; and a fastener's driver's over a fastening told of.
//!
//! [`Swing::to_blow`]: creeer_sim::strike::Swing::to_blow

use crate::sounds::{Blow, Heard, LockedAim, Sounds};
use creeer_math::Frame64;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::message::StruckMember;
use creeer_server::client::{BlowReport, CapturedSwing};

/// A swing's timing and head: its captured swing and head piece's mass (kg).
type Timed = (creeer_sim::strike::Swing, f64);

impl Sounds {
    /// `who`'s swing as captured when it began (on the connection, kept through the
    /// swing); the player's own bare hands, when nothing was captured, fall back
    /// to the forearm's swing (a fist makes no catalogue sound, W3-4).
    fn swing_of(&self, h: &Heard<'_>, who: EntityId) -> Option<Timed> {
        let own = h
            .connection
            .welcome
            .as_ref()
            .is_some_and(|w| w.avatar == who);
        let captured = if own {
            self.own_swing.or_else(|| h.connection.captured_swing(who))
        } else {
            h.connection.captured_swing(who)
        };
        if let Some(CapturedSwing { swing, head, .. }) = captured {
            return Some((swing, head));
        }
        own.then(|| {
            let hands = creeer_sim::dig::hands();
            (hands, hands.mass)
        })
    }

    /// A swing's whoosh at `point`, playing for its downswing then stopped; its key.
    fn whoosh(
        &mut self,
        h: &Heard<'_>,
        swing: &creeer_sim::strike::Swing,
        head: f64,
        point: DVec3,
    ) -> Option<u64> {
        let seed = self.next_seed();
        let lib = self.lib.as_ref()?;
        let spec = crate::sounds_things::whoosh_for(lib, swing, head, point, seed, seed)?;
        let span = swing.strike.clamp(0.08, 0.5);
        self.stops.push((seed, self.clock + span));
        self.play(spec, h.ears.0);
        Some(seed)
    }

    /// A swing's blow sound on `(point, body)` or `member`.
    fn blow_sound(
        &mut self,
        h: &Heard<'_>,
        swing: &creeer_sim::strike::Swing,
        head: f64,
        point: DVec3,
        body: Option<EntityId>,
        member: Option<&StruckMember>,
    ) {
        let seed = self.next_seed();
        let Some(lib) = &self.lib else { return };
        let hit = crate::sounds_things::BlowHit {
            swing,
            head,
            point,
            body,
            member,
        };
        if let Some(spec) = crate::sounds_things::blow_for(lib, &self.extra, h, hit, seed) {
            self.play(spec, h.ears.0);
        }
    }

    /// The blow predicted for the player's swing: landed on the aim locked at its start,
    /// that aim carried with its body's frame (turn included) to now — gone, or out of
    /// reach of the predicted avatar, and it is a miss through air where the aim was.
    fn predicted(
        &self,
        h: &Heard<'_>,
    ) -> Option<(bool, DVec3, Option<EntityId>, Option<StruckMember>)> {
        let c = h.connection;
        let (point, body, was, member) = match &self.locked {
            Some(locked) => (locked.point, locked.body, locked.was, locked.member.clone()),
            None => {
                let (point, body) = (h.aimed)()?;
                let member = self.member_at(h, point, body);
                (point, body, None, member)
            }
        };
        let avatar = c.avatar()?;
        let (point, present) = match (body, was) {
            (Some(id), Some(was)) => match c.poses().get(&id) {
                Some(pose) => (
                    creeer_sim::strike::carried_to(
                        point,
                        was,
                        Frame64::new(pose.position, pose.orientation),
                    ),
                    true,
                ),
                None => (point, false),
            },
            _ => (point, true),
        };
        let up = avatar.orientation * DVec3::Y;
        let landed = present && creeer_sim::reach::within(avatar.position, up, point);
        Some((landed, point, body, member))
    }

    /// The member at `point` if the blow there is on no body and no ground: a standing
    /// stem or a loose thing (its point above the ground's surface).
    fn member_at(
        &self,
        h: &Heard<'_>,
        point: DVec3,
        body: Option<EntityId>,
    ) -> Option<StruckMember> {
        (body.is_none() && h.terrain.density(point).abs() > 0.015)
            .then(|| (h.member)(point))
            .flatten()
    }

    /// The server's blow reports since last frame: another player's sounded on what it
    /// struck (or whooshed); the player's own held to correct its prediction (above), or
    /// stored to sound at the crossing if it beat the prediction here. A wrong prediction
    /// is replaced (its whoosh stopped): one swing is heard once.
    fn reports(&mut self, h: &Heard<'_>, avatar: EntityId) {
        let c = h.connection;
        let dropped = c.reports_dropped();
        if dropped > self.dropped_seen {
            let drop = usize::try_from(dropped - self.dropped_seen).unwrap_or(usize::MAX);
            self.blow_seen = self.blow_seen.saturating_sub(drop);
            self.dropped_seen = dropped;
        }
        let fresh: Vec<BlowReport> =
            c.blow_reports[self.blow_seen.min(c.blow_reports.len())..].to_vec();
        self.blow_seen = c.blow_reports.len();
        for r in fresh {
            if r.who == avatar {
                match creeer_sim::strike::correction(self.sounded, r.missed) {
                    creeer_sim::strike::BlowCorrection::Agrees
                    | creeer_sim::strike::BlowCorrection::AlreadySounded => {}
                    creeer_sim::strike::BlowCorrection::SoundAlone => self.pending = Some(r),
                    creeer_sim::strike::BlowCorrection::ReplaceWhoosh => {
                        if let Some(key) = self.whoosh_key.take() {
                            if let Some(out) = &mut self.out {
                                out.stop(key);
                            }
                            self.stops.retain(|(k, _)| *k != key);
                        }
                        if let Some((swing, head)) = self.swing_of(h, avatar) {
                            self.blow_sound(h, &swing, head, r.at, r.on, r.member.as_ref());
                        }
                        self.sounded = Some(true);
                    }
                }
            } else {
                let Some((swing, head)) = self.swing_of(h, r.who) else {
                    continue;
                };
                if r.missed {
                    self.whoosh(h, &swing, head, r.at);
                } else {
                    self.blow_sound(h, &swing, head, r.at, r.on, r.member.as_ref());
                }
            }
        }
    }

    /// The player's own blow, at its captured swing's own blow time, on the aim locked
    /// when the swing began (its body there as it stands now), the server's report
    /// correcting it: landed, its thunk on that material; missed, the head's whoosh.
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
            // Captured at the swing's start (audit F7): what was aimed then, where its
            // body stood then — never the crosshair at blow time — and its swing then.
            let aimed = c.swing_aims.get(&avatar).copied();
            self.locked = aimed.map(|a| {
                let poses = c.poses();
                let pose = a
                    .body
                    .and_then(|id| poses.get(&id))
                    .map(|p| Frame64::new(p.position, p.orientation));
                let member = self.member_at(h, a.point, a.body);
                LockedAim {
                    point: a.point,
                    body: a.body,
                    was: pose,
                    member,
                }
            });
            self.own_swing = c.captured_swing(avatar);
            self.sounded = None;
            self.pending = None;
            self.whoosh_key = None;
        }
        let Some((swing, head)) = self.swing_of(h, avatar) else {
            if now.is_none() {
                self.own_swing = None;
            }
            return;
        };
        let blow = swing.to_blow();
        if was.is_some_and(|w| w < blow) && now.is_some_and(|n| n >= blow) {
            if let Some(r) = self.pending.take() {
                self.sounded = Some(!r.missed);
                if r.missed {
                    self.whoosh_key = self.whoosh(h, &swing, head, r.at);
                } else {
                    self.blow_sound(h, &swing, head, r.at, r.on, r.member.as_ref());
                }
            } else if let Some((landed, point, body, member)) = self.predicted(h) {
                self.sounded = Some(landed);
                if landed {
                    self.blow_sound(h, &swing, head, point, body, member.as_ref());
                } else {
                    self.whoosh_key = self.whoosh(h, &swing, head, point);
                }
            }
        }
        if now.is_none() {
            self.own_swing = None;
        }
    }

    /// Plays a crisp high-frequency click and brief sizzle crackle for a physical
    /// spark burst of thermal energy `energy_j` (J) at world `at` (m). Triggered
    /// purely by positive finite `energy_j` (LAWS 7: no tool or material checks).
    pub(crate) fn spark(&mut self, at: DVec3, energy_j: f64, ears: DVec3) {
        let seed = self.next_seed();
        if let Some(spec) = spark_burst_spec(at, energy_j, seed) {
            self.play(spec, ears);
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

/// Synthesizes a short crisp click + high-frequency grain sizzle for a spark burst
/// of energy `energy_j` (J) at world `at` (m). Returns `None` unless finite and > 0.
pub(crate) fn spark_burst_spec(
    at: DVec3,
    energy_j: f64,
    seed: u64,
) -> Option<creeer_audio::VoiceSpec> {
    if !(energy_j.is_finite() && energy_j > 0.0 && at.is_finite()) {
        return None;
    }
    use creeer_audio::modes::Modes;
    use creeer_audio::voice::{Bus, Click, Envelope, Excite, VoiceSpec};
    #[allow(clippy::cast_possible_truncation)] // physical audio scaling in f32
    let strength = (energy_j as f32).sqrt().clamp(0.15, 1.8);
    #[allow(clippy::cast_possible_truncation)]
    let count = (8.0 + energy_j as f32 * 10.0).clamp(8.0, 28.0);
    let mut modes = Modes::default();
    modes.push(3400.0, 95.0, 0.22 * f64::from(strength));
    modes.push(5900.0, 120.0, 0.16 * f64::from(strength));
    modes.push(9200.0, 150.0, 0.11 * f64::from(strength));
    let click = Click {
        gain: 0.28 * strength,
        contact: 4.0e-5,
        corner: 2600.0,
        baffled: false,
    };
    #[allow(clippy::cast_possible_truncation)]
    let peak = modes.peak() as f32 + click.reach();
    Some(VoiceSpec {
        at,
        bus: Bus::Effects,
        key: 0,
        modes,
        click,
        excite: Excite::Grains {
            count,
            seconds: 0.14,
            exponent: 1.6,
            shape: Envelope::Burst,
        },
        peak,
        seed,
    })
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
