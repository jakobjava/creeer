# Audit — render, audio, UI, art (`creeer_render`, `creeer_audio`, `creeer_ui`, `creeer_art`)

Read-only bug hunt on base `42f80b47` (worktree `creeer-agents/audit-render-audio-ui`). This file is
the only tracked change. Reconciles `docs/audits/bug-hunt/render-core.md` (not overwritten) and audits
the remaining three crates, which that hunt did not cover. Laws referenced: 4 (seen = simulated,
seamless LOD), 8 (no hidden knowledge), 9 (core works; impacts look/sound like what they are),
10 (same action, same result, next frame), 11 (frame budget, worst case), 12 (one path, zero
`unsafe`, ≤400 lines/file).

Verification: every finding below was re-traced in code on this base (callers checked where the
effect crosses into `creeer_client`; the client itself was not re-audited, per brief). Existing
suites run green: `cargo test -p creeer_render -p creeer_audio -p creeer_ui -p creeer_art --release`
→ audio 37, art 38, render 69 + GPU-integration 13, ui 2; 159 passed, 0 failed (log in
`target/agent-tmp/tests-all.log`, not committed). No GPU captures, listening tests, or profiling
were run; magnitudes marked "computed" are arithmetic from the code's own constants.

Severity key: **blocker** = core loop broken/crash in shipped paths; **major** = routinely
player-visible wrongness, or a crash-class defect with a plausible trigger; **minor** = subtle,
rare, latent, or custom-data-only. No blockers were found: nothing in these four crates panics or
misdraws on the ordinary shipped paths traced.

---

## Major findings

### M1. Coarse-grained rock blocks cast no shadow — and identical neighbours disagree (prior finding 1, still present)

1. **Player sees:** dressed gabbro/peridotite/porphyry blocks and lumps cast no shadow on sunny
   ground; marble/schist blocks cast or not depending on an invisible per-thing tone hash.
2. **Root cause:** `crates/creeer_render/src/mesh.rs:229-240` (`push_range` reads detail bits 8–15
   as a grain for *every* mesh) × `crates/creeer_render/src/vertex.rs:65,80-81`
   (`TreeBark = 10`, a cutout grain) × `crates/creeer_render/src/parts.rs:76` (`CRYSTALS = 10`,
   `PATTERN_CRYSTALS` in `shaders/surface.wgsl:32`). Plain (`NO_TOKEN`) vertices carry a *pattern*
   id in that byte; part vertices carry a *grain* id. Shadow draws are partitioned by the misread
   flag (`renderer/mesh_pass.rs` cutout lists) and shaded by `fs_cutout`, whose discard
   (`shaders/foliage_cutout.wgsl:38-43`, `shadow.wgsl:54`) tests `fade = color.g` — for plain
   instances that is the rock's linear green (`creeer_client/src/part_view.rs`, named here only as
   the crossing caller), not a fade.
3. **Scenario:** every gabbro block (linear green 0.065–0.098 over tone 0.9–1.1,
   `data/geology/rocks.ron:35`), peridotite (:37) and porphyry copper ore (:54) falls in a discard
   band for *all* tones; ~half of marble instances (linear green 0.60 at tone 0.9, casting only
   when tone ≳0.99) and tone-dependent subsets of schist/gneiss cast nothing. Expected (LAWS 4):
   the drawn block casts its shadow, independent of colour. Actual: colour decides. Second order:
   when such a block does cast, `vs_cutout` (`shadow.wgsl:40`) skips the bevel, so the shadow is
   the sharp unit box, up to ~2.5 cm proud of the rounded drawn block.
4. **Severity/frequency:** major; every coarse-grained rock in sun. Confidence high (recomputed).
5. **Failing-first test:** `arena_classifies_crystal_pattern_as_plain_not_cutout` (mesh tests):
   register `parts::patterned_box(parts::CRYSTALS)`, assert `!ranges[first].cutout` (today true).
   GPU companion in `gpu_smoke` style: gabbro-coloured dressed block on lit ground darkens its
   shadow pixel.
6. **Impact:** frame/GPU negligible (partition change only); visual correctness only.

### M2. Oak and bast woods ring ~125× too long — solver `c` used as loss factor η (audio, shipped data)

1. **Player hears:** an oak log ringing like a tuning fork for minutes instead of a woody knock
   dying in ~2 s; the voice slot is also held the whole time (see m15).
2. **Root cause:** `crates/creeer_audio/src/library.rs:161`:
   `loss: entry.and_then(|e| e.loss).unwrap_or(s.damping)`. `oak_green` and
   `spruce_bast/pine_bast/birch_bast/oak_bast` have no row in `data/sound/materials.ron`, so they
   inherit the structure solver's stiffness-proportional `damping` — defined in
   `data/materials/engineering.ron:650-654` as `c = η/ω` calibrated at 20 Hz (oak_green
   `damping: 1.6e-4`, engineering.ron:865; bast `2.0e-4`, :478 with a comment flagging exactly
   this mistake: "0.03 here was a loss factor in c's place"). The audio code makes that flagged
   mistake: η_used = 1.6e-4 / 2e-4 instead of the intended η ≈ 0.020 / 0.025. Spruce/pine/birch
   green override η=0.02 in `materials.ron:29-35` and sound right.
3. **Scenario:** 3 m × 0.2 m oak log, f₁ ≈ 52 Hz (√(9e9/1000) = 3000, bar formula): decay
   π·f·η = 0.026/s at η=1.6e-4 → T60 = 6.908/(π·52·1.6e-4) ≈ **262 s**; intended η=0.02 →
   **2.1 s**. Expected ≈2 s; actual ≈262 s (125×).
4. **Severity/frequency:** major; every oak/bast impact. Confidence high (data comments state the
   intended η and calibration).
5. **Failing-first test:** library test: `library.base()` matter for `oak_green` has
   `acoustic.loss` in [0.015, 0.03]; and a mode-decay test: 3×0.2 m oak bar T60 ∈ [1, 4] s
   (today ≈262 s).
6. **Impact:** CPU: one voice + bank tick held ~4 minutes per hit; no allocation/GPU effect.

### M3. `Voice::loudness()` mixes units — rubs/creaks are judged ~100× too loud, so real impacts are culled (audio)

1. **Player hears:** a hammer blow silently culled while a quiet scrape keeps playing; scrapes
   also refuse to be stolen.
2. **Root cause:** `crates/creeer_audio/src/voice.rs:349-358`: for continuous excites,
   `loudness = level.max(spec.peak)`, where `level` eases to the rub *force in newtons*
   (`voice.rs:278`) or creak slip impulse, while `spec.peak` is pascals (`voice.rs:90-93` doc,
   `happenings.rs:210,229`). The steal test compares this at `mixer.rs:214`.
3. **Scenario:** 20 kg crate sliding at 1.5 m/s: force = 0.15·0.5·20·9.81 = **14.7 N**;
   `spec.peak` ≈ 0.542·14.7·0.01 + 0.062 ≈ **0.14 Pa**. `loudness()` returns ≈14.9 — ~105× its
   Pa peak. Slots full of such scrapes (≈0.14 Pa at 1 m each) cull a 5 Pa hammer blow at the ears
   (`14.9 ≥ 5`), i.e. a sound ~36× louder than the scrape it would replace. The same mix in
   `done()` (`voice.rs:375`, `level < 1e-3·peak`) retimes continuous endings arbitrarily.
4. **Severity/frequency:** major when rubs fill slots (any sliding/rolling scene); confidence
   high on the unit mismatch, medium on frequency.
5. **Failing-first test:** `rub_loudness_is_in_pascals`: build the crate-rub spec above, assert
   `voice.loudness() ≤ 2 × spec.peak` once `level` settles (today ≈105×); mixer test: hammer
   5 Pa is started, not culled, with slots full of such rubs.
6. **Impact:** CPU negligible; audibility of impacts (LAWS 9) is the loss.

### M4. The mixer's window `top` is raised for sounds that are then rejected — a never-played sound ducks the mix for seconds (audio)

1. **Player hears:** everything suddenly ducks ~35 dB for ~2 s because of a sound that never played.
2. **Root cause:** `crates/creeer_audio/src/mixer.rs:187` (`self.top = self.top.max(loudness)`)
   runs *before* the capacity/steal decision (:201-220) and before the `voices == 0` early return,
   contradicting the documented intent at `mixer.rs:48-49` ("its top rides on the loudest sound
   **begun**"). Also raises `top` when the entry is then discarded by the steal test.
3. **Scenario:** quiet scene, `top = floor = 0.0894 Pa` (70 dB floor, shipped `hearing.ron`),
   scale ≈5.6. A 5 Pa blow arrives while slots are held by M3's misjudged scrapes: the blow is
   culled, but `top` jumps 0.0894→5 and scale falls 5.6→0.10 (**−35 dB**) until the 2 s release
   decays it. Expected: a culled sound has no mix effect. Actual: −35 dB duck, and the blow is
   missing. Compounds with M3.
4. **Severity/frequency:** major (audible, seconds-long, on busy scenes); confidence high.
5. **Failing-first test:** `culled_sound_does_not_raise_top`: fill mixer with quiet long voices,
   play a loud spec that must be culled, render a block, assert `top` unchanged (today raised to
   the culled loudness).
6. **Impact:** CPU negligible; mix audibility only.

### M5. Rendering a tombstoned mesh panics (or draws the wrong mesh) instead of not drawing it (render, latent)

1. **Player sees:** a crash (`index out of bounds: the len is 0`) — or, after slot reuse, the
   wrong mesh drawn — the first time any caller adds instances for a mesh after
   `MeshArena::remove`, whose documented contract is "ranges stop drawing at once"
   (`crates/creeer_render/src/mesh.rs:301`).
2. **Root cause:** `renderer/mesh_pass.rs:226-229` calls `gather_mesh` for every slot present in
   `Scene` with no `count == 0` guard; `renderer/mesh_gather.rs:104-112` slices
   `ranges[first..first+0]` then indexes `ranges[0]` per instance (line 107's `ranges[0]` is
   guarded by `count == 1`, so an *empty* batch survives — the panic needs a non-empty batch).
   `tombstone` sets `count = 0` (`mesh.rs:329`). Related: `Scene::add` keys batches by slot only
   (`scene.rs:218`), generation ignored, so a stale id added after slot reuse draws the new
   tenant's mesh; and `add_levels` accepts >16 levels (`mesh.rs:215`) but `gather_mesh` asserts
   ≤16 (`mesh_gather.rs:104`) — a late panic instead of a registration error.
3. **Scenario:** `id = arena.add(cube)` → `scene.add(id, inst)` → `arena.remove(id)` →
   `renderer.capture(frame)`. Expected: nothing drawn. Actual: panic at `mesh_gather.rs:112`.
   **Reachability on this base:** traced and *not* triggered by shipped callers — the client
   clears the `Scene` each frame (`app/planet.rs:178`, `demo.rs:108`), frees dead solids during
   emit without re-adding them (`creeer_client/src/solid_view.rs:99,148`, crossing caller named
   per brief), and usually reuses the slot. The hazard is one caller-pattern away (e.g. removal
   between build and render, or previews keyed by a removed id).
4. **Severity/frequency:** major class (crash), latent frequency (no shipped trigger traced);
   confidence high on mechanism.
5. **Failing-first test:** `removed_mesh_with_instances_draws_nothing`: add cube, scene.add,
   arena.remove, prepare/capture — assert no panic and zero draws for that slot (today panics).
   Companion: `add_levels` with 17 levels errors at registration.
6. **Impact:** none until triggered; then a hard crash (LAWS 9/11 worst case).

### M6. Degenerate audio settings/specs poison the limiter into a permanent full-scale DC scream (audio, conditional)

1. **Player hears:** a constant ±0.99999 DC buzz for the rest of the session, with no sound playing.
2. **Root cause:** validation gaps let NaN/∞ into mixer state that can never recover:
   `library.rs:194` checks `release <= 0.0` (NaN passes); `floor/headroom/window/threshold` are
   unchecked (:279-283). `mixer.rs:265-269`: `fall = exp(-n/(rate·release))` (NaN if release is
   NaN), `full = 1/(top·headroom)` (∞ if `top` underflows to 0, e.g. floor −1000 dB), then
   `scale += 0.0005·(full − scale)` → `inf − inf = NaN`, and `heard` (`clamp(NaN) = NaN`) keeps
   `top/scale` NaN forever. `limiter.rs:62-69`: `soft_clip(NaN)` → `bent = NaN`,
   `f32::min(NaN, 0.99999)` returns 0.99999 (std `min` ignores NaN), `copysign` keeps the
   magnitude → **0.99999 DC**. Same class: `Mode { decay: NaN }` manual specs
   (`resonator.rs:23` `amp <= 0.0` is false for NaN; `voice.rs:365` `quiet` stays false →
   immortal voice), `Excite::Grains { exponent: 2.0 }` (`voice.rs:158` divides by `2 − t` → NaN
   grains forever), zero-mass struck bodies giving `amp = ∞` (`modes.rs:249` `/mass`, `push`
   rejects only NaN/≤0), `Listener { right: NaN }` (`space.rs:56-62` → all gains NaN).
3. **Scenario:** custom pack with `floor: -1000` or `release: NaN`: first silent block sets
   `top = NaN`; every later sample, even silence (`0·NaN`), emerges as 0.99999 DC after the
   limiter delay, permanently. Expected: rejection at load or silence. Actual: startup scream.
4. **Severity/frequency:** major impact, conditional trigger (shipped data is finite and sane —
   `library_tests` pass; needs custom packs or garbage sim/manual specs). Confidence high on
   mechanism (IEEE semantics).
5. **Failing-first test:** `nan_release_is_rejected_or_silent`: `Settings { release: f32::NAN, .. }`
   → render silence; assert all |out| < 1e-6 (today 0.99999). Companion: `soft_clip(f32::NAN) == 0.0`
   or a stated finite value, never ±0.99999.
6. **Impact:** audio thread keeps mixing garbage at full CPU; hearing safety/annoyance harm.

---

## Minor findings

### m1. LOD cull bound uses only the coarsest level's radius (prior finding 2, still present)

1. **Sees:** a foliage/sack tip pops at the exact frustum/cascade edge (≤~2% of instance scale).
2. **Root cause:** `renderer/mesh_gather.rs:112`: `bound = ranges[0].bounding_radius · max scale`,
   used for frustum (:114) and cascade (:137) tests. Finer levels can exceed it: foliage tier
   0.6905 at 32 segments vs registered first level 0.6774 at 6; sack 0.6547 vs 0.6458 (recomputed
   from the builders, per prior audit).
3. **Scenario:** instance centre outside the frustum by more than the coarse bound, finer-level
   tip inside → culled whole → pop at the screen edge; same via cascades for shadow casters.
4. **Severity:** minor, rare; confidence high on the bound arithmetic.
5. **Test:** `lod_cull_bound_covers_every_level`: bound ≥ max `bounding_radius` over the mesh's
   ranges (today 0.6774 < 0.6905 for foliage tiers).
6. **Impact:** negligible GPU; correctness only (LAWS 4 seamlessness).

### m2. Terrain pattern ignores the LOD morph displacement (prior finding 3, still present)

1. **Sees:** ground layer pattern/mottling offset from the drawn surface inside the morph band;
   CPU-placed cover can sit on a differently-patterned patch than drawn.
2. **Root cause:** `shaders/terrain.wgsl:65` includes `v.normal·(v.morph·m)` in `world` but
   `:70` computes `local = v.position + pattern` without it; `local` is the sole pattern input
   (`:90-91`). Pattern is defined body-fixed (`terrain.rs:136-149`).
3. **Scenario:** in the 4.25–5× chunk-size morph band every pattern feature is offset by the
   morph vector (along the normal, up to the fine–coarse distance) for the whole band, and fully
   beyond it. Existing geomorph test uses `morph = 0.0`.
4. **Severity:** minor, subtle/continuous; confidence high.
5. **Test:** `terrain_pattern_follows_morph` (`gpu_terrain` style): chunk with nonzero `morph`,
   `m = 1` at a vertex; drawn colour equals `ground_at` at the *morphed* point.
6. **Impact:** none measurable; visual mismatch vs CPU placement (LAWS 4).

### m3. Shadow light basis flips discontinuously at |sun.y| ≥ 0.99 (prior finding 4, still present)

1. **Sees:** a one-frame, sub-texel shadow stepping/flicker when the sun crosses ≈81.9° elevation.
2. **Root cause:** `shadow.rs:81-85`: reference axis switches Y→X at `|to_sun.y| ≥ 0.99`;
   `right/up` jump (dot ≈0 or −1 across the switch), restarting the snapped texel grid
   (`shadow.rs:141-147`) and caster tests on a rotated frame.
3. **Scenario:** tropical noon near zenith, or dragging the sandbox sun-elevation slider through
   81.9° (reachable to 90°). Expected: basis continuous in `to_sun`. Actual: 180° frame rotation
   in one frame for suns in the XZ plane.
4. **Severity:** minor, rarest; confidence high.
5. **Test:** `light_basis_is_continuous_through_the_zenith`: sweep elevation through 81.9° in
   small steps, assert `right · right_prev > 0.9` throughout (today ≈0/−1 at the switch).
6. **Impact:** one-frame shadow recompute churn; no steady-state cost.

### m4. Terrain shadow-cast gate uses Euclidean distance and can skip chunks `may_cast_into` accepts (render)

1. **Sees:** a terrain chunk just outside a frustum corner casts no shadow into the far cascade
   (missing shadow at frame edges).
2. **Root cause:** `renderer/terrain_pass.rs:312-313`: gate `‖center‖ − radius < far` before the
   per-cascade `Cascade::may_cast_into` (`shadow.rs:187-196`) that mesh casters use directly
   (`mesh_gather.rs:137`).
3. **Scenario (computed):** shadow distance 250 m, fov 70°, aspect 16:9 → far-cascade sphere
   centre 250 m ahead, radius 357 m. Chunk centre at forward 250 m, lateral 357 m, radius 10 m:
   Euclidean `435.8 − 10 = 425.8 ≥ 250` → gate skips all cascades, while `may_cast_into` is true
   for cascade 3 (offset 357 ≤ reach 367). Expected: cast. Actual: no shadow from that chunk.
4. **Severity:** minor; confidence medium (skip certain; visibility needs favourable sun/layout).
5. **Test:** `terrain_gate_matches_may_cast_into`: construct the above geometry, assert the chunk
   is in the far cascade's caster list.
6. **Impact:** removing the gate costs a few extra cascade tests/frame; negligible.

### m5. Tapered-part normals use `scale.x` slope for both side axes; local normal ignores taper (render)

1. **Sees:** lighting terminator on ±Z sides of an anisotropically scaled tapered part wrong by
   tens of degrees (geometry right, shading wrong).
2. **Root cause:** `shaders/parts.wgsl:199-202`: `slope = 0.5·scale.x·(1−taper)/max(scale.y,1e-6)`
   applied to both `n.x` and `n.z` lean; `shaders/mesh.wgsl:125`: `local_normal =
   normalize(v.normal / i.scale)` untapered while world normal at :107 is tapered.
3. **Scenario:** `scale = (0.1, 1.0, 1.0)`, `taper = 0`, +Z vertex: expected Z slope
   `0.5·scale.z/scale.y = 0.5` → 26.6° tilt; actual slope `0.05` → 2.9°. (X faces correct.)
   Current client rods use `scale.x == scale.z`, so latent for elliptical tapered parts via the
   public `Material::part` API.
4. **Severity:** minor/latent; confidence high mathematically.
5. **Test:** shader-mirror unit test: `tapered((0,0,1), (0.1,1,1), 0)` direction within 1° of
   `(0, 0.5, 1)` normalized (today ≈2.9° tilt).
6. **Impact:** none (same instruction count).

### m6. Heatmap legend (CPU) and part colouring (GPU) diverge for reversed/degenerate ranges (render)

1. **Sees:** in debug overlays, legend colour ≠ part colour for the same value.
2. **Root cause:** `heatmap.rs:53-59` uses the signed span (`span.abs() < EPSILON → 0.5`, else
   signed division) vs `shaders/heatmap.wgsl:33-34`: `span = max(max−min, 1e-6)`. The files claim
   to match each other.
3. **Scenario:** `min=100, max=0`, value 25: CPU t=0.75; GPU span=1e-6 → t=0. Degenerate
   `min=max=100`: CPU 0.5 for everything; GPU maps 101→1, 99→0.
4. **Severity:** minor (client auto-ranges are `min < max` in practice); confidence high.
5. **Test:** `heatmap_cpu_gpu_agree_on_reversed_range`: for ranges (100,0) and (100,100) assert
   `normalize(v)` bands equal the WGSL formula's (today differ by 0.75 / 0.5).
6. **Impact:** none; debug-view correctness only (creative/test paths, LAWS 8 compliant).

### m7. Terrain cap ranges are stored and replayed unclamped (render)

1. **Sees:** a wgpu validation error (panic/device-lost) instead of a clamped draw, if a chunk
   ever carries out-of-range caps.
2. **Root cause:** `renderer/terrain_pass.rs:220` clamps `surface` to the index count, but `:227`
   stores `caps: mesh.caps` raw; issue at `:346-349` checks only `end > start` before
   `draw_indexed(start..end, …)`.
3. **Scenario:** `caps: [(6, 9999)]` on a 12-index chunk → draw of 9993 indices from a
   12-index buffer.
4. **Severity:** minor; confidence high code-wise. Requires malformed chunk data (in-tree
   generator emits valid caps).
5. **Test:** `caps_clamped_to_index_buffer`: register chunk with oversized cap, prepare shadow
   pass, assert recorded range end ≤ indices.len().
6. **Impact:** none in valid data; robustness only.

### m8. Degenerate numeric boundaries produce NaN/hang/black instead of the fallback used elsewhere (render, latent group)

1. **Sees (if reached):** skin vertex sliding with wrong bones; a hang; a black screen; NaN sky
   looking exactly at the sun with `mie_g = 1`; AO NaN with radius 0.
2. **Root cause:** (a) `skin.rs:106-116`: `pack_weights([0;4])` → scaled zeros, then the
   remainder loop adds 1 to each of the 4 entries → `[1,1,1,1]`; `skin.wgsl` normalisation then
   blends four bones equally instead of falling back to rest (upstream `model_check` requires
   sum-to-one, so needs an unvalidated `Model`). (b) `primitives.rs:101-109`: `rim_segments(0)`:
   `sagitta(0) = 1 − cos(∞) = NaN`, `allowed = NaN`, `(1..).find(… ≤ NaN)` never succeeds →
   ~2³² iterations then `expect` panic. Internal callers pass ≥6. (c) `camera.rs:50-52`:
   `level_to(DVec3::ZERO)` normalises zero → NaN frame → whole view-projection NaN (contrast
   `atmosphere/sky.rs:41-45`, which guards). (d) `atmosphere/mod.rs:161-165` (+ WGSL mirror):
   `mie_phase(1.0, 1.0)` is 0/0 = NaN; documented range is "→1", shipped 0.76. (e)
   `renderer/ao_pass.rs:197-206` `set_ao` never validates radius; 0 reaches
   `ao_depth.wgsl` as `−1/0`, `0/0`.
3. **Scenario:** each sub-case above with the named degenerate input; expected: the same
   graceful fallback the neighbouring code already uses (identity blend `skin.rs:50-52`, zero-
   distance guard in sky). Actual: NaN/hang as above.
4. **Severity:** minor (latent; none reachable via shipped packs/callers traced); confidence
   medium-high per sub-case.
5. **Tests:** `pack_weights_zero_is_zero` (`[0;4] → [0;4]`); `rim_segments_zero_returns_zero`;
   `level_to_zero_keeps_frame`; `mie_phase_at_g1_is_finite`; `ao_radius_zero_behaves_off`. Each
   asserts finiteness/no-panic on the degenerate input.
6. **Impact:** none at shipped values; robustness only.

### m9. Per-frame CPU allocations whose capacities are dropped every frame (render, perf)

1. **Sees:** allocator churn/jitter under LAWS 11 worst-case budgeting; no leak (all bounded by
   scene size, freed within the frame).
2. **Root cause:** `renderer/mesh_pass.rs:218` (`pass_draws` rebuilt per `prepare`),
   `renderer/skin_pass.rs:227,245-249` (bones/jobs/instances + per-character `casts` vec per
   frame), `renderer/terrain_pass.rs:280,286-287` (`origins` + four `per_cascade` vecs, then
   copied), `renderer/palette.rs:261-270` (per-character `Vec<TokenRaw>` per frame),
   `renderer/encode.rs:192` (commands vec per frame). Contrast the retained-scratch pattern used
   elsewhere (`MeshPass::scratch`, `PreviewPass::scratch`). Bench path:
   `renderer/mod.rs:342-358` `render_offscreen` creates a fresh output texture+view per call.
3. **Scenario (computed):** 2,000 terrain chunks → ~96 KB `origins` + ~480 KB cascade copies
   allocated/freed per frame; 100 characters → 100 `casts` + 100 palette vecs per frame.
4. **Severity:** minor (unprofiled magnitude); confidence high that capacities are dropped.
5. **Test:** allocation-counting test is disproportionate; fix-branch evidence: reuse scratch
   fields like `MeshPass::scratch` and show identical `RenderStats`/draws in existing tests,
   plus a bench delta on `fell`.
6. **Impact:** frame-time jitter risk at large scenes (LAWS 11 worst case); memory churn only.

### m10. Audio device queue overflow drops commands irrecoverably — including `Stop` (audio)

1. **Hears:** a scrape/wind/creak that never stops, or stale pan/volume, after a busy frame.
2. **Root cause:** `output.rs:15,219-222`: fixed 512-command queue; overflow is counted in the
   public `Audio.lost` field and dropped — no retry, no priority for `Stop`/`Change`/`Listener`.
3. **Scenario:** a collapse queues 600 `Play`s inside one callback interval (~5–21 ms at 48 kHz);
   commands 513–600 vanish. If a dropped command is `Stop(key)`, that continuous voice loops
   forever (and per M3 resists stealing).
4. **Severity:** minor-medium; confidence high on mechanism, medium on trigger frequency
   (caller burstiness, outside this crate).
5. **Test:** `queue_overflow_keeps_stop`: queue >512 plays then a `Stop` for a playing
   continuous voice in one interval; assert the voice stops (today it can be dropped).
6. **Impact:** stuck voice occupies a slot indefinitely; CPU trivial.

### m11. Continuous-sound lifecycle holes: `Change` never updates peak/top; a culled continuous sound can never start; kind-changing re-`Play` is silently ignored (audio)

1. **Hears:** a crescendoing rub/wind that overshoots into the limiter; wind that never begins
   after starting during an explosion; the wrong sound kind continuing after a key is reused.
2. **Root cause:** `mixer.rs:134-139,167-175` — keyed `Play`/`Change` updates only
   `spec.excite`/`spec.at` (`voice.rs:233-234`); `spec.peak`, mixer `top` and wind filter-RMS
   normalisation (`voice.rs:223-235`, see m13) never refresh. `mixer.rs:131-148` — `Change` for
   an unkeyed (culled) key is a no-op. `voice.rs:223-236` — discriminant mismatch (e.g.
   Rub→Wind under one key) silently keeps the old sound, position included; same-kind re-`Play`
   keeps the first body's modes/click/peak/bus/seed.
3. **Scenario:** rub re-driven at 10× force: level eases ×10 but `peak/top` stay at first-Play
   values, so scale never falls 10×. Wind first played during a blast (loudness·window < top →
   culled), later `Change(Wind{20 m/s})` after `top` decays: still nothing, forever (only a
   fresh `Audio::play` retries).
4. **Severity:** minor-medium; confidence high on behaviour, medium on caller patterns.
5. **Tests:** `change_updates_peak_and_top` (10× force via `Change` → scale falls ~10× band);
   `culled_continuous_starts_on_later_change`; `kind_change_replaces_voice`. All fail today by
   construction above.
6. **Impact:** slot/loudness misjudgement; no resource growth.

### m12. Whoosh peak overstates the actual sound ~60–100× (audio, estimate)

1. **Hears:** a barely audible swing whoosh that simultaneously ducks the whole mix.
2. **Root cause:** `happenings.rs:265-288` sets `spec.peak = click.reach()·drag` — a *step*
   response through contact LP + radiation HP — while the actual drive (`voice.rs:325-330`) is
   noise low-passed at the shedding corner (e.g. 40 Hz at 20 m/s, 0.1 m head), far below the
   dipole HP corner (~546 Hz); HP2 RMS gain over 0–40 Hz ≈ 0.0024.
3. **Scenario (computed):** 0.1 m head at 20 m/s: drag 2.45 N, claimed peak 7.35 Pa at 1 m,
   actual RMS ≈ 0.12 Pa (60×; 107× at 5 m/s). Mixer sets `top = 7.35` → scale 0.068 → heard
   RMS ≈ 0.008 FS (−42 dBFS), plus a 2 s duck of unrelated sounds. Existing test
   (`voice_tests.rs:292-334`) asserts only nonzero-and-ends.
4. **Severity:** minor; confidence medium (spectral estimate; corner/step mismatch is code-evident).
5. **Test:** offline render of a 20 m/s whoosh: RMS within [0.3, 3]× of `spec.peak` (today ~1/60).
6. **Impact:** mix ducking only; negligible CPU.

### m13. Wind retune keeps stale RMS normalisation — level jumps ±7 dB on speed change (audio)

1. **Hears:** after a weather change, wind suddenly ~2.2× too loud or ~0.45× too quiet.
2. **Root cause:** `voice.rs:223-235`: Rub retune updates `self.noisy = unit_noise(corner, rate)`;
   Wind retunes the filter (200 + 40·speed Hz) but not `noisy` (and not `spec.peak`, m11).
3. **Scenario (computed):** speed 0→20 m/s: corner 200→1000 Hz, correct `unit_noise` 18.0→8.05,
   stale 18.0 retained → actual RMS 2.24× (+7.0 dB) intended; reverse 0.45×.
4. **Severity:** minor; confidence high.
5. **Test:** `wind_change_keeps_rms`: render wind at speed 0, `Change` to 20 m/s, compare RMS
   band to `spec.peak` (today off by ~2.2×).
6. **Impact:** loudness only.

### m14. Wind gusts are crushed by ~10⁵ — steady hiss instead of gusting (audio)

1. **Hears:** flat steady wind; the documented "soft, gusting rush" never occurs.
2. **Root cause:** `voice.rs:215,338-345`: gust one-pole coefficient at 0.08 Hz,
   `k = 1 − exp(−2π·0.08/48000) = 1.05e-5`, driven by `12·signed()` (σ_in ≈ 6.93). Output
   σ = σ_in·√(k/(2−k)) ≈ **0.0159**; gust depth `0.3·g` ≈ ±0.48% (1σ), cubed ≈ ±1.4% power.
   The ±2.5 clamp and cubing are dead code in practice.
3. **Scenario:** any wind voice, any duration: expected σ_gust ≈ 1 (±30% gusts); actual 0.016.
4. **Severity:** minor; confidence high (arithmetic above).
5. **Test:** `wind_gusts_vary`: 10 s offline wind render, slow-envelope (0.1 Hz LP) σ/mean ∈
   [0.15, 0.6] (today ≈0.005).
6. **Impact:** none.

### m15. HDR window makes sustained-sound loudness non-monotonic in impact and history-dependent (audio; documented intent vs LAWS 9/10)

1. **Hears:** the same tap just after a blast is far quieter than in silence; isolated sustained
   hits of very different violence can peak alike.
2. **Root cause:** `mixer.rs:229-233,265-269` with shipped `hearing.ron` (floor 70 dB → 0.0894 Pa,
   headroom 6 dB → 1.995, release 2 s): `top` jumps instantly to each begun sound's loudness and
   `scale` settles to `1/(top·headroom)` at 0.0005/sample.
3. **Scenario (computed, sustained sounds):** fresh scene (scale 5.6): a 0.0894 Pa ring → 0.50 FS.
   A 10 Pa ring: top=10, scale=0.0501 → also 0.50 FS (40 dB more impact, same heard peak). The
   0.0894 Pa tap 1 s after the 10 Pa ring: top ≈ 6.1, scale ≈ 0.082 → 0.0074 FS, 68× (−37 dB)
   quieter than in silence. Caveat: sub-50 ms transients hear the *old* scale while it settles,
   so short clicks stay roughly monotonic; the non-monotonicity is in the sustained body.
   This is the documented Frostbite-style intent (`mixer.rs:48-52`) — flagged because LAWS 9
   ("doesn't sound like what it is") and LAWS 10 ("same action… same result") read against it.
   Maintainer decision, not an uncontested defect.
4. **Severity:** minor pending that decision; confidence high on mechanism.
5. **Test:** `same_hit_same_level_after_quiet_gap` — only if maintainers rule against HDR:
   identical blows separated by >release ring within ±3 dB (today both normalize to ~0.5 FS
   regardless of a 40 dB impact difference).
6. **Impact:** none resource-wise.

### m16. Limiter look-ahead closes only 99.75% of the gap — loud peaks saturate to ~0.99999 instead of the 0.9 knee (audio)

1. **Hears:** a harsh near-full-scale tick on the loudest combined hits instead of a controlled
   0.9-knee peak. (No digital clipping >1.0 ever: `soft_clip` caps at 0.99999.)
2. **Root cause:** `limiter.rs:35,42-57`: attack `1 − exp(−6/64)` per sample over the 64-sample
   look-ahead leaves residual `(1−attack)^64 = e^-6 ≈ 0.00248` of the gain gap.
3. **Scenario (computed):** mixer peak P=100 (40 dBFS, reachable with coherently summing voices
   against a scale set by one loudest sound, or via M3/M12 underestimates): delayed pre-clip
   ≈ 100·(0.009 + 0.00248·0.991) ≈ 1.146 → soft-clipped 0.9985. P=1000 → 0.99999.
4. **Severity:** minor; confidence high arithmetic, medium audibility in normal mixes.
5. **Test:** `limiter_holds_knee_on_huge_peak`: impulse of 100 FS through `Limiter` at 48 kHz;
   assert output peak ≤ 0.95 (today ≈0.9985).
6. **Impact:** none.

### m17. Degenerate rates/counts panic; per-sample constants and the load meter assume 48 kHz (audio, conditional)

1. **Sees/hears:** a panic in `Biquad::lowpass` (audio thread) on `rate < 2.22` Hz/NaN; on
   8 kHz devices fades run 6× long in seconds; `load()` misstates CPU by up to 2×.
2. **Root cause:** `filters.rs:15-17`: `clamp(1.0, 0.45·rate)` panics when min > max or bounds
   NaN (std-documented); `mixer.rs:111` `Vec::with_capacity(voices)` aborts on absurd counts;
   `voice.rs:278,285,340` + `mixer.rs:262,268` ease per-sample (0.002/0.0005) not per-second;
   `output.rs:261-266` divides by hard-coded 48 kHz `RATE`.
3. **Scenario:** `Mixer::new(0.0, …)` survives until first `Play`, then panics in the filter
   corner clamp. At 8 kHz the wind stop-fade takes 1.73 s to −60 dB vs 0.29 s at 48 kHz;
   `load()` overstates by 48000/44100 (+9%) at 44.1 kHz, understates 2× at 96 kHz.
4. **Severity:** minor (shipped rates 44.1–96 kHz, voices ≤128 checked, are safe); confidence high.
5. **Tests:** `zero_rate_play_is_silent_not_panic`; `wind_fade_time_independent_of_rate` (±20%
   across 8/48 kHz); `load_uses_device_rate`.
6. **Impact:** panic = dead audio thread; meter error only otherwise.

### m18. Device sample-rate change discards the whole mixer and allocates on the audio thread (audio)

1. **Hears:** all continuous sounds cut mid-flight, panning snapping to origin, master volume
   jumping to 1.0, until the caller re-sends listener/volumes.
2. **Root cause:** `output.rs:83-93`: on rate mismatch, `self.mixer = Mixer::new(rate, settings)`
   — voices, listener, volumes and stats all reset; a `Vec` allocates in the callback,
   contradicting `mixer.rs:5` ("It never allocates once made"). Startup case is benign (recreation
   precedes queue drain).
3. **Scenario:** device switches 48→44.1 kHz mid-session while wind plays at master 0.3 with the
   listener moved: wind/rub keys vanish (cf. m11 — later `Change`s no-op), volumes reset to 1/1/1.
4. **Severity:** minor (uncommon trigger); confidence high on behaviour.
5. **Test:** `rate_change_preserves_voices_volumes_listener` (today all reset).
6. **Impact:** one allocation + voice restart on a rare event; audio-thread hitch risk.

### m19. Very-low-loss modes hold slots for minutes; below decay ≈0.0014/s the f32 pole is exactly 1.0 and the voice never ends (audio)

1. **Hears:** faint rings occupying slots long after useful; in the limit an eternal sine at
   original amplitude.
2. **Root cause:** `resonator.rs:26` `r = exp(−decay/rate)`; `voice.rs:365` `done()` needs
   `reach < 1e-4·peak`. At 48 kHz, decay ≤ ~0.0014/s rounds `r` to 1.0f32 (verified: decay=0.001
   → r64=0.999999979 → f32 1.0), so the pole never decays. Shipped steel (η=3e-4, f₁≈133 Hz) is
   physically ~55 s T60 — true, but 32 such blows fill the mixer for a minute (stealing mitigates).
3. **Scenario:** custom loss 1e-5 at 20 Hz → decay 6.3e-4/s passes `library.rs:215` (`loss > 0`)
   and never ends. All shipped effective losses keep decay ≥ 0.010/s (safe), except M2's oak
   (~309 s to −80 dB), which is the same slot-holding symptom via wrong data.
4. **Severity:** minor (custom data); confidence high arithmetic.
5. **Test:** `tiny_decay_still_ends`: mode decay 6e-4/s at 48 kHz ends within 600 s (today never).
6. **Impact:** slot occupancy/CPU per stuck voice; unbounded count capped by `voices`.

### m20. Rub peak ignores speed; diffuse steal test uses a different distance than victim selection (audio)

1. **Hears:** a stationary crate credited with phantom loudness and a slot; wind cut by a quieter thud.
2. **Root cause:** (a) `happenings.rs:205-231`: modes-path `peak` is speed-independent (only the
   click term scales with speed) while actual modal excitation collapses as the noise corner
   `speed/wavelength` falls to its 30 Hz floor — a stationary 20 kg crate gets `spec.peak` ≈
   0.08 Pa and (via M3) loudness ≈ force, occupying a slot inaudibly. (b) `mixer.rs:205-214`:
   victim *selection* treats diffuse voices as distance-independent, but the accept test
   `heard(loudness, d)` attenuates the chosen diffuse victim by distance to its nominal position.
3. **Scenario (b):** wind 0.1 Pa diffuse, listener 100 m from origin, others 0.2 Pa at 1 m,
   newcomer 0.05 Pa at ears: selection picks wind (0.1 < 0.2), test `heard(0.1,100)=0.001 ≥ 0.05`
   false → wind stolen by a sound half its loudness, key gone (m11).
4. **Severity:** minor; confidence high on code, medium on (a)'s caller never rubbing at ~0 speed.
5. **Tests:** `rub_at_rest_is_quiet` (peak → ~0 as speed → 0); `diffuse_steal_uses_one_distance`.
6. **Impact:** slot misjudgement only.

### m21. Modes above 0.45×rate are dropped from the bank but still counted in `spec.peak` (audio, low-rate devices)

1. **Hears:** on an 8 kHz device, bright pings collapse to their click while the mixer ducks other
   sounds for inaudible HF energy.
2. **Root cause:** `resonator.rs:23` skips `freq ≥ 0.45·rate`; `modes.peak()`/`spec.peak` still
   include those modes. (At 48 kHz the 21.6 kHz cut exceeds the 20 kHz mode cap — no effect.)
   Travel wait (`space.rs:71-75`) also saturates: `travel(1e6 m, 48 kHz)` ≈ 48.6 min of silent
   slot occupancy, frozen at `Play` time (steal-rescue usually applies).
4. **Severity:** minor, low likelihood; confidence high mechanism.
5. **Test:** `peak_counts_only_audible_modes_at_rate` at 8 kHz.
6. **Impact:** slot occupancy only.

### m22. Non-finite vertex data passes the art validator invisibly (art, crafted/mod `.glb` only)

1. **Sees:** a NaN-position triangle vanishes / clips undefined; NaN weights collapse skinning;
   `tone = NaN` packs to darkest (0) downstream.
2. **Root cause:** `model.rs:266-302` copies positions/masks/weights raw with no finiteness or
   mask-range check; `model_check.rs:52,63,71,118` — every test (`abs > tol`, `< SMALLEST_AREA`,
   `w < 0`) is false for NaN, so NaN evades all of them. Bounds min/max also ignores NaN.
3. **Scenario:** one vertex `(NaN, 0, 0)` in a hand-made glb: `check()` returns `[]`, NaN uploads
   to GPU. Weights `[NaN,0,0,0]` pass (downstream byte total NaN → all-zero weights → collapse).
   `tone = 1.7`, `occlusion = −3.0` also pass, clamped only later by the renderer's quantiser.
4. **Severity:** minor (base pipeline emits finite values; Blender won't emit NaN); confidence high.
5. **Test:** `validator_rejects_nan_vertex`: model with one NaN position → `check()` non-empty
   (today empty); same for NaN weights and out-of-range masks.
6. **Impact:** startup/xtask only; GPU undefined-behaviour surface on corrupt packs.

### m23. Decorative limits incomplete: unbounded `per_m2`, uncapped tuft width (art validator; client loop)

1. **Sees:** a cell whose generation effectively never finishes (CPU pegged); or 60 m-wide grass
   carpets hiding loot.
2. **Root cause:** `ground.rs:171-173` checks only `per_m2.is_finite() && ≥ 0` (no upper bound);
   `:166` caps size only for pebbles, tuft width uncapped (height capped 0.35 m at :161).
   Downstream `creeer_client/src/ground_cover_cell.rs:76-88` (crossing caller) loops
   `for _ in 0..n` with `n = per_m2 · area`, `as usize` saturating at `usize::MAX`.
3. **Scenario:** `per_m2: 1e9` passes validation; a 4 m cell computes 1.6e10 iterations. Base
   values are 8/5/3; tuft widths ≤ 0.14 m.
4. **Severity:** minor/medium for mod data (hang), low for base; confidence high.
5. **Test:** `decoratives_reject_unbounded_density_and_width`: `Ground::problems` flags
   `per_m2 = 1e9` and tuft width max 60 m (today clean).
6. **Impact:** startup/cell-gen CPU hang on crafted data; otherwise none.

### m24. `worlds()` has no visited guard — cyclic glTF node graphs loop forever at pack load (art, crafted file)

1. **Sees:** a freeze at 100% CPU when loading a crafted `.glb`.
2. **Root cause:** `model_skin.rs:98-106`: stack DFS pushes children with no `contains_key`
   guard; `Model::read` calls it unconditionally (`model.rs:142`). The `gltf` parser's own
   acyclicity handling was not relied on (none visible in the sources checked); glTF spec forbids
   cycles, base exports are trees.
3. **Scenario:** `nodes: [{children:[1]}, {children:[0]}]`, roots `[0]` → infinite loop growing
   the stack Vec. A diamond DAG revisits shared subtrees exponentially.
4. **Severity:** minor (crafted file); confidence medium-high (missing guard certain, parser
   behaviour the only uncertainty).
5. **Test:** `cyclic_nodes_error_not_hang`: crafted glb bytes → `Model::read` returns `Err`
   within a bounded step count (today: no return).
6. **Impact:** startup hang/OOM on crafted packs only.

### m25. Ground validator never checks `slope`, and `patch`/`grain`/latitude bounds (art)

1. **Sees:** a layer that silently never grows (or grows on cliffs), or a flat uniform tint
   instead of patches.
2. **Root cause:** `ground.rs:138-144` checks latitude/elevation ranges, cover/density ∈[0,1],
   `patch > 0`, `grain > 0` — but never `slope`, and never finiteness of patch/grain, nor latitude
   within ±90°. Downstream (`ground_look.rs:48,105-106`, crossing): `slope: −5` → factor 0
   everywhere; `patch/grain: inf` passes `> 0`, survives `max(1e-3)`, shader noise coords
   collapse to a constant.
3. **Scenario:** `slope: -5.0`, `patch: inf`, `latitude: (200, 300)` all pass `problems()` clean.
   Base `data/ground/layers.ron` values are sane.
4. **Severity:** minor; confidence high.
5. **Test:** `ground_problems_flags_bad_slope_patch_latitude` (today clean for all three).
6. **Impact:** none on base data.

### m26. Manifest LOD `levels` never validated; a piece missing a level is silently dropped at that distance (art)

1. **Sees:** the chunky far-level engineer nose-to-nose (if manifest bounds go negative/non-finite);
   a vest modelled only `@0`+`@2` vanishing at mid-distance then reappearing far.
2. **Root cause:** `model.rs:104-107` bare `pub levels: Option<[f32;3]>`;
   `model_check::check` never reads `entry.levels` (only one test syncs the engineer entry,
   `model_levels_tests.rs:109-115`). `model_levels.rs:80-99`: missing `@0`/`@1` contributes
   error 0 via `continue`; `close_up()` silently omits pieces without `@0`.
   Runtime level choice (`creeer_render/src/skin.rs:178-180`, crossing) trusts the manifest.
3. **Scenario:** `levels: Some((0.0, -0.5, 0.0366))` → coarsest level at *any* distance including
   1 cm. Base manifest `(0.0, 0.0127, 0.0366)` is valid and test-guarded; the Python pipeline
   generates every piece at every level.
4. **Severity:** minor (validator hole for future/mod models); confidence high.
5. **Tests:** `validator_rejects_negative_levels`; `missing_level_piece_is_reported`.
6. **Impact:** startup/xtask only.

### m27. `worst_facet` is nondeterministic on ties and skips non-manifold edges; index counts not divisible by 3 are handled three inconsistent ways (art)

1. **Sees:** validator reports a different worst-facet location run-to-run; a differing export
   passes `cargo xtask art --check`; measured LOD error polluted by a fabricated origin triangle.
2. **Root cause:** `model_check.rs:177,191,209` iterates a std `HashMap` (randomised order) with
   strict `>` — ties report whichever edge came first. `:192-194` `else { continue }` skips edges
   shared by 3+ triangles (non-manifold never facet-checked). Quantised keys at 1e-4 m
   (`:154-168`) split coincident vertices straddling a rounding boundary into "hard" edges.
   `model.rs:266-302` never checks `indices.len() % 3`; `triangles()`/`canonical()` truncate
   (`:308,359-363`) while `model_levels.rs:72-77` pads with a default (origin) vertex.
3. **Scenario:** the 6-segment cylinder in `model_tests.rs` has six identical-excess edges; the
   reported `at` varies between runs (max excess value itself is order-independent).
4. **Severity:** minor; confidence high (HashMap order + skip certain; boundary false-negative
   practical impact medium).
5. **Tests:** `worst_facet_stable_across_runs` (run twice in-process with different seeds →
   same `at`); `odd_index_count_is_rejected_at_read`.
6. **Impact:** xtask/test determinism only (LAWS 10 spirit for tooling); no runtime effect.

### m28. UI: the exported progress `ring()` is dead LAWS-8 surface; always-on pocket fill bars and exact-litre readouts cross the line (ui)

1. **Sees:** (dead today) a filling work ring; (live) pocket fullness bars with a colour flip at
   ≥95% full in the always-on hands panel, and a store header printing litres to 10 ml —
   quantities shown by number/bar rather than by looking or feeling.
2. **Root cause:** `paint.rs:227-245` exports `ring(done: 0..1)` — the exact widget LAWS's known-
   breaches table records as deleted ("the work ring's fill are deleted", ADR-0053) — with **no
   caller anywhere in the workspace** (grep-verified). Live crossings (client named per brief):
   `paint::bar` (`paint.rs:247-256`) at `hud_hands.rs:101` in the unconditional survival HUD
   (`hud.rs:93`), fill = room-sum/volume with `HIGHLIGHT` at ≥0.95; and
   `inventory_ui.rs:139-143` printing `"{used*1e3:.2} of {volume*1e3:.2} l"`. LAWS 8 deleted
   "sight-only kilograms" on exactly this reasoning; a pocket's contents are the player's own,
   which mitigates, but the ≥95% colour threshold and 10 ml precision are magic knowledge, and
   the hands panel shows them without looking at the pocket.
3. **Scenario:** survival, hands panel visible: empty-looking pockets show exact fill fractions
   and flip orange at 95% with no in-world correlate. Expected (LAWS 8): fill known by opening/
   feeling the pocket. Actual: always-on fraction bar.
4. **Severity:** minor (dead ring: maintenance/LAWS-12 only; live bars: borderline breach,
   maintainer judgement); confidence high on facts, medium that maintainers rule it a breach.
5. **Tests:** no current caller for `ring` — assert grep-level absence in fix branch (delete it).
   For bars: a HUD snapshot/logic test that the survival hands panel draws no fill bar (today
   `hud_hands.rs:101` draws one).
6. **Impact:** none measurable; LAWS 8/12 compliance only.

### m29. UI layout overflow: oversized strip rows and uncapped plates clip at small windows; fixed 260 pt legend overflows narrow screens (ui)

1. **Sees:** clipped prompt text at the screen edges on small windows; the heatmap legend running
   off the left edge on a <~284 pt wide window.
2. **Root cause:** `paint.rs:142-165` `strips()`: the wrap guard `k > first` lets a single row
   wider than `most` overflow its plate (crosshair caller passes
   `most = (width − 2·CORNER).max(240)`, `hud_crosshair.rs:47` region); `plate()`/`plate_at`
   (`paint.rs:103-127`) take no width cap at all — the plate is sized to content and egui clips
   drawing to the screen. `legend.rs:6,13-20`: fixed `BAR_WIDTH = 260` anchored right-bottom.
3. **Scenario:** window 800 pt wide, one long hands-prompt row (wide + keycap > most): the plate
   is drawn wider than `most`, centred on `at.x`, extending past both edges; text clipped.
   Expected: wrap or shrink. Actual: overflow/clip.
4. **Severity:** minor; confidence high on mechanism, medium on shipped row lengths triggering it.
5. **Test:** egui headless (`Context::run`) at 320 pt width with a long row: assert returned
   `Rect` within screen rect (today exceeds).
6. **Impact:** negligible CPU; readability at small windows only.

### m30. Perf overlay can print `inf FPS` / infinite budget at degenerate inputs (ui, latent)

1. **Sees:** "inf FPS · adapter" and "budget inf ms" with a degenerate plot range.
2. **Root cause:** `perf.rs:32` `1000.0 / mean_ms` with no zero guard (`mean_ms` is `Some(0.0)`
   if all samples record 0.0 — `creeer_core/src/stats.rs:51-58`); `:46` `1000.0 / tick_rate_hz`
   with `tick_rate_hz = 0` → ∞, fed to `include_y(budget·1.2)` and `HLine`.
3. **Scenario:** first frames on a coarse timer (all-zero samples) or any future caller passing
   `tick_rate_hz: 0`. Shipped callers pass the `TICK_RATE_HZ` const and samples quickly go
   non-zero, hence latent.
4. **Severity:** minor; confidence high code-wise.
5. **Test:** `perf_window_handles_zero_stats`: `PerfInfo` with empty/zero stats and
   `tick_rate_hz: 0` → no `inf`/`NaN` in layout output (today `inf`).
6. **Impact:** none.

---

## Suspected, unverified (not findings)

- **Crosshair `Can`/`Far` states** (`paint.rs:207-225`, driven by `hud_crosshair.rs:41-45`):
  the highlight ring ("something can be done") and faint crosshair ("too far") verge on LAWS 8
  prediction/labels, but reach is arguably sensed through the body (LAWS 6). Maintainer call;
  no code defect identified.
- **Posed-pose LOD error exceeds rest-pose bound** (art): `model_levels.rs:57-60` measures
  Hausdorff distance at rest; manifest errors drive level choice in all poses
  (`skin.rs:175-181`). A 90° elbow bend could exceed the 36.6 mm far bound → mid-animation pop.
  No posed measurement exists in-crate to confirm or refute (confidence low).
- **`Grid::new` cubic cell insertion / hand-built `Model` panics** (art):
  `model_levels.rs:119-137` can attempt ~(1801)³ insertions on a mixed-scale model, and
  `grouped()`/`wearable.rs:44` panic on hand-built models violating invariants. Both are
  test/tooling-path only today (`level_errors` is test-only; runtime uses the manifest cache) —
  mechanisms certain, player reachability none traced. Listed here, not as findings.
- **Audio chunk-size determinism:** mixer gain ramps are per-internal-block and block alignment
  resets per `render()` call (`mixer.rs:245`, `offline.rs:23-31`), so the same timeline rendered
  with different external chunking can differ by zipper-level amounts. Effect size unmeasured.
- **Render magnitudes unmeasured:** aerial-perspective step-count differences between passes
  (32/24/10/8), residual tree/skin LOD colour pops, and shadow-bias/peter-panning balance were
  reasoned about, not rendered. No defect asserted.
- **`crack()` on a `Ball` body is silent** (audio, `happenings.rs:35-82`): modes/click only fill
  for `Shape::Bar`. The doc says "Member `body` (a bar)", so this may be by contract; flagged
  only if callers pass compact bodies (client traced? not audited here).
- **Dead audio API surface** (LAWS 12, info): `Modes::scale` (`modes.rs:68-75`), `Bank::len/is_empty`
  (`resonator.rs:60-67`), `analysis::channel` (`analysis.rs:135-137`), `happenings::matter_of`
  (`happenings.rs:290-293`) have no workspace callers at this base; ground-compliance
  `(1−0.09)/modulus` is written three times (`events.rs:113-115`, `happenings.rs:138,164-167`) —
  drift risk if ν changes in one copy. `pub` items may be intended external API.

---

## Checked and sound (no findings)

- **No hidden `unsafe`** in any of the four crates (grep-verified); no file exceeds 400 lines
  (render max: `mesh.rs`/`scene.rs` exactly 400; audio max `scenes.rs` 398; art max `model.rs` 373).
- **Camera-relative precision (render):** every world→render conversion subtracts the camera in
  f64 before the f32 cast (instances, terrain origins, skin bones, debug lines, previews,
  sea centre/height); reversed-Z infinite projection with depth monotonicity tested to 1e7 m
  (`camera.rs:70-73,125-132`). No planetary-coordinate jitter found — this hunt class is clean.
- **Winding/normals (render):** cuboid/sphere/cylinder outward and unit-normal (tested); rounded
  shapes auto-oriented against summed normals with closed-mesh tests; extrude/revolve checked
  against signed volume; tree sweep frames satisfy `u×v = t`. No inverted winding found outside
  m5's shading-normal slope.
- **Resize/zero-extent (render):** `resize` ignores zero sizes, constructors clamp ≥1 px,
  targets/rebinds recreated correctly. No zero-extent panic traced (contrast m8c's latent
  zero-vector `level_to`).
- **GPU lifetimes (render):** pipelines only in constructors; `Grown` buffers retain capacity;
  palette/shadow-map replacement relies on wgpu keeping in-flight resources alive; LUT cache
  bounded to 4; timer readbacks fixed at 3. No leak or use-after-drop found in encode order.
  `MeshArena` compaction bounds dead ranges (tested at 2,000 rebuilds).
- **CPU↔GPU mirrors (render):** globals/AO/token/`InstanceRaw`/`TerrainVertex` layouts match
  WGSL field-for-field; ground-pattern noise identical crest-for-crest at full detail;
  `shadow_filter` matches `lighting.wgsl`; half-float conversion handles subnormals/inf/NaN.
- **Audio synthesis vs physics:** velocity→loudness of the underlying Pa synthesis is monotonic
  (impulse ∝ amp with `pulse_share`, τ ∝ v^(−1/5)); stone-on-rock vs soil >10× louder/shorter
  (tested); nail pitch rises per blow; `Body::boxed` axis/mirror handling tested. Buses sum in
  f32 with huge headroom; voice count hard-bounded (≤128 checked); no steady-state DC in normal
  paths (every click path high-passed); RNG xorshift64* seeded per-spec, deterministic; shipped
  `sound/*.ron` finite and in range; reference scenes measure finite/unclipped at beam-theory
  frequencies.
- **Art determinism:** no RNG/time/env randomness in `src/`; the three `HashMap` sites are
  lookup-only after sorted reuse except m27's tie reporting. Colour maths (CIEDE2000) verified
  against Sharma et al. incl. all 34 published pairs <1e-4; transcendentals via `libm`/det
  (bit-identical claim holds). Palette validation refuses out-of-range/NaN roughness/metalness.
  No per-frame generation from this crate (registration/startup only; `level_errors` test-only).
- **UI LAWS 8 (heat/perf overlays):** the stress heatmap legend is gated to
  `inspection_available()` = `hosted_creative` (`planet_net.rs:134`, `hud.rs:40`) — creative-only
  debug view, LAWS 8 compliant; the perf window sits behind `screen.debug` in the planet HUD
  (`hud.rs:67`); the mech-sandbox app's unconditional `perf_window` (`app/mod.rs:336`) is a
  creative/test surface. Theme tokens are test-checked against the palette.

## Scope covered / not covered

Covered: all of `crates/creeer_render/**` (`.rs` + `.wgsl`), `crates/creeer_audio/**`,
`creeer_ui/**` (all 5 files, plus client callers for LAWS-8 gating), `creeer_art/**` (all `.rs`;
`sharma2005.txt` noted as test-only CIEDE2000 pairs). Existing tests for the four crates run
green (159 passed). Client callers named only where a cause/effect crosses (M1 rock colour,
M5 solid freeing, m23 cell loop, m28/m29 HUD widgets); `creeer_client` itself not re-audited.

Not covered: no GPU captures or listening tests (magnitudes computed, not measured); no profiling
(m9/m14-style costs identified by site, not timed); `creeer_client` internals beyond named
crossings; data packs beyond the rows cited (M2, M1 rock colours); `trees*.rs`/`solids/`/
`felling.rs`/`creeer_physics`/`creeer_thermal`/`creeer_mech`/`hearth*`/`chamber*`/save-net codecs
(excluded per brief — nothing there was touched or read beyond named call sites).

## Old-audit reconciliation (`docs/audits/bug-hunt/render-core.md`)

| # | Prior finding | Verdict on `42f80b47` | Evidence (this base) |
|---|---|---|---|
| 1 | Crystal pattern misclassified as tree cutout → rocks cast no shadow | **Still present** → M1 | `mesh.rs:232-234`, `vertex.rs:65,80-81`, `parts.rs:76`, `surface.wgsl:32` unchanged |
| 2 | Cull bound from coarsest level only | **Still present** → m1 | `mesh_gather.rs:112` unchanged |
| 3 | Terrain pattern ignores morph | **Still present** → m2 | `terrain.wgsl:65` vs `:70` unchanged |
| 4 | `LightBasis` flip at \|y\| ≥ 0.99 | **Still present** → m3 | `shadow.rs:81` unchanged |
| — | "Checked sound": GPU lifetimes, determinism, foreign-`MeshId` unreachable, skinning validation, mirrored constants | **Still hold**, with one sharpening: the "preview pass is dead code" note is confirmed dead (no `add_preview` caller in workspace) but the dead path also diverges geometrically (draws `levels.first`, no bevel/taper — `preview_pass.rs:82-95`, `preview.wgsl:34-36`); recorded here so it is not re-enabled trusting it. The foreign-id note is related to M5: shipped callers clear the scene per frame, which is what currently keeps M5 latent. | grep: no `add_preview` outside `creeer_render` |

No prior finding was fixed or made obsolete on this base; all four stand verbatim.

## Open questions for the lead

1. M15 (HDR window): is history-dependent loudness accepted (documented Frostbite intent) despite
   LAWS 9/10 reading against it, or should `top` floor at something impact-correlated?
2. m28: do maintainers rule always-on pocket fill bars / exact-litre store headers a LAWS 8
   breach, or "the player's own possessions" exempt? The dead `ring()` should be deleted either
   way (LAWS 12).
3. M5: should `MeshArena::remove` + `Scene` gain the generation check at `add` time, or should
   `gather_mesh` skip `count == 0`? (Either kills the panic; the generation check also kills
   wrong-mesh draws.)
4. M2: fix in data (`loss:` rows for oak_green/basts in `materials.ron`) or in code (convert `c`
   at a stated reference frequency)? Data rows match the existing pattern for spruce/pine/birch
   green; either needs the T60 test in M2.5.
5. m12 (whoosh): the dipole/step-response estimate needs a maintainer-agreed target RMS before a
   fix branch can assert a band tighter than the order-of-magnitude test proposed.
