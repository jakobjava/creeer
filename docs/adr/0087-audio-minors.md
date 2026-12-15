# ADR-0087: Audio audit minors — queue control, continuous lifecycle, gusts, limiter knee, degenerate rates, decay floor

- **Status:** Proposed (fix-audit-audio-minors branch; lead renumbers at merge). Fixes minors
  m10, m11, m13, m14, m16, m17, m18, m19, m20, m21 of `docs/audits/audit-render-audio-ui.md`
  at merge base `5713d4e1`. m12 and m15 are explicitly deferred (below). No save/protocol
  change (still g3 save 30 / protocol 53); `crates/creeer_audio/**` only, no new deps.
- **Builds on:** ADR-0037 (sound: modes, hearing window, mixer, limiter), ADR-0080
  (audit majors: pascal loudness, culled-top, finite guards).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Lock-free SPSC command queues (the previous `rtrb` ring), and watermark admission (plays admitted only below a reserved headroom kept for controls) | A full lock-free ring drops whatever arrives; a watermark instead refuses excess plays so controls always fit | **Not taken as-is.** The lead decision is drop-oldest-play eviction, which a lock-free ring cannot express (no producer-side eviction). A bounded `Mutex<VecDeque>` with preallocated capacity gives exact eviction; the lock is held for ≤512 cheap copies, the audio callback drains into a preallocated buffer, and steady-state allocation stays zero (below). The watermark was rejected on semantics, not measured cost. |
| Lookahead limiters generally (e.g. Faust library compressors, standard DSP practice): the gain reduction for a peak is computed from the loudest sample *in the look-ahead window*, and release only proceeds once peaks have passed | Recovery inside the look-ahead lifts the gain before the peak arrives and undoes the attack | **Taken (m16).** Recovery is gated on "no hot sample in flight" — the window-minimum semantics without a per-sample window scan (a hot counter). |
| One-pole driven by white noise: variance gain `k/(2−k)` (textbook discrete-time result) | A normalised gust/smoother is one multiply by `sqrt((2−k)/k)` (times the input's own σ correction) | **Taken (m14).** The 0.08 Hz gust is normalised to unit variance by construction at any rate. |
| Per-second smoothing coefficients `1 − exp(−1/(rate·τ))` (standard in audio DSP for control-rate smoothing) | Fades take the same seconds at every sample rate | **Taken (m17).** The old per-sample constants are re-derived as per-second rates calibrated to reproduce them exactly at 48 kHz. |
| Voice management that re-admits a culled voice when its parameters change (FMOD/WWise style voice allocation) | A sound refused under a loud window is not lost forever; later parameter updates retry it | **Taken in our terms (m11).** Culled keyed continuous specs are remembered (bounded, FIFO) and a later `Change` retries admission with retuned peak. |

## Decision

All fifteen failing-first tests were written and run red before any fix (47 passed, the 15
new ones failed — numbers below as "was"), then implemented. Commits: red tests → fixes → ADR.

- **m10 (queue overflow drops `Stop`).** `output.rs`'s fixed 512 ring is now a
  `CommandQueue` (`Mutex<VecDeque<Command>>`, capacity preallocated at open). On a full
  queue the incoming command evicts the oldest queued `Play`
  (`QueuePush::EvictedPlay`, counted in `Audio.lost`); only a queue full of control
  commands refuses. Was: `Stop` push `Refused` at 512 queued. Now: `EvictedPlay`, the
  `Stop` reaches the mixer; after 600 plays + one `Stop`, seeds 89..600 survive.
- **m11 (continuous lifecycle).** Three parts:
  1. `Change` refreshes `spec.peak` through the same retune path as `Play`:
     `VoiceSpec::retuned` (`spec.rs`) scales the played peak by the drive ratio
     (rub force, creak slip, wind level — the quantities the peaks are proportional to
     in `happenings`), with the per-kind formulas as fallback; the mixer raises its
     window `top` to the refreshed loudness heard. Was: 10× force `Change` left peak
     0.2309 Pa and top 0.2308 Pa. Now: peak 0.2275 → 2.2752 Pa, top 2.2737 Pa.
  2. A culled keyed continuous `Play` is remembered (`Mixer.pending`, preallocated 128,
     FIFO-forgetting, cleared by `Stop`); a later `Change` for that key retries
     admission with the retuned spec. Was: wind culled under a blast, later `Change`
     left `playing []`. Now: key 9 playing, started 2.
  3. A kind-changing keyed `Play` replaces the voice wholesale (slot removed, new spec
     admitted — position, bus, modes, click, seed included). Was: Rub kept playing at
     the old place/peak. Now: Wind at the new place, peak 0.05 Pa, ambience bus.
- **m13 (wind retune stale RMS).** The wind arm of `Voice::change` now sets
  `noisy = unit_noise(200 + 40·speed, rate)` exactly as the rub arm does (was: filter
  retuned, normalisation kept). Was: noisy 18.009 kept, RMS ratio 2.53× over
  0→20 m/s at the same level. Now: noisy 8.054, rendered RMS 0.964 Pa against the
  1 Pa peak (band [0.5, 2]; gust silenced in that measurement, see rejected table).
- **m14 (gusts crushed ~1e5).** The gust one-pole now runs at a true 0.08 Hz (the audio
  corner floor of 1 Hz would have made it flutter, not gust) driven by `signed()`
  (variance 1/3), and its output is multiplied by `sqrt(3(2−k)/k)` — `k/(3(2−k))`
  variance in, ×`3(2−k)/k` = unit variance out, σ ≈ 1 by construction at any rate.
  The ±2.5 clamp and the cube are unchanged and now live. Was: slow-envelope
  σ/mean 0.081 over 10 s. Now: 0.293 (audit band [0.15, 0.6]). Side effect stated
  plainly: mean wind power rises by the gust factor's `E[(1+0.3g)^6] ≈ 2.7`
  (RMS ×1.65 at the same asked level) — that is the gusting the finding asks for;
  `hearing.ron` levels are untouched.
- **m16 (limiter knee).** Attack derived from an allowed residual, not a magic number:
  `(1 − attack)^AHEAD = GAP_RESIDUAL = 1e-5` (a decade under the brief's 1e-4 bound,
  for float margin), so `attack = 1 − 1e-5^(1/64) ≈ 0.165`/sample and by the time a
  peak arrives the gain gap is closed to 1e-5 of itself. Recovery is additionally
  gated: `want` does not recover while hot samples are in flight (below). Was:
  100 FS impulse → 0.99999. Now: 0.9010 (≤ 0.95). Effective release is now the
  cascade of the `want` recovery and the gain chase (both 0.2 s), ≈0.3 s — stated,
  not hidden.
- **m17 (degenerate rates/counts; 48 kHz assumptions).**
  - `filters::corner` orders its bounds by construction (`lo = min(1, 0.45·rate)`,
    non-finite corner → ceiling) and every constructor sanitises the rate
    (`sane_rate`: degenerate → 48 kHz), so `rate < 2.22 Hz`/NaN can no longer panic
    the clamp or poison coefficients.
  - A non-finite/≤0 device rate makes the *mixer* silent (rate sentinel 0): `render`
    fills silence, `Play` is culled, listener/volumes still tracked; `set_rate` with a
    usable rate resumes. Was: fell back to 48 kHz and played (0.36 FS peak in the
    test). Now: peak 0, no panic, for 0 / −1 / NaN / ∞.
  - Voice capacity clamped to 128 in `sane_settings`: the shipped bound
    `Library::validate` already enforces 1..=128 voices (pack ships 32), so an absurd
    direct caller's `Vec::with_capacity` can no longer abort the game.
  - Eases are per-second: rub/creak level 96/s, wind level and mixer volume/scale
    recovery 96/s and 24/s — `1 − exp(−rate/rates)` forms reproducing the old
    per-sample 0.002/0.0005 at 48 kHz (0.001998/0.000500 at 48 kHz). Was: wind
    stop-fade 1.722 s at 8 kHz vs 0.288 s at 48 kHz. Now: 0.288 s at both.
  - `Audio::load` divides by the device rate the audio thread publishes in
    `Shared.rate` (fallback: the pre-device 48 kHz). Was: 0.25 for 0.5 s mixing per
    1 s at 96 kHz. Now: 0.5.
- **m18 (rate change discards mixer).** `Mixer::set_rate` retunes in place: voices keep
  spec/time/level/RNG (filters retuned keeping state; bank poles rebuilt with each
  surviving mode's ringing state carried over by mode identity,
  `Bank::retuned`; travel waits rescaled samples→seconds→samples); listener, volumes,
  pending specs, window and stats are untouched; the limiter carries its delay/gain
  state (`Limiter::retuned`). `Engine::process` calls it instead of recreating the
  mixer. Was: keys `[]`, volumes reset to 1/1/1, listener home. Now: keys 41/42,
  volumes and listener preserved, wind audible after the change.
- **m19 (very-low-loss modes never end).** Termination by construction in `Bank::new`
  (the one loading path): effective decay floored at `MIN_DECAY = ln(10⁴)/600 ≈
  0.01535/s` — `done()` needs reach < 1e-4·peak, i.e. `ln(10⁴)/decay` seconds, so the
  floor bounds any voice's ringing to 600 s — and the f32 pole is forced ≤ its true
  value by a one-bit step-down when the cast rounds up (plus a `< 1.0` backstop), so
  the effective decay is ≥ the floor at any rate (see rejected table for why the
  step-down is load-bearing). Was: decay 6e-4/s → pole exactly 1.0, never ends.
  Now: pole 0.999999642, falls to 1e-4 in 536.5 s (analytic from the bank's own pole,
  labelled in the test).
- **m20 (rub peak / diffuse steal).**
  - (a) `happenings::rub`'s modes-path peak now carries the share of the fluctuation
    noise (flat to `corner`) above the 30 Hz floor, `(corner − 30)/corner`: a
    stationary crate's peak collapses to nothing while a real slide (corner 1500 Hz
    at 1.5 m/s) keeps 98% of its modes term. Was: rest 0.169 Pa vs sliding 0.231 Pa.
    Now: rest 0.000000 Pa vs sliding 0.2275 Pa.
  - (b) The steal accept test measures a diffuse victim at the same distance-free
    loudness selection used (`heard(loudness, 1.0)`), one rule both sides. Was: the
    0.05 Pa whisper stole the 0.1 Pa wind's slot from 100 m. Now: culled 1, stolen 0,
    wind keeps its slot.
- **m21 (inaudible modes counted in peak; travel wait).** `audible_peak` (`spec.rs`)
  subtracts the ≥0.45·rate modes' share of `spec.peak` by the per-kind formulas,
  applied in `Voice::new` and in the mixer's admission loudness (one function, both
  paths). Was at 8 kHz: loudness/top 2.000 Pa counting a silent 6 kHz mode. Now:
  1.000 Pa / top 0.996 Pa. `space::travel` is capped at 5 s (~1.7 km; the shipped
  hearing range gathers ≤300 m ≈ 0.9 s, so 5 s is headroom for offline scenes while
  bounding a silent slot's hold — was ~48.6 min at 10⁶ m).

Behaviour changes vs shipped, stated plainly (all are the findings' intended fixes):
wind loudness up by the gust factor at the same asked level (m14); continuous
retunes now track their peaks/top (m11/m13); rub peaks fall slightly at very low
sliding speeds by the band share (m20a, 2% of the modes term at 1.5 m/s); limiter
release ≈0.3 s cascaded instead of 0.2 s (m16); peaks at low device rates count
only audible modes (m21). **No shipped ring is shortened by m19** — table below.

## m19 shipped-loss measurement (every shipped matter, `Library::base`)

Decay at the lowest frequency modes are kept (20 Hz, `Modes::push`'s gate) is
`π·20·η`; real modes are ≥20 Hz and carry ≥0 extra damping, so these are floors per
matter. The floor 0.01535/s binds nothing shipped (minimum 0.01885/s, steel, +23%).

| η (loss factor) | Decay at 20 Hz (1/s) | Matters |
|---|---|---|
| 3e-4 | 0.0188 | steel_s235 |
| 1e-3 | 0.0628 | steel_hardened, aluminium_6061_t6, copper_c11000, titanium_6al4v, glass_soda_lime, tin_white, bronze_sn10_cast, iron_bloom |
| 2e-3 | 0.1257 | hand, charcoal_wood, clay_fired, fireclay |
| 5e-3 | 0.3142 | ice, granite, charcoal, fired_clay, slag_fayalite, clay_unfired |
| 6e-3 | 0.3770 | concrete_c30 |
| 8e-3 | 0.5027 | spruce_c24 |
| 1e-2 | 0.6283 | tallow |
| 2e-2 | 1.2566 | spruce_green, pine_green, birch_green, oak_green |
| 2.5e-2 | 1.5708 | spruce_bast, pine_bast, birch_bast, oak_bast |

(30 matters, measured from `Library::base().matters` on this base; decay there is
`π·f·η` with `extra ≥ 0` at build time.)

## Deferred (explicitly out of this slice, untouched)

- **m12** (whoosh peak overestimates ~60–100×, audit confidence medium): `happenings::
  whoosh` still sets `peak = click.reach()·drag`. The m11 ratio retune preserves
  whatever calibration a whoosh `Play` carries, and m20's band does not touch it
  (its modes are empty). Deferred to a maintainer decision on the estimate's
  spectral model.
- **m15** (HDR window vs LAWS 9/10 — a maintainer decision per the audit): the
  window semantics (`top` rides the loudest begun, release 2 s) are unchanged;
  m11 only makes `Change` raise `top` for sounds actually playing, consistent with
  the documented intent.

## Measured and rejected

| Experiment | Measured | Why rejected |
|---|---|---|
| m16: derived attack only (`ε = 1e-5`), `want` still recovering inside the look-ahead | 100 FS peak still 0.99999 | In 64 samples `want` recovers ~0.0064 toward 1 — comparable to the 0.009 target gain itself. The attack closes the gap to a *moving* target. Fixed by hot-in-flight gating instead. |
| m16: attack + gain chases a rising `want` at the release rate (no gating) | 0.99995714 | Gain ≈ `want` at exit either way; chase rate is irrelevant while `want` itself rises. Gating is the load-bearing half. |
| m19: nominal floor with nearest-f32 cast | Pole 0.999999702, ends in 643.8 s (> 600) | Half an ulp below 1.0 at 48 kHz is ~2.98e-8 ≈ 7% of the floored pole's `1−r`; rounding up ate the margin. Fixed by the one-bit step-down. |
| m13 test protocol: before/after RMS ratio over 0.5–2 s windows | Ratio 3.50 after the fix (0.94 → 3.29), driven by the gust realisation | The gust's ~2 s correlation swamps a short window; the ratio measures gusts, not normalisation. Replaced by the audit's own form (RMS vs peak band, gust silenced to isolate the filter path) plus an exact assertion on the normalisation factor. The [0.5, 2] band and the factor check both discriminate the bug (stale: 18.009, RMS ~2.6×). |
| m10 watermark admission (plays refused above 512−reserve, lock-free ring kept) | — (not measured; rejected on semantics) | Keeps the *newest* excess plays out instead of evicting the oldest, and leaves the `rtrb` ring unable to express the lead's drop-oldest rule. The bounded mutex queue implements the rule exactly at zero steady-state allocation. |

## Performance / callback allocations

- Audio callback before: device-rate change allocated a fresh mixer (`Vec` +
  limiter) on the audio thread ("the only allocation the audio thread makes"); pops
  from the lock-free ring allocated nothing.
- After: rate change allocates **nothing** (in-place retune; bank state copy is
  bounded stack arrays, ≤24 modes). The command drain copies ≤512 commands into a
  buffer preallocated at open (`Vec::with_capacity(QUEUE)`), holding the queue lock
  only for the copy. No per-sample work added outside the existing voice/mixer/
  limiter loops (limiter adds O(1) hot-counter bookkeeping per sample).
- Worst server tick ≤5 ms untouched (no server changes).

## Files

`crates/creeer_audio/src/`: `output.rs` (+`output_tests.rs`, `CommandQueue`, device
rate publishing, `load`), `mixer.rs` (+`mixer_ext.rs`, `mixer_minors_tests.rs`;
admission/pending/retune, `set_rate`, per-second eases, voice clamp),
`settings.rs` (new: volumes/commands/settings/stats/sanitising, split for the line
limit), `voice.rs` (+`voice_drive.rs`, `voice_minors_tests.rs`; eases, gust
normalisation, `set_rate`), `spec.rs` (new: `VoiceSpec`/`Excite`/`Click` moved from
`voice.rs` with `retuned`/`audible_peak`), `filters.rs` (corner/rate guards),
`resonator.rs` (decay floor, pole step-down, `Bank::retuned`), `limiter.rs`
(derived attack, hot gating, `retuned`), `space.rs` (travel cap), `happenings.rs`
(rub band), `lib.rs` (new module declarations). All files ≤400 lines.
