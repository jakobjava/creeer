//! Sleep time-skip and thermal fast-forward (ADR-0123; G3 real-time burns).
//!
//! Sleeping advances the world clock (`ServerWorld::tick`) by stepping the
//! actual thermal, hearth, shaft, enclosure, casting and internal-conduction
//! laws with stability-bounded coarser timesteps (`tau_flush`, `tau_wall`,
//! `tau_rad`), never faking reaction outcomes or skipping physics.

use super::hot_site::HOT_DT_S;
use super::*;
use creeer_net::entity::EntityId;

/// Minimum player-requested sleep duration after clamping (s): 1 minute.
pub const SLEEP_MIN_S: f64 = 60.0;
/// Maximum sleep duration allowed in one fast-forward (s): 24 hours.
pub const SLEEP_MAX_S: f64 = 86_400.0;
/// Player speed above which sleep is refused (m/s).
const MAX_SLEEP_SPEED_M_S: f64 = 1.0;
/// Vertical clearance allowance above ground for standing sleep checks (m).
const SLEEP_GROUND_SLACK_M: f64 = 0.35;
/// Awake body speed above which ongoing sleep aborts cleanly (m/s).
const MAX_AWAKE_SPEED_M_S: f64 = 0.5;

/// Why a sleep fast-forward stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepStop {
    /// The requested duration completed.
    Completed,
    /// An awake body exceeded [`MAX_AWAKE_SPEED_M_S`].
    AwakeHazard(EntityId),
}

/// Summary of a completed or interrupted sleep fast-forward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SleepReport {
    /// Actual simulation time stepped (s).
    pub elapsed_s: f64,
    /// Number of coarse thermal iterations run.
    pub steps: u64,
    /// World ticks added to `ServerWorld::tick`.
    pub ticks_advanced: u64,
    /// Whether the full duration completed or stopped early.
    pub stop: SleepStop,
}

impl ServerWorld {
    /// Whether avatar `id` is currently waiting to sleep.
    #[allow(dead_code)] // read by sleep consensus tests and future UI
    pub fn is_sleeping(&self, id: EntityId) -> bool {
        self.sleeping.contains_key(&id)
    }

    /// Requests sleep fast-forward of `seconds` on behalf of `by` (`None`: host).
    ///
    /// Rejects non-finite or non-positive durations without mutating state.
    /// Valid durations are clamped to [`SLEEP_MIN_S`]..=[`SLEEP_MAX_S`].
    /// In multiplayer, executes once every player present in the world is
    /// sleeping, advancing by the shortest requested duration.
    ///
    /// # Errors
    /// Invalid duration, missing/fallen/airborne/moving player, or thermal error.
    pub fn request_sleep(
        &mut self,
        by: Option<EntityId>,
        seconds: f64,
    ) -> Result<Option<SleepReport>, String> {
        if !seconds.is_finite() || seconds <= 0.0 {
            return Err("sleep duration must be a positive finite number of seconds".into());
        }
        let clamped = seconds.clamp(SLEEP_MIN_S, SLEEP_MAX_S);
        let Some(avatar) = by else {
            return self.advance_sleep(clamped).map(Some);
        };
        let i = self.index(avatar).ok_or("sleeping player has no body")?;
        if self.people.get(&avatar).is_some_and(people::Person::fallen) {
            return Err("cannot sleep while fallen".into());
        }
        let body = &self.world.bodies[i];
        let pos = body.structure.position[0];
        let vel = body.structure.velocity[0];
        if vel.length() > MAX_SLEEP_SPEED_M_S {
            return Err("cannot sleep while moving".into());
        }
        let up = character::plumb(&self.world, pos);
        let clearance = (pos - self.ground_under(pos)).dot(up);
        let (centre, _) = character::heights();
        let on_support = clearance <= centre + SLEEP_GROUND_SLACK_M
            || !self
                .world
                .touching(i, self.heat_live.defaults.contact_margin_m)
                .is_empty();
        if !on_support {
            return Err("cannot sleep while airborne".into());
        }
        self.sleeping.insert(avatar, clamped);
        let live_players: Vec<EntityId> = self
            .ids
            .iter()
            .zip(&self.players)
            .filter_map(|(id, p)| p.as_ref().map(|_| *id))
            .collect();
        let all_sleeping = !live_players.is_empty()
            && live_players.iter().all(|id| self.sleeping.contains_key(id));
        if !all_sleeping {
            self.note(avatar, "waiting for others to sleep".into());
            return Ok(None);
        }
        let target_s = live_players
            .iter()
            .filter_map(|id| self.sleeping.get(id).copied())
            .fold(f64::INFINITY, f64::min);
        self.sleeping.clear();
        let report = self.advance_sleep(target_s)?;
        let note = match report.stop {
            SleepStop::Completed => format!("slept {:.1} s", report.elapsed_s),
            SleepStop::AwakeHazard(_) => format!("woken after {:.1} s", report.elapsed_s),
        };
        for id in live_players {
            self.note(id, note.clone());
        }
        Ok(Some(report))
    }

    /// Scans awake bodies for any fast-moving hazard that should abort sleep.
    fn sleep_hazard(&self) -> Option<EntityId> {
        for (i, body) in self.world.bodies.iter().enumerate() {
            if body.sleep.asleep {
                continue;
            }
            if body.structure.velocity[0].length() > MAX_AWAKE_SPEED_M_S {
                return Some(self.ids[i]);
            }
        }
        None
    }

    /// Fast-forwards the real thermal, hearth, shaft, enclosure, casting and
    /// inward-conduction physics by `duration_s` seconds using adaptive
    /// stability-bounded coarse steps (ADR-0123).
    ///
    /// # Errors
    /// Rejects non-finite or non-positive durations without mutating state,
    /// and refuses to propagate non-finite temperatures.
    pub fn advance_sleep(&mut self, duration_s: f64) -> Result<SleepReport, String> {
        if !duration_s.is_finite() || duration_s <= 0.0 {
            return Err("sleep duration must be a positive finite number of seconds".into());
        }
        let target_s = duration_s.min(SLEEP_MAX_S);
        let Some(densities) = self.items.densities.clone() else {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let ticks = (target_s / DT).round() as u64;
            self.tick += ticks;
            return Ok(SleepReport {
                elapsed_s: target_s,
                steps: 0,
                ticks_advanced: ticks,
                stop: SleepStop::Completed,
            });
        };
        let table = densities.materials().clone();
        // Discover sites once if not yet discovered this session.
        if self.hot.entries.is_empty() && self.hot.shaft_entries.is_empty() {
            self.hot_sites_step(HOT_DT_S);
        }
        self.enclosure_rebuild_clusters(&densities);
        let joined_hot = self.joined_hot_flags();
        self.consume_sleep_credits(&joined_hot, &table);

        let mut elapsed = 0.0f64;
        let mut steps = 0u64;
        let mut stop = SleepStop::Completed;
        while elapsed < target_s - 1e-9 {
            if let Some(hazard) = self.sleep_hazard() {
                stop = SleepStop::AwakeHazard(hazard);
                break;
            }
            let remaining = target_s - elapsed;
            let has_pools = self.has_active_mould_pool();
            let dt = self.sleep_safe_dt(&joined_hot, remaining, has_pools);
            if let Err(err) = self.step_sleep_thermal(dt, &joined_hot, has_pools, &table) {
                self.flush_sleep_thermal_to_matter();
                return Err(err);
            }
            elapsed += dt;
            steps += 1;
        }
        self.flush_sleep_thermal_to_matter();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let ticks = (elapsed / DT).round() as u64;
        self.tick += ticks;
        Ok(SleepReport {
            elapsed_s: elapsed,
            steps,
            ticks_advanced: ticks,
            stop,
        })
    }
}
