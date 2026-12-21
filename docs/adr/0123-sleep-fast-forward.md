# ADR-0123: Sleep time-skip and thermal fast-forward

- **Status:** Accepted
- **Context:** G3 runs in real time (charcoal mounds take 1–3 days, bloomeries 4–8 hours; `docs/milestones/g3-plan.md`, decided 2026-12-12). There is no world-clock compression and no catch-up while away. Sleeping is the player's physical way to wait through a long burn overnight without magic "finish smelting" shortcuts (`LAWS.md` laws 3, 7, 10, 12).
- **Builds on:** ADR-0010 (thermal networks), ADR-0013 (materials and chemistry), ADR-0016 (multi-rate coupling), ADR-0056 (matter law), ADR-0065 (heat state, hearth parcel, enclosures).
- **Evidence:** `crates/creeer_server/src/world/sleep_skip.rs`, `crates/creeer_server/src/world/sleep_skip_tests.rs`, `crates/creeer_net/src/message/command.rs`.

## Prior work

| System / reference | Approach | Takeaway for Creëer |
|---|---|---|
| Explicit vs. implicit thermal integration (Incropera; ADR-0010) | Backward Euler is unconditionally stable for linear conduction (`creeer_thermal::Network::step`). Explicit Euler on advection/radiation/wall-loss has a strict stability bound `dt < C / G`. | `conduct_inward` can take large steps directly; `Hearth::step` and `HotSite::step` need `dt` bounded by their physical time constants `tau_flush`, `tau_wall`, and `tau_rad`. |
| Adaptive Courant / RC timestep selection | Choose `dt <= c * min(tau_i)` (with safety factor `c = 0.5`) from current parcel mass, heat capacity, airflow, wall conductance, and radiative conductance. | Zero hardcoded material constants (`LAWS.md` law 2): `dt` scales automatically from the actual hearth/enclosure geometry and airflow. |
| Sleep skip in survival sims (*Minecraft*, *Don't Starve*, *The Long Dark*) | Most games advance a clock and fast-forward or fake furnace progress timers. *Kerbal Space Program* time-warp runs the real equations at coarser steps or rails. | Adapt KSP's approach to thermal physics: step the real `HotSite`, `ShaftSite`, `EnclosureRegistry`, `CastingNode`, and `conduct_inward` laws with stability-bounded coarser `dt`, zero outcome shortcuts. |

## Decision

1. **Wire protocol (`creeer_net`, protocol 65):**
   - Add `Command::Sleep { seconds: f64 }` (tag `36`).
   - Bump `PROTOCOL_VERSION` from `64` to `65`. (Stale assertions in `roundtrip_tests.rs` that still checked `63` are brought to `65`.)
2. **Request gating & multiplayer readiness (`ServerWorld::request_sleep`):**
   - Reject non-finite or non-positive durations (`!seconds.is_finite() || seconds <= 0.0`) without mutating state.
   - Clamp valid positive finite durations to `60.0..=86_400.0` seconds (1 minute to 24 hours).
   - For a player (`Some(avatar)`): refuse if the avatar body is missing, fallen, airborne, or moving faster than `MAX_SLEEP_SPEED_M_S` (`1.0` m/s).
   - Track sleeping players in `ServerWorld::sleeping: BTreeMap<EntityId, f64>`. In single-player (1 player) or host call (`by: None`), sleep executes immediately; in multiplayer, it executes once every player in the world is sleeping, advancing by the minimum requested duration.
   - Movement or jump input in `steer()` can cancel a waiting sleep entry cleanly.
3. **Stability-bounded thermal fast-forward (`ServerWorld::advance_sleep`):**
   - Reject non-finite or non-positive durations (`!duration_s.is_finite() || duration_s <= 0.0`) without mutating state; cap at `SLEEP_MAX_S` (`86_400.0` s).
   - **Hazard stop:** Before stepping and between coarse iterations, scan awake non-clamped rigid bodies; if any body exceeds `MAX_AWAKE_SPEED_M_S` (`0.5` m/s), stop cleanly and return `SleepStop::AwakeHazard` with exact elapsed seconds so `self.tick` matches stepped physics.
   - **Exact conservation & single path:** Reuse the existing `HotSite::step`, `ShaftSite::step`, `EnclosureRegistry::step`, `hot_casts_step`, and `conduct_inward` laws directly (zero duplicated reaction formulas, zero magic shortcuts).
   - **Credit handoff:** Consume any leftover `parked_credit_s` on `HotSites::entries` and `enclosure_credit_s` on `HeatLive` on the first iteration before advancing the main clock so no partial second is dropped or double-counted.
   - **Joined bellows at rest:** No player is pumping hand bellows while asleep, so any hot site joined to an unpumped chamber receives `0.0` airflow during sleep while keeping its default restored on exit.
   - **Adaptive timestep `safe_dt`:**
     - If every thermal site, shaft, enclosure, and mould pool is cold/asleep, leap by `SLEEP_COLD_DT_S` (`60.0` s) per iteration.
     - Otherwise compute `dt_lim = min(0.5 * tau_flush, 0.5 * tau_wall, 0.1 * tau_rad_bed, 0.1 * tau_rad_charge)` across all awake sites/shafts/enclosures (clamped to `[SLEEP_MIN_DT_S, SLEEP_HOT_MAX_DT_S]`, i.e. `[0.1, 10.0]` s; and capped to `1.0` s while mould pools are freezing).
     - `tau_flush = n_gas / n_air_per_s` prevents flushing more than half the gas parcel volume in one step (avoids quenching/artificial ambient overwrite).
     - `tau_wall = C_gas / wall_g` prevents explicit Euler wall loss from overshooting below ambient.
     - `tau_rad_bed = C_lump / (4 * eps * sigma * A_rad * T^3)` (Courant `0.1`) prevents an exposed bed from plunging across the cooling curve in a single step (measured before adding this bound: `charge_T` lagged `323.1 K` vs `400.1 K` fine; after adding it: `394.0 K` vs `400.1 K`, `1.5%` error).
     - `tau_rad_charge = C_charge / (4 * eps * sigma * A * T_max^3)` (Courant `0.1`) prevents explicit radiative exchange from overshooting the bed temperature.
     - If a step produces a non-finite temperature anywhere, stop loudly with an error (never propagate `NaN`).
   - **Write-back & clock sync:** After the loop, write back crucible charge bulks, bed bulks, solver body masses, shaft node/accumulator bulks + snapshots, and enclosure `solid.heat` values, using the same formulas as the 10 Hz tick so the next live tick sees zero staleness. Advance `self.tick` by `(elapsed_s / DT).round() as u64` (keeping `Server::net_tick` monotonic).
   - **Sky/sun clock:** `ServerWorld::tick` is currently the sole authoritative world clock; client-side `day_fraction` in `planet_view.rs` is not yet server-replicated. Once server sky time exists, it will derive directly from `self.tick` (or advance by `elapsed_s`), with no extra shortcut.

## Invariants

- Mass and element conservation hold identically to normal stepping (clamped fuel drying/pyrolysis/oxidation inside `FuelLump::step` and `HotSite::step`).
- Cold/unlit hearths stay cold (`bed_k < SLEEP_K && charge_k < SLEEP_K` returns `asleep: true`, never ignites).
- Zero `NaN` or runaway temperature under coarse steps.
- Bit-identical determinism across repeated runs (ordered `BTreeMap` iteration, `creeer_math::det` math, fixed initial `safe_dt` computation).
- `duration <= 0` or non-finite leaves `ServerWorld` untouched.

## Validation & measured cost

Measured in release mode (`cargo test --release -j 2 -p creeer_server --lib sleep_skip -- --nocapture`):
- **8-hour open hearth (`0.2 kg` charcoal, `300 L/min`):** `0.034 s` wall-clock (`502` steps: adaptive hot steps while cooling, then `60 s` cold leaps), `bed_mass 0.1995 -> 0.1994 kg`, `bed_T 821.2 -> 468.6 K`, `charge_T 314.5 -> 394.0 K`.
- **8-hour insulated burn (`0.2 kg` charcoal, `2 L/min`, low wall/radiation loss):** `0.112 s` wall-clock (`1,298` steps), `bed_mass 0.1980 -> 0.1826 kg` (`15.4 g` real fuel consumed), `bed_T 868.3 -> 467.0 K`, `charge_T 472.8 K`.
- **60 s fine (`0.1 s`) vs coarse (`sleep_skip`, `23` steps):** `bed_mass 0.19935 vs 0.19940 kg` (`0.025%`), `bed_T 472.8 vs 468.6 K` (`0.9%`), `charge_T 400.1 vs 394.0 K` (`1.5%`).
- **Determinism:** two 1-hour runs produce bit-identical `HearthState`, bed mass/temperature, and charge temperature.
- **Negative controls & consensus:** `0`, negative, `NaN`, and `±inf` rejected without mutating state; cold unlit hearth stays cold; multiplayer waits for all players and uses the shortest clamped duration.

## Limits

- Rigid-body dynamics do not step during sleep; awake moving hazards abort sleep early rather than running full 60 Hz physics for 28,800 s.
- Server-replicated sky/sun `day_fraction` and bed-entity interaction UI are deferred to a client/HUD follow-up.
- Shaft sites whose bottom donor feeds new lumps or live enclosures whose fuel shrinks across a radius quantum rely on the write-back at sleep exit; live rebuild mid-sleep is not triggered because geometry does not move while bodies are parked.
