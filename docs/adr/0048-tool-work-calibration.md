# ADR-0048: Tool-work calibration — removed material from measured cutting physics

- **Status:** Accepted (axe-calibration workstream, 2026-12-10; amends the sizing inside ADR-0046's `plan_cut`, and supersedes ADR-0031 decision 5's constant for the `plan_cut` path only). Review corrections the same day (post-g3-merge): chip factor restored to the pre-0048 law, glance/peel before cleave in every orientation, save/replay depth derived from the played solid, no hard-coded spruce reference in code, zero-energy guard in every profile, fitted constants labelled with their targets below.
- **Context:** The player: "There is no proper system which just simulates what an axe does in the real world (or any tool really)." Audit of `crates/creeer_sim/src/solid/work.rs` before this change: a dimensionless `CHIP_K = 0.26` with no unit or derivation in the file; a saw sized by `kerf × across × 0.35` (0.63 MJ/m³ in spruce — two orders of magnitude below any measured hand-sawing specific energy, so one stroke sawed a log through); a hard-coded 0.22 m crack width in cleaving; dullness as `1/(1 + r/1.5 mm)` (a 1 mm edge still removed 60%); a minimum notch depth clamp of 18 mm that forced deep bites from weak blows; no glance-off behaviour at shallow angles except bark peeling. Measured consequence in the server tests: a 26 cm spruce was felled in 5 notch blows + 3 back-cut blows.
- **Builds on:** ADR-0046 (unified solids and the one `plan_cut` pipeline — unchanged in shape), ADR-0031 (trees; its `chop.rs` law is *not* changed here, see Limits), ADR-0027 (the swing law that supplies blow energy), Principle 14 (no per-tool tables: tool differences must emerge from energy, angle, length, radius and hardness).
- **Evidence:** `docs/research/tool-work-calibration.md` (the survey, with sources and confidence per number); `crates/creeer_sim/src/solid/work/calibration.rs` (every constant with its unit); `crates/creeer_sim/src/solid/work_tests.rs` (seven tests pinning the researched ranges); server tests before/after (below).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Cross & Bower (2006) swing law, Muggenthaler et al. (2018), Trinh et al. (2018) — already in `strike.rs` | Spin ∝ swing-weight^−0.27; a 1 kg rod swung overhead at 23.9 m/s mean | **Kept.** Supplies `tool.energy` (catalogue axe: 241 J rotational, 218 J effective). We calibrate what that energy *removes*, not the swing. |
| Franz (1958), McKenzie (1961), Kivimaa (1950); Naylor & Hackney (2013) review; Wyeth, Goli & Atkins (2009); Curti et al. (2018, 2021); Goli et al. (2018) | Chip types by edge/motion vs grain; Type I split-ahead at 90–0 is the axe's chip mechanism; cross-grain and end-grain forces 2–5× along-grain | **Taken.** Explains the two-cut 45° notch (geometry already in ADR-0046) and why severing (cross-grain) and cleaving (along-grain) need different energy terms instead of one volume law. |
| Gordon & Jeronimidis (1974); Jeronimidis (1980); Smith, Landis & Gong (2003) | Work of fracture ≈10⁴ J/m² across grain vs 100–300 J/m² along it; R-curve from initiation 60–350 J/m² to bridged steady state | **Taken.** Cleaving is sized by Mode-I fracture energy × crack area, not by across-grain crushing pressure. |
| Weisgerber (1999) *An Ax to Grind*; Glaser (c.1954); STIHL Timbersports Standing Block Chop records | Face notch at 45–50°, hinge left; 25–35 strokes/min sustained; elites sever 30 cm poplar in <13 s | **Taken as anchors.** Penetration per blow has no direct dataset; §3 of the research doc bounds it (10–20 mm softwood) from these three independent anchors. |
| Saraydar & Shimada (1971); Townsend (1969) et al. via Moore/ADR-0031; Mathieu & Meyer (1997); Putz et al. (2023); Elburg et al. (2015) | Stone vs steel: >6× time and >5× energy (Saraydar), 2.5–4.4× (New Guinea), +75–150 strokes on 5 cm oak (Putz) | **Taken as the ratio band.** The stone/steel removed-volume ratio must emerge at ≈2.5–7 from energy, angle, length and radius — no stone constant. |
| McKenzie & Cowling (1971); Li & Chang (2022); Key et al. (2018) | Cutting force linear in √edge-radius; thrust grows faster than cutting force with radius; knapped stone needs 7× a razor's initiation force and dulls in one abrasive stroke | **Taken.** Dullness enters as m_r = (1 + √(r/r₀))/2 on severing resistance (and on the glance threshold via the bite term). |
| Ennos & Oliveira (2021) wedge-splitting experiments | Blunter, wider, smoother wedges split *more* efficiently once a crack exists (3× across 7–40°) | **Taken qualitatively.** Splitting propagation is fracture-limited, not severing-limited; the cleave term therefore has no `(tan α + μ)` denominator. |
| Koubek & Dedičová (2014) wood-on-steel friction; Atkins (2016) slice–push | μ = 0.1–0.3 smooth steel, ≈0.7 rough; attack-angle transitions are friction-cone phenomena | **Taken.** μ = 0.30 (ADR-0031's value, kept); glance-off when tanθ > μ + bite/m_r on a fresh surface. |
| Wood Handbook FPL-GTR-282 Table 5-3a; Atack (1961); Kollmann & Côté (1968) | Green `across` per species (spruce 1.8 MPa, white oak ≈4.6 MPa); sawing/drilling specific energies 15–60 MJ/m³ class | **Taken.** Species resistance enters only through `across`; saw/bore sizes come from measured specific energies scaled by the `across` ratio. |
| ADR-0031's `V = k·E/(σ⊥(tan(θ/2)+μ))`, k = 0.26 | One constant calibrated so a steel axe fells 30 cm spruce in ~150 blows (stone-axe times ÷ 4, at Glaser's stroke rate) | **Superseded for `plan_cut`, kept in `trees::chop`.** Its constant-volume-per-blow shape makes penetration shrink as the notch chord widens and, through `plan_cut`'s fixed cut-width, produced the 34 mm first bite / 5-blow felling. The legacy path is the felling agent's to unify (Limits). |

## Decision

`plan_cut` keeps its six emergent kinds (Notch, Cleave, Saw, Peel, Bore,
Chip) from ADR-0046. Only the work sizing changes; every constant moved to
`solid/work/calibration.rs` with its unit and source, and no per-tool or
per-species table was added (Principle 14). Deterministic `f64` throughout;
no new inputs — the existing `Edge{angle, length, radius}`, `WorkMaterial.across`
and `tool.energy` carry everything.

1. **Notch penetration from the wedge-driving work integral.** Driving a
   wedge (half-angle α = θ/2, engaged length L_eng = min(edge length, solid
   span along the edge)) to depth p against mean severing pressure
   σ̄ = 3.2·`across` (Pa), face friction μ = 0.30 and dullness m_r takes
   W(p) = σ̄·m_r·L_eng·(tanα + μ)·p². Equating to the transferred share
   η·E_useful (η = 0.28; E_useful = E·cos²θ_n on a fresh surface, E inside a
   notch): **p = √(η·E_useful / (σ̄·m_r·L_eng·(tan(θ/2)+μ)))**. The old
   18 mm minimum clamp is gone (now 1.5 mm numerical floor, 0.20 m cap).
2. **Glance-off, before cleaving.** Peel (bark, cosθ_n < 0.42) and then
   glance are checked in *every* wedge orientation, cleave included: on a
   fresh surface the blow glances (removing nothing) when
   tanθ_n > μ + bite/m_r, bite fitted to near-tangential thresholds of
   ≈65° across grain / ≈70° with grain for a honed edge (review fix: the
   first version checked glance only after the cleave return, so a
   near-tangential cleave-orientation blow still split the wood). Inside
   an existing notch the walls guide the wedge, so no check applies there.
3. **Cleave by fracture energy.** Crack area A = 0.45·E_useful/G_Ic with
   G_Ic = `across` × 1.389×10⁻⁴ m (250 J/m² at spruce's data `across`; no
   reference species in code, LAWS law 2); reach = A/split-width, the
   width measured from the solid's own bounds (replacing the hard-coded
   0.22 m), with no minimum reach; the split runs whole at 90% of the
   grain span.
4. **Saw by specific energy.** V_stroke = E/u_saw,
   u_saw = (100/3)·`across` (60 MJ/m³ at spruce's data `across`, ×0.65
   ripping along grain); patch reach = √(V_stroke/kerf). Bore likewise at
   8.3×`across` ≈ 15 MJ/m³ in spruce. Chip penetration is
   p = 0.6·(E/σ_c)^(1/3) — exactly the pre-0048 behaviour (review fix: the
   first ADR draft's `(E/(0.22σ))^(1/3)` rewrite inverted the factor and
   was 2.76× deeper; a test now pins the recovered depth against the old
   law). A strike with no energy removes nothing in any profile (LAWS 3;
   review fix: minima clamps that removed matter at E = 0 are gone).

   **Fitted constants (honest labour law 2).** These values have no direct
   measurement behind them; each was fitted to the stated target, and the
   code comments in `work/calibration.rs` say so:
   `SEVER_PRESSURE_RATIO` (3.2) × `BLOW_TRANSFER` (0.28) — only their
   ratio enters; fitted jointly so a 241 J steel blow penetrates ≈15 mm
   into spruce (the research §3 band is 10–20 mm, itself bounded from
   competition/forestry anchors, not measured per blow);
   `BITE_ACROSS` (1.84) / `BITE_WITH_GRAIN` (2.45) — fitted to the
   ≈65°/≈70° near-tangential glance thresholds above (no measured axe
   glance angle exists; thresholds chosen contiguous with the peel band);
   `FRACTURE_SHARE` (0.45) — fitted so one full steel blow cleaves a
   log-length split (fracture work itself is only a few joules of a
   splitting blow, research §5; the share is dominated by unmeasured
   wedge/friction losses). Everything else is measured or a measured
   band's midpoint, per the research doc.
5. **Dullness as √r.** m_r = (1 + √(r/10 µm))/2 multiplies severing
   resistance (and divides the bite term): 1.0 honed, 2.1 at 100 µm,
   5.5 at 1 mm.
6. **Scene consequence.** The *lumberjack* play scene runs 2400 ticks
   (40 s) instead of 1800: with calibrated penetration the four
   pre-notched trees take their real back-cut blows (last tree at tick
   ≈1500 of 1800 before), leaving no bucking blows in the old window.
   Assertions unchanged; CI-length (300 ticks) unchanged.

Measured outcomes (tests in `solid/work_tests.rs`): steel axe, 241 J —
spruce **15.3 mm**/blow, oak **9.9 mm**/blow (bands 10–20 / 6–13 mm);
30 cm spruce perfect-hit estimate **18 blows**, played iteratively to a
gone section **16 blows** (real swings ≈2× that for the two-cut cycle,
inside the 30–60 experienced range and the ~20–26 competition count);
stone/steel removed-volume ratio **6.56** (band 2.5–7, the literature
spread); 1 mm dull edge depth ratio **0.43**; honed bites at 45° where
the 1 mm edge glances; bow saw (74 J) reach **24 mm**, ≈**126 strokes**
to saw 30 cm spruce through. Server: 26 cm spruce now falls in
9 notch + 7 back-cut blows (was 5 + 3); lumberjack scene 31 asked /
25 blows at 1800 ticks with 0 trunk blows, now 37 / 30 with 4 felled and
4 trunk blows at 2400.

## Measured and rejected

| What | Measured | Why not |
|---|---|---|
| Keeping `V = 0.26·E/(σ⊥(tan(θ/2)+μ))` as the depth law in `plan_cut` | 34 mm first bite into spruce at 241 J; 26 cm tree felled in 5+3 blows; penetration necessarily shrinks as the chord widens (constant volume over a growing front) | The work integral (decision 1) gives 15.3 mm and a per-blow advance that does not collapse with chord width once the edge is engaged. The 150-blow legacy calibration counts *all* swings (shaping, second cuts, pauses in the stroke rate); it is the wrong shape for a per-chip penetration law. |
| `sharpness = 1/(1 + r/1.5 mm)` | 1 mm edge still removed 60% of the honed volume | Contradicts the √r force law and the thrust-force data (3–6× force at 1 mm). Replaced by m_r. |
| Saw sizing from `across × 0.35` | 0.63 MJ/m³ in spruce; reach clamped to the whole log — one stroke sawed through | Every measured hand-sawing specific energy is 20–150 MJ/m³. Replaced by u_saw (decision 4): 24 mm reach, ~126 strokes. |
| A per-material/per-tool removal table (axe ×1, stone ×0.3, oak ×0.5…) | — | Principle 14: the ratios already emerge from energy (241 vs 150 J), angle (25° vs 60°), length (90 vs 70 mm), radius (10 vs 100 µm) and `across` (1.8 vs 4.6 MPa). A table would freeze today's guesses as tomorrow's physics. |
| Charpy/Izod impact values as the cleave G_Ic | 20–120 kJ/m² depending on species/geometry | Impact bending absorbs whole-specimen elastic energy and support crushing; it is 10–100× the initiation G_Ic and geometry-bound. Used only as an upper-bound cross-check (research §5). |
| Glance check inside existing notches | After the first wedge, the raycast hits notch walls at ≈45° to the aim; a blanket friction-cone check stopped all further deepening (the old code's comment already fought this deflection) | The cone rule applies to fresh surfaces only; notch walls guide the wedge. Verified by the played-blows test (16 blows to a gone section). |
| First-review chip rewrite `(E/(0.22σ))^(1/3)` | 2.76× the old `0.6·(E/σ)^(1/3)` depth (measured by recomputing both at E = 8000 J, σ = 200 MPa: 56.6 mm vs 20.5 mm) | Algebra slip: 0.6³ = 0.216, so the old law is E ≈ 4.63·σ·p³, not 0.22·σ·p³. Restored exactly and pinned by `chip_depth_matches_the_pre_0048_behaviour`. |
| Cleave bypassing glance/peel (first version) | An 85° edge-parallel blow still split ≥100 mm (reach floored at 0.10 m) | Review blocker: peel/glance now run before the cleave return in every orientation, and the reach floor is gone (pinned by `cleave_orientation_glances_peels_and_has_no_minimum_crack`). |
| Accumulating raw removed volume into the saved `Cut` | 16 played blows (~240 mm deep on a 30 cm stem, ~5.9×10⁻⁵ m³ removed) replayed as ~33 mm through the legacy `depth_of` | Review blocker (LAWS 4/10): the summary now stores the legacy notch volume of the depth *measured on the played solid* (before/after centreline raycast), which `depth_of` inverts at replay. Pinned by `a_saved_notch_replays_at_the_depth_it_was_played` (played = recorded = replayed = 69 mm after 4 blows). The legacy volume↔depth functions themselves are unchanged. |

## Validation

- `solid::work::tests::steel_axe_penetration_matches_the_researched_per_blow_range` — spruce/oak depths and the √-energy scaling.
- `…::blows_to_fell_a_30cm_spruce_are_in_the_measured_ballpark` — estimate 18, played 16, both pinned bands.
- `…::a_stone_axe_needs_the_measured_multiple_of_a_steel_axe` — removed-volume ratio 6.56 in the literature band.
- `…::a_dull_edge_removes_far_less_and_glances_sooner`, `…::a_shallow_blow_glances_off_instead_of_notching`, `…::along_the_grain_it_cleaves_and_at_45_degrees_it_notches`, `…::a_bow_saw_stroke_removes_a_kerf_of_the_researched_size`.
- Review-fix tests: `work::tests2::chip_depth_matches_the_pre_0048_behaviour`, `…::cleave_orientation_glances_peels_and_has_no_minimum_crack`, `…::zero_energy_removes_no_matter_in_any_profile`, and server `contact_work_tests::a_saved_notch_replays_at_the_depth_it_was_played` (save → load → rebuilt solid measures the played 69 mm).
- Existing suites: `solid::tests::work_plan_derives_…` (kinds unchanged), server `trees_tests` (26 cm spruce falls east; 9 notch + 6 back-cut blows at last run), `contact_work_tests` cleave integration, play `lumberjack` (4 felled, 4 trunk blows at 2400 ticks).
- `cargo xtask fast`: file-length, fmt and clippy (-D warnings) pass; release lib tests pass in every crate except `creeer_server`'s pre-existing failures (16 on the pre-change base, proven identical by the author; LAWS.md lists them as known breaches). **Not** claimed green — see AGENT_REPORT.md for the post-merge run's exact list.

## Cost

No runtime cost change worth noting: a handful of `sqrt`/`tan` per strike
(thousands of strikes are not in any tick budget), one new small module
file. `work.rs` stays under the 400-line limit by the `work/calibration.rs`
split; the new tests live in `solid/work_tests.rs`.

## Limits

- **Per-blow penetration is bounded, not measured.** No direct dataset was
  found; the 10–20 mm softwood band comes from competition times, forestry
  felling times and lab cutting forces triangulated in research §3. The
  glance threshold is a friction-cone estimate (§6), likewise unmeasured
  for axes. Both are recorded as open measurements in
  `docs/future-improvements.md`.
- **Two calibrations now coexist (sizing).** `trees::chop` (legacy, ADR-0031) still
  sizes limbing/bucking of crowned parts and built-member cutting at
  k = 0.26 (~150 blows for 30 cm), while standing trees go through
  `plan_cut` (~16 played chip blows). Unifying them changes `trees.rs` and
  `contact_work.rs` — the felling agent's files; the legacy volume↔depth
  functions (`notch_volume`/`depth_of`) themselves are unchanged and are
  used here only as the save format's dictionary. (Fixed in review: the
  standing-tree `Cut` summary no longer accumulates raw removed volume —
  it stores the legacy notch volume of the depth measured on the played
  solid, so save/replay reproduces the played depth; see Measured and
  rejected.)
- **Base-forest oak still chops like birch.** `flora/trees.ron`'s oak
  points at `birch_green` (1.9 MPa); the calibrated oak value (4.6 MPa)
  exists only in the example pack. Promoting it changes data/world hashes
  and play goldens; deferred with the above.
- **Saw stroke energy is the caller's number.** `plan_cut` receives
  `tool.energy`; for the catalogue bow saw that is the swing law's 74 J
  rotational figure, not a measured stroke work at the handle (15–75 J per
  hand-saw cycle, research §5). The specific energy is calibrated to gross
  stroke input for exactly that reason; a measured stroke model belongs
  with the swing work.
- **Edge wear does not yet move `Edge::radius`.** Wear is tracked on the
  tool; the radius a player actually swings with is set at making
  (knapping/grinding), so dullness in play changes only when a new edge
  is made. Same deferral list.
