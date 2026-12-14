# ADR-00XX: Render/audio audit fixes — crystal shadows, wood loss, pascal loudness, culled top, tombstones, finite guards

- **Status:** Proposed (fix-audit-render-audio branch; renumber at merge). Fixes majors
  M1–M6 of `docs/audits/audit-render-audio-ui.md` at merge base `1cf36060`. Minors
  m1–m30 are out of scope (follow-up slice). No save/protocol change: the sound-data
  rows are pack data, and the M6 validation is load-time only.
- **Builds on:** ADR-0003 (mesh arena), ADR-0026 (surface/vertex packing),
  ADR-0037 (sound: modes, hearing window, mixer), ADR-0041 (parts).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Alpha-tested shadow casting in instanced pipelines (opaque vs cutout depth/shadow draws partitioned by mesh kind) | Whether a mesh casts with discard is a property of the mesh's material kind, decided at registration | **Taken (M1).** The classification is now gated on vertex kind (token/part vs plain), never on the shared detail byte's value alone. |
| Wegst, "Wood for sound" (Am. J. Botany 93, 2006); engineering.ron's green-woods comment (η ≈ 0.02 green, seasoned 0.008; solver `c = η/ω` at 20 Hz) | Wood's loss factor is roughly frequency-independent; the solver's c is calibrated from it at 20 Hz | **Taken (M2).** The acoustic η values are the engineering file's own, cited in `data/sound/materials.ron`. |
| Raghuvanshi & Lin 2006 audibility culling (already the mixer's steal rule); Frostbite HDR-audio window (mixer.rs's documented intent) | Steal/cull comparisons are made at the ears in one unit; the window rides on sounds *begun* | **Taken (M3, M4).** Loudness is converted into pascals through the spec's own peak law; `top` moves only when a sound begins. |
| Tombstone + generation handles (already in `MeshArena`: slot reuse bumps generation so stale ids are ignored) | A removed/reused slot's old references must not act on the new tenant | **Extended (M5).** The same generation now keys `Scene` batches and previews, inside `creeer_render`. |
| Fail-silent degenerate handling elsewhere in the audio code (negated range checks in `Library::check`, silent-mode skips in the resonator bank) | Garbage input degrades to silence, never to amplified garbage | **Generalised (M6).** Finite checks at load and at every admission point; silence is the failure mode. |

## Decision

- **M1 (crystal blocks cast no shadow).** `MeshArena::push_range` now skips plain
  (`NO_TOKEN`) vertices entirely: detail bits 8–15 on those carry a *pattern* id
  (`PATTERN_CRYSTALS` = 10), not a grain, and 10 collided with `Grain::TreeBark`.
  Token/part vertices (leaf cards, tree bark, parts) keep the grain classification
  exactly as before. Gabbro/peridotite/porphyry (and tone-dependent marble/schist)
  now register as plain opaque meshes and cast plain shadows independent of colour.
- **M2 (oak/bast ring ~125× too long).** `data/sound/materials.ron` gains
  `loss: Some(0.02)` for `oak_green` (engineering.ron: green η ≈ 0.02, Wegst 2006)
  and `loss: Some(0.025)` for `spruce_bast` (its comment: c = 2.0e-4 at 20 Hz is
  η = c·ω ≈ 0.025) and `pine_bast`/`birch_bast`/`oak_bast` (same c, same shape).
  engineering.ron is untouched; spruce/pine/birch green already override 0.02.
- **M3 (loudness mixes units).** `Voice::level_pa` carries the eased continuous level
  through the spec's own peak law (`peak × level/asked`: N for rubs, N·s for creak
  slips, Pa for wind, all → Pa). Both `loudness()` and the `done()` threshold compare
  in pascals only. Measured: the settled crate rub (20 kg, 1.5 m/s) reads loudness
  0.260 Pa against its 0.231 Pa peak (was 14.74 Pa, 64×; the audit's hand scenario
  was ≈105×), and a 5 Pa hammer now steals a slot full of such scrapes.
- **M4 (culled sound ducks the mix).** The mixer's `top` raise moved below the
  admission/steal decision: only begun sounds (pushed or stealing) raise it, matching
  mixer.rs's documented "loudest sound begun". Measured: top 0.0908 Pa before and
  0.0907 Pa after a culled 2 Pa blow (was 1.99 Pa, a −27 dB needless duck).
- **M5 (tombstoned mesh panics / draws wrong tenant).** Three parts, all inside
  `creeer_render`: (a) `gather_mesh` returns at once for `count == 0`, so a removed
  mesh with pending instances draws nothing (was: panic at `ranges[0]`); (b)
  `add_levels` refuses more than 16 levels at registration with a named panic — the
  signature returns `MeshId` and is used by `creeer_client` (outside this whitelist),
  so the brief's panic-at-registration fallback applies; the bucket count is now one
  const (`mesh::MAX_LEVELS`) shared by arena and gather; (c) `Scene` batches are
  keyed by `MeshId` generation: adding a new generation drops the dead tenant's
  pending batch, the mesh pass skips generation-mismatched batches, and previews
  require a live matching generation. GPU test pins both the tombstone and the
  slot-reuse cases (zero draw calls, black centre pixel).
- **M6 (degenerate settings/specs poison the limiter).** Defence in depth, silence as
  the failure mode everywhere:
  - Load: `Hearing::validate` requires every settings-derived field finite and in a
    sane range (voices 1–128; floor/threshold 0–200 dB; headroom 0–120 dB; window
    0–240 dB; release finite, 0–3600 s; range finite, > 0), with named errors.
    NaN failed the old `<= 0.0` checks silently.
  - Mixer: direct `Settings` are sanitised per-field to the shipped hearing's values
    when non-finite/out of range; a non-finite `spec.peak` is culled unread; a
    non-finite `Listener` command is rejected whole; non-finite volumes ease to 0.
  - Limiter: `soft_clip(NaN/±∞) == 0.0` (was ±0.99999 via `f32::min` ignoring NaN),
    and non-finite samples never enter the delay/state.
  - Modes/bank: `Modes::push` requires finite freq/decay/amp with decay ≥ 0;
    `bar`/`ball`/`released`/`cantilever` return no modes for zero/non-finite mass
    (amp = ∞); `Bank::new` skips non-finite or negative-decay modes and bad rates.
  - Grains: exponent exactly 2 takes the mean's limit 1 + ln(cap) instead of
    dividing by zero; a non-finite exponent falls back to 1.5; a degenerate burst
    (non-finite rate/per-energy) is silent.
  - Space: `place` treats non-finite geometry as infinitely far and centred
    (finite gains, lowest air corner), never NaN.

## Measured and rejected

| Experiment | Result |
|---|---|
| Red tests on base `1cf36060` (commit `07a13d1d`) | M1: crystal range `cutout == true`. M2: oak loss 0.00016; test bar T60 ≈ 232 s at the solver's-c-as-η (audit's 52 Hz estimate: 262 s). M3: loudness 14.744 vs peak 0.231 Pa (64×); hammer culled. M4: culled blow raised top to 1.99 Pa. M5: panic `index out of bounds: the len is 0` at mesh_gather.rs:112; 17 levels accepted. M6: NaN release rendered peak 0.99999; `soft_clip(NaN)` = 0.99999; NaN-decay resonator output NaN; exponent-2 grains non-finite; NaN listener gains NaN. |
| After fixes (same tests) | M2: oak bar first mode 59.3 Hz, T60 = 1.85 s. M3: loudness 0.260 vs peak 0.231 Pa (1.1×); hammer stolen-in (`stolen == 1`). M4: top 0.0908 → 0.0907 Pa across the culled blow. M5: zero draw calls and black pixel after removal and after slot reuse; 17 levels refused at registration. M6: silence (< 1e-6 everywhere), finite top, `soft_clip` non-finite = 0. |
| Renumber `PATTERN_CRYSTALS` off 10 instead of kind-gating (M1) | **Rejected.** The pattern byte and grain byte are one packed field by design (surface.wgsl shares it); renumbering leaves the next collision latent and violates the brief's invariant that plain vertices are never cutout whatever their pattern. |
| `add_levels` returning `Result` (M5) | **Rejected.** Callers in `creeer_client` (outside the whitelist) consume `MeshId`; changing the signature would force client edits. Named panic at registration instead — never a late gather assert. |
| Measuring M3 loudness from bank reach only | **Rejected.** The steal test prices a continuous sound by what it *will* reach (its peak), not only what has rung so far; converting the eased level through the peak law keeps that semantics in pascals. |
| Sanitising NaN settings only at library load (M6) | **Rejected as the sole fix.** `Mixer::new` is also fed directly (tests, offline renders); the audit's failing test constructs `Settings` by hand. Both layers now guard. |
| Clamping `soft_clip(NaN)` to the knee/cap (M6) | **Rejected.** A non-finite sample is garbage, not a loud sample: silence is the failure mode (brief). |

## Residual / follow-ups

- Minors m1–m30 from the audit are untouched by the brief (separate follow-up slice).
  Two interact with this slice and are unchanged: m11 (`Change` never refreshes
  `spec.peak` — `level_pa` converts through the *current* excite's asked drive against
  the stale peak, so a 10× force change via `Change` still settles to the old peak in
  pascals rather than growing tenfold) and m20b (the steal *test* still attenuates a
  diffuse victim by its nominal distance while selection does not).
- The doc-comment compressions in mesh.rs/scene.rs/voice.rs are line-budget
  (`≤ 400`/file, both files were exactly 400) for the generation keying and guards;
  no behaviour changed there.
- No new per-frame/per-sample allocations: M5 is branches, M3/M4 are arithmetic
  moves, M6 checks are per-response/per-sample boolean tests on values already in
  registers. Targeted suites below stay green at the same counts plus the new tests.

## Validation

- Red-first commit `07a13d1d`: 8 new audio tests fail, 2 new render unit tests fail,
  GPU removed-mesh test panics at mesh_gather.rs:112 — all on base `1cf36060`.
- Targeted release suites after fixes: audio 38 → 47 passed, render lib 69 → 71,
  render GPU 13 → 14 (added: 9 audio incl. the hearing-validation test added with
  the fix, 2 mesh-unit, 1 GPU smoke). Art/ui untouched.
- `cargo xtask fast`: **all steps passed** (file length, banned words, fmt, clippy
  −D warnings, release workspace tests: 1606 passed, 0 failed).
