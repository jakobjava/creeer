# ADR-00XX: Render audit minors m1–m9 — LOD cull bound, morph pattern, shadow frame/gate, tapered normals, heatmap scale, cap clamp, degenerate fallbacks, retained scratch

- **Status:** Proposed (fix-audit-render-minors branch; renumber at merge). Closes the nine
  render-crate minors (§m1–m9) of `docs/audits/audit-render-audio-ui.md` at base `5713d4e1`
  (ADR-0080 already fixed majors M1–M6). Audio minors m10–m21 and art/UI minors m22–m30 are
  other slices. No save/protocol change, no public signature change (all touched signatures
  are `pub(crate)`/`pub(super)` internals).
- **Builds on:** ADR-0003 (arena/HDR pipeline), ADR-0006 (terrain chunks), ADR-0026 (vertex
  packing, GPU skinning, GTAO), ADR-0040 (ground pattern), ADR-0041 (parts), ADR-0080 (audit
  majors; its line-budget doc compressions are the precedent for the two here).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Standard LOD frustum culling (bounding volume = union over levels) | A level-of-detail mesh is culled by a bound covering every level it might draw, or finer levels pop at the frustum edge | **Taken (m1).** `lod_cull_bound` is the max bounding radius over the mesh's ranges. |
| Geomorphing with body-fixed pattern coordinates (the crate's own terrain levels, `creeer_terrain::levels`; `terrain.rs:136` pattern period) | Pattern is a function of body-fixed position, so it must be evaluated at the morphed position the vertex is drawn at | **Taken (m2).** `out.local` includes `normal * morph * m`, exactly as `world` does. |
| Rotation-minimising (parallel-transport) frames; quaternion shortest-arc frame construction | Carrying a reference vector by the smallest rotation from a fixed axis gives a frame continuous in the direction everywhere except the antipode (hairy-ball: no globally continuous frame exists) | **Taken (m3).** `LightBasis` carries +X by the shortest arc +Y→sun. Singularity moves from the zenith (daytime) to the nadir (no sun). |
| Bruneton & Neyret 2008 (already the atmosphere model's source) | Cornette–Shanks/Henyey–Greenstein phase functions have a forward delta lobe as g→1; practical implementations keep g strictly inside (−1, 1) | **Taken (m8d).** `mie_phase` clamps g to ±0.999 on CPU and GPU; shipped g = 0.76 is unaffected. |
| The crate's retained-scratch pattern (`MeshPass::scratch`, `PreviewPass::scratch`) | Per-frame work lists live on the pass and are cleared, not rebuilt | **Taken (m9).** The five audit sites follow the same pattern. |

## Decision (per item: root cause, fix, shipped behaviour, test)

- **m1 — LOD cull bound used only the coarsest level** (`mesh_gather.rs`: `ranges[0]` bound;
  foliage tier 0.6905 > first level 0.6774, sacks 0.6547 > 0.6458). Fix: `lod_cull_bound` is
  the max `bounding_radius` over the mesh's ranges, used for both frustum and cascade tests.
  Shipped: identical where every level shares a radius; slightly later culling (never
  popping) where a finer level is larger. Test: `lod_cull_bound_covers_every_level`.
- **m2 — terrain pattern ignored the morph** (`terrain.wgsl:65` morphed `world`, `:70`
  patterned the unmorphed position). Fix: `local = position + normal * (morph * m) + pattern`.
  Shipped: morph = 0 vertices unchanged; in the 4.25–5× morph band the pattern now moves
  with the drawn surface by up to the fine–coarse distance (LAWS 4). Test:
  `terrain_pattern_follows_morph` (GPU, `gpu_terrain` style): a vertex lowered by its morph
  distance and morphed back draws the identical ground (largest channel difference was 11
  with the offset pattern, ≤6 required; now 0–small f32 rounding).
- **m3 — shadow basis flipped at |sun.y| = 0.99** (`shadow.rs`: reference axis Y→X switch at
  81.9° elevation restarted the snapped texel grid in one frame, dot ≈ −1). Fix: the
  rotation-minimising frame — shortest arc +Y→sun carrying +X, `up = sun × right`. Shipped:
  the frame differs from the old Y-reference frame by a roll about the sun direction at
  general sun positions (cascade spheres, sizes, snapping and sampling are self-consistent
  in the new frame, so shadowed points are unchanged up to sub-texel grid rotation), and it
  is now continuous through the zenith; the only singularity is the exact nadir.
  Test: `light_basis_is_continuous_through_the_zenith` (70°→110° sweep, right·right_prev
  and up·up_prev > 0.9 throughout; was [0,0,1] vs [0,0,−1] at 82°).
- **m4 — terrain shadow gate used Euclidean distance** (`terrain_pass.rs`: gate
  ‖center‖−radius < far before `may_cast_into`). Fix: the gate `any_may_cast` is exactly
  `Cascade::may_cast_into` over the cascades (the same test mesh casters use), applied in
  the second prepare pass. Shipped: chunks beside a cascade (audit geometry: 250 m ahead,
  357 m lateral, r = 10 m, shadow distance 250 m) now cast their missing edge shadows;
  cost is a few extra cascade tests per chunk per frame. Test:
  `terrain_gate_matches_may_cast_into`.
- **m5 — tapered-part normals** (`parts.wgsl`: X-side slope for both axes; `mesh.wgsl:125`
  local normal untapered while the world normal at :107 was tapered). Fix: with `n` the
  scaled normal (`unit / scale`), the lean is
  `length(n.xz * scale.xz) * 0.5 * (1 − taper) / scale.y` — the recovered unit across-slope —
  so ±Z sides lean by `0.5·scale.z/scale.y` (26.6° at scale (0.1,1,1), taper 0; was 2.9°),
  and `out.local_normal = normalize(normal)` uses the tapered instance normal. Shipped:
  rods with `scale.x == scale.z` are bit-identical (the recovered across length is then
  `scale.x · length(n.xz)`, the old slope); only anisotropic tapered parts change.
  Test: `tapered_part_normal_leans_by_each_side_slope` (Rust mirror of the shader formula
  plus shader-source assertions tying the mirror to `parts.wgsl`/`mesh.wgsl`; GPU shading
  of a terminator angle was not measurable here, so the mirror route was used, as the brief
  allows).
- **m6 — heatmap legend vs part colours on reversed/degenerate ranges** (`heatmap.rs` signed
  span vs `heatmap.wgsl` span clamped at 1e-6; (100,0) value 25: CPU 0.75, GPU 0). Fix: **one
  convention — the CPU's signed span** (reversed range inverts the scale; |span| < ε sits at
  the middle 0.5). `heatmap.wgsl` now computes the signed-span guard exactly as
  `Heatmap::normalize`. Shipped: auto-ranges are min < max, where signed and clamped spans
  coincide — no change in game. Test: `heatmap_cpu_gpu_agree_on_reversed_range` (mirror of
  the WGSL formula in the test, updated with the shader, plus a source assertion).
- **m7 — terrain caps stored unclamped** (`terrain_pass.rs` clamped `surface` but stored
  `caps` raw; a (6, 9999) cap on 12 indices recorded a 9993-index draw). Fix:
  `TerrainMeshData::clamped_caps` clamps both range ends to the index count (the surface
  treatment), used at registration. Shipped: valid caps unchanged. Test:
  `caps_clamped_to_index_buffer` (unit test on the stored ranges; a GPU draw of malformed
  caps would only re-exercise wgpu validation paths).
- **m8 — degenerate inputs** (each fallback mirrors the neighbouring guard the audit cites):
  (a) skin: `pack_weights` of zero/non-finite weights is `[0;4]` (was `[1,1,1,1]`), and the
  identity fallback is completed on both sides — `DualQuat::blend` of zero weights and
  `skin.wgsl` with a zero norm are the identity motion (vertex at rest), mirroring blend's
  empty guard; (b) `rim_segments(0) = 0` (was a ~2³²-iteration hang: `sagitta(0)` is NaN
  and `≤ NaN` never holds); (c) `Camera::level_to` of a zero/non-finite up keeps the frame
  (was all-NaN), mirroring `Sky::height_and_up`'s zero guard; (d) `mie_phase` clamps g to
  ±0.999 (CPU + WGSL; was 0/0 = NaN at g = ν = 1; shipped 0.76 gives the same 2.829 at ν=1);
  (e) `AoSettings::validated` (applied in `AoPass::set`) turns a non-positive/non-finite
  radius Off, so `ao_depth.wgsl`/`gtao.wgsl` never divide by it (was: `−1/0`, `0/0`).
  Shipped: all no-ops at valid inputs (weights sum to 1 finite, segments ≥ 6, up nonzero,
  g = 0.76, radius 1 m). Tests: `pack_weights_zero_is_zero`,
  `rim_segments_zero_returns_zero`, `level_to_zero_keeps_frame`,
  `mie_phase_at_g1_is_finite`, `ao_radius_zero_behaves_off`.
- **m9 — per-frame allocator churn** (LAWS 11). Retained scratch at the audit's five sites,
  following `MeshPass::scratch`: mesh `pass_draws` (taken out for gather, drained into the
  retained draw lists, shadow partition now pushes instead of assigning fresh partition
  vecs); skin bones/jobs/instances/casts (one retained tuple, cleared per frame/character);
  terrain `origins` (the four per-cascade intermediates and their copy into `origins` are
  eliminated — casters push their row directly in a second pass, instance indices recorded
  at push time, so draws and stats are unchanged; the instance buffer's row *order*
  differs, with no semantic effect); palette `write_colours` (retained scratch via
  `palette_mut`); encode commands (the renderer's retained `commands` list, drained by
  `submit`; `encode` returns `()`, its three callers submit). Shipped: identical
  `RenderStats`/draws (test suites below). Line-budget notes: `SkinPass::output()` was
  removed (its one caller reads the now-`pub(super)` field), two skin doc comments were
  compressed and a clear loop tightened (the ADR-0080 precedent) to stay ≤400 lines.
  `shadow.rs`'s new tests live in `shadow_minor_tests.rs` for the same reason.
  Test: none new, by design (audit §m9.5).

## Measured and rejected

| Experiment | Result |
|---|---|
| Red tests on base `5713d4e1` (commit `3ce7d540`) | m1 bound 0.6774 < 0.6905. m2 GPU: largest channel difference 11 (> 6). m3 right flips [0,0,1]/[0,0,−1] at 82°. m4 gate rejects the audit chunk. m5 lean 23.70° off. m6 range (100,0) value 0: cpu 1 vs gpu 0. m7 cap end 9999 on 12 indices. m8: pack [1,1,1,1]; frame all-NaN; mie non-finite; ao radius 0 stays High; rim hangs (killed at 25 s). |
| After fixes (same tests) | All green (targets below). m2 GPU difference within f32 rounding (≤6). |
| `fell` bench, base vs final (`--play-bench fell --seconds 6`) | No measurable delta at this scene's scale, and none claimed: base frame p50 14.7/20.9 ms, final 15.5/18.0/22.0 ms across runs; GPU all-p50 7.48 ms base vs 7.63/7.87 ms final; render p50 11.7/16.0 vs 12.1/13.8/16.7 ms. Ranges overlap and track shared-machine load (the same runs swing 341→201 frames/6 s with compile-queue load), so the bench shows no regression beyond noise; the win is structural — at the audit's large-scene scale (~2,000 chunks ≈ 96 KB origins + ~480 KB cascade copies, 100 characters ≈ 200 vecs per frame) those capacities are now retained instead of freed, which the bench's small scene cannot credit. Identical stats/draws are pinned by the unchanged green suites. |
| Stateful previous-frame basis for m3 (parallel-transport in the renderer) | **Rejected.** The audit test sweeps `LightBasis::new` statelessly, and a stateful basis changes the constructor's contract for every caller; the rotation-minimising frame is continuous as a pure function of the sun (except the nadir). |
| Blended reference axis for m3 (smooth Y→X mix) | **Rejected.** `ref × sun` vanishes mid-blend for suns in the blend plane (the cross product passes through zero and the normalised frame flips there) — the singularity moves into the daytime sky instead of leaving it. |
| Adopting the GPU clamped-span convention for m6 | **Rejected.** A degenerate range would saturate to the scale ends for ±1e-6 deviations (CPU legend showed the middle), and a deliberately reversed scale could not invert. The signed span is the graceful one and the legend already drew it. |
| `mie_phase` returning 0 when the denominator vanishes (m8d) | **Rejected.** That erases the forward lobe exactly when looking at the sun; clamping g inside (−1, 1) keeps a finite lobe and matches the documented "→1" range. |
| Clamping AO radius to a tiny positive instead of Off (m8e) | **Rejected.** A ~1e-6 m radius still drives the shader ratios to overflow/NaN territory; Off is the audit's named fallback and the neighbouring `AoQuality::Off` path. |
| Retaining `render_offscreen`'s per-call output texture (audit §m9 bench path) | **Not done (out of the brief's five sites).** It is bench-only code; retaining a size-keyed texture is a renderer-struct change beyond the five listed sites. Recorded here as the residual. |

## Residual / follow-ups

- `atmosphere::orthonormal_basis` still switches its reference axis at |n.y| = 0.99 (the m3
  pattern). It only rotates the hemisphere quadrature grid in `local_light`, whose integral
  is insensitive to the grid roll, and it is not the shadow basis the audit flagged; left
  untouched to keep this slice to m1–m9. (Noted here, not in future-improvements.md per the
  brief's file whitelist.)
- `render_offscreen` allocates its output texture per call (bench path; see rejected table).
- Minors m10–m30 (audio/art/UI) belong to their own slices.

## Validation

- Red-first commit `3ce7d540`: 11 new lib tests fail (rim hangs), 1 new GPU terrain test
  fails (difference 11), all on base `5713d4e1` behaviour (plus behaviour-preserving helper
  extractions).
- After fixes: `cargo test -p creeer_render --release` — lib 82 passed (69 at the audit's
  base + ADR-0080's 2 + 11 new), GPU suites 15 passed (14 at base + the morph test), 0 failed.
- `cargo xtask fast`: **all steps passed** (file length, banned words, fmt, clippy −D
  warnings, release workspace tests) — run once at the end on this tree.
