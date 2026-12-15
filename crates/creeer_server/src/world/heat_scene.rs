//! The G3.2 fire play scene (step 8, research section 8 step 8): the
//! player-facing proof of the whole fire chain in one scripted run —
//! a forge hearth roaring up under hand-bellows blast with a crucible
//! charge going melt-ready, three more hearths live beside it, and a
//! charcoal clamp run stack -> cover -> vent -> seal -> cool -> open.
//! No new physics and no tuned numbers: every rig below is a landed
//! step's stated rig restated with its source (the step-3 hearth
//! sweep, step-5's sustained hand pumping, S2's hot site, step-4's
//! clamp pile), and every outcome asserted is a physical outcome of
//! those rigs (LAWS 6/12: the script commands where the hand means
//! the board to be and what matter is stacked, covered and vented;
//! temperatures, melt and char yield emerge).
//!
//! Bench time is tick-counted at the game's own rates, stepped
//! without a player waiting (no time-skip mechanic is added): the
//! chamber at 60 Hz beside the tick, the hot sites at their 10 Hz
//! island rate, the clamp at its rig's 1 s step. A master tick here
//! is 1/60 s of bench time; each master tick's wall time is recorded
//! for the perf gate (step 8: worst tick <= 5 ms, p99 <= 2 ms with
//! four hearths live). Shaft-driven blast is the recorded variant
//! (step 6's rig): the scene core is hand-driven, per the step-8
//! brief's preference. This is a rig-composed thermal/visual
//! verification scene: it bypasses the hosted `World` (no player
//! build/charge/pump in play), so the scripted hand feeds the site
//! through `HotSite::set_airflow_m3_s`, the seam step 5 landed for
//! exactly this caller. Formation of a chamber assembly from built
//! matter, its nozzle join into a live site, and the enclosure live
//! feed in the hosted `World` are owned by the `g3-heat-live-hook`
//! task (ANSWERS 2026-12-15 14:35 condition), not step 9.

use creeer_materials::MaterialTable;
use creeer_sim::items::kit::Densities;

#[path = "heat_scene_clamp.rs"]
mod clamp;
#[path = "heat_scene_forge.rs"]
mod forge;
#[path = "heat_scene_rig.rs"]
mod rig;

/// Ambient kelvin / pressure (Pa) / air oxygen fraction: the step-3
/// rig's stated air (research 5.3; argon lumped into N2).
pub(super) const AMBIENT_K: f64 = 293.15;
pub(super) const AMBIENT_PA: f64 = 101_325.0;

/// Forge duration (s of bench time): the S2 rig's ten minutes.
pub(super) const FORGE_S: f64 = 600.0;
/// Master tick (s): the game's 60 Hz tick; sites step every sixth.
pub(super) const TICK_S: f64 = 1.0 / 60.0;
pub(super) const SITE_DT_S: f64 = 0.1;
/// Hot-site count live in the scene (the step-8 perf gate's four).
pub(super) const SITES: usize = 4;
/// Steady airflow (L/min) stated for the three unpumped hearths: the
/// step-3 sweep's peak arm (research 2.6), as rig input data.
pub(super) const STEADY_L_MIN: f64 = 300.0;

fn densities() -> Densities {
    static D: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    D.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("packs load"))
        .clone()
}

// --- Outcomes and the run ---

/// The forge segment's measured outcomes (physical quantities only).
#[derive(Clone, Debug)]
pub struct ForgeOutcome {
    pub peak_bed_c: f64,
    pub final_bed_c: f64,
    pub final_charge_k: f64,
    /// The lowest solid fraction the charge pool reached (melt-ready
    /// is this below 1, S1's partly-molten band).
    pub min_fraction_solid: f64,
    pub final_fraction_solid: f64,
    /// Pool mass (kg) at the minimum-fraction point, read from the
    /// site's liquid pool bulk (the brief item-3 hash inputs).
    pub pool_mass_at_min_kg: f64,
    /// Pool mass (kg) at segment end (same source).
    pub final_pool_mass_kg: f64,
    /// Mean nozzle delivery over the segment (L/min at ambient).
    pub mean_l_min: f64,
    /// Peak bed (degC) over all four live sites.
    pub peak_bed_any_c: f64,
}

/// The clamp segment's measured outcomes.
#[derive(Clone, Debug)]
pub struct ClampOutcome {
    pub char_kg: f64,
    pub virgin_kg: f64,
    pub ash_kg: f64,
    pub peak_bed_c: f64,
    /// Dry charge as stacked (kg).
    pub dry_kg: f64,
    /// Air-dry charge as stacked (kg, water included).
    pub wet_kg: f64,
    /// Bed temperature (degC) after the cool+open segments.
    pub final_bed_c: f64,
}

/// One full scene run: outcomes plus every master tick's wall time
/// (ms, forge segment at 60 Hz ticks and clamp island steps).
#[derive(Clone, Debug)]
pub struct SceneReport {
    pub forge: ForgeOutcome,
    pub clamp: ClampOutcome,
    pub tick_ms: Vec<f64>,
    pub forge_ticks: usize,
    pub clamp_ticks: usize,
}

impl SceneReport {
    /// Char scaled to the research charge (section 2.8.3: 33-50 kg
    /// charcoal per 200 kg air-dry wood): the honest scale statement
    /// is this ratio, printed wherever the band is quoted.
    pub fn char_per_200kg_airdry(&self) -> f64 {
        self.clamp.char_kg * 200.0 / self.clamp.wet_kg
    }

    /// FNV-1a over the asserted outcomes' bits (temperatures, pool
    /// phase, masses): the determinism-replay hash (step 8 gate:
    /// same scripted inputs, same hash).
    pub fn outcome_hash(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |v: f64| {
            for byte in v.to_bits().to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        mix(self.forge.peak_bed_c);
        mix(self.forge.final_bed_c);
        mix(self.forge.final_charge_k);
        mix(self.forge.min_fraction_solid);
        mix(self.forge.final_fraction_solid);
        mix(self.forge.pool_mass_at_min_kg);
        mix(self.forge.final_pool_mass_kg);
        mix(self.forge.mean_l_min);
        mix(self.clamp.char_kg);
        mix(self.clamp.virgin_kg);
        mix(self.clamp.ash_kg);
        mix(self.clamp.peak_bed_c);
        for tick_count in [self.forge_ticks, self.clamp_ticks] {
            for byte in (tick_count as u64).to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        hash
    }
}

/// Percentile `q` (0-100) of `samples` (the play-bench report's form).
pub fn percentile(samples: &[f64], q: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut v = samples.to_vec();
    v.sort_by(f64::total_cmp);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let i = ((q / 100.0) * (v.len().max(1) - 1) as f64).round() as usize;
    v.get(i).copied().unwrap_or(0.0)
}

/// The scene run's clean-window length (ticks): 600 consecutive
/// master ticks (10 s of bench time) must all sit inside both gates.
pub const SCENE_TICK_WINDOW: usize = 600;

/// The one tick-gate estimator (fix round 1, R2; budgets unchanged:
/// worst tick <= 5 ms, p99 <= 2 ms, LAWS 11 — the strata/step-3b
/// clean-window form lead-accepted on this track): true iff some
/// window of `window` consecutive samples has max <= 5 ms AND p99
/// inside the window <= 2 ms. Fewer samples than the window is
/// false (no vacuous pass); a genuine sustained cost over either
/// gate fails every window. Raw worst/p99 are always reported
/// alongside by callers.
pub fn tick_gates_pass(samples: &[f64], window: usize) -> bool {
    if window == 0 || samples.len() < window {
        return false;
    }
    samples
        .windows(window)
        .any(|win| win.iter().copied().fold(0.0, f64::max) <= 5.0 && percentile(win, 99.0) <= 2.0)
}

/// Runs the whole scripted scene once (see the module docs): forge
/// segment, then clamp segment. Deterministic: same inputs, same
/// outcomes bit for bit (the replay gate runs it twice).
pub fn run() -> SceneReport {
    let d = densities();
    let table: MaterialTable = d.materials().clone();
    let (forge, mut tick_ms) = forge::run_forge(&d, &table);
    let forge_ticks = tick_ms.len();
    let (clamp, clamp_ticks_ms) = clamp::run_clamp(&d);
    let clamp_ticks = clamp_ticks_ms.len();
    tick_ms.extend(clamp_ticks_ms);
    SceneReport {
        forge,
        clamp,
        tick_ms,
        forge_ticks,
        clamp_ticks,
    }
}

#[cfg(test)]
#[path = "heat_scene_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "heat_scene_tests2.rs"]
mod tests2;
