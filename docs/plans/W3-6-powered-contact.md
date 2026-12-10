# W3-6 `powered-contact` — implementation plan (ARCHITECTURE.md §5 row)

Row: "Saw/cam emit `Contact`s (merge 2): deletes raw plane `advance_saw_cuts`, magic hardness/mass
in `mech.rs` | Owns server `mech_saw.rs`, `mech.rs` (strike block) | −150 | Powered saw cuts only by
feeding at disc energy, dust = kerf volume; cam chips by blunt contact; ADR-0049 conservation tests
still pass | After W3-4 (parallel W3-5)". Line numbers are this tip (`483a213`); step 0 re-maps them
(§7).

## 1. Goal

- Player: the sawbench cuts only while wood is fed into a spinning disc, at the rate its power pays for, leaving one
  dust heap; the trip hammer chips rock by its real drop energy and only pushes timber. No instant plane cut, no
  invented 15 kg / 6 GPa.
- Becomes one: `MechKind::Saw`/`Cam` are pure motion sources; both emit a `Contact` into the same `apply_contact →
  commit_solid` path a hand blow takes (ARCHITECTURE §2).
- The second cutting engine (`advance_saw_cuts` raw `SolidCut::Plane`, cam's private hardness branch) is deleted in
  this branch (LAWS 12).

## 2. Current code map (grep-verified)

Sim (`creeer_sim::mech_world`, stays as motion source, ARCH §6):

- `MechKind::Cam{lift,hammer_mass,arm_len}` / `Saw{radius,kerf}` `types.rs:38-48`; disc inertia from steel (7850 kg/m³
  × 4 mm) `types.rs:84-87`.
- `CamStrike{cam_id,target,at,impulse,energy}` `types.rs:212-218`; `SawHit{saw_id,entity,at}` `types.rs:225-229` (`at`
  = disc centre only, no ω/power); `StepOutput` `types.rs:233-237`;
  `BodyProbe{position,velocity,mass,radius,is_timber}` `types.rs:173-180`; `MechPart.speed` rad/s `types.rs:133`.
- `gather_work` Cam `work.rs:266-295`: `cam_step` (`work.rs:136-154`): E = m·g·h, j = m·√(2gh); target = nearest probe
  within `radius+0.35` m (`work.rs:278-287`), `at` = anvil (`work.rs:277`).
- `gather_work` Saw `work.rs:297-318`: gate `|ω| ≥ SAW_MIN_OMEGA` = 8 rad/s (`work.rs:15,298`); sphere-ish engagement
  `work.rs:308`; resisting torque `−sign(ω)·14.0·radius` N·m on the axle `work.rs:309-310`; emits `SawHit`
  `work.rs:311-315`.

Server (owned here):

- `mech_before` `world/mech.rs:197-315`, sole caller `world/step.rs:17` (before `world.step():18`): probes
  `mech.rs:217-241` (`is_timber` = `is_sawable_timber` `:239`); `MechWorld::step` `:284`; reactions `:286-297`.
- Cam block `mech.rs:298-313`: velocity += impulse/mass `:304-308`, then `energy = 0.5·j²/15.0` `:310` and
  `break_item_with_hardness(None, target, energy, 6.0e9)` `:311` — discards `CamStrike.energy`. Sole consumer of
  `out.strikes`.
- `advance_saw_cuts(&out.saw_hits)` `mech.rs:314` → `world/mech_saw.rs:20-103`: crown guard `:37`; ownership move
  `:42`; `ensure_solid` `:46`; disc→local plane `:57-61`; bounds prefilter `:64-72`; **raw
  `solid.apply(SolidCut::Plane{kerf, extent: disc box})` `:73-79`** (no energy/hardness/`plan_cut`); dust =
  removed×density `:86`; `commit_solid` `:92`; sever note `:93-101`.
- `lay_sawdust` `mech_saw.rs:109-137`: hand-built `Bulk` (288.15 K, c = 2700, grain 0.03, 0.35·ρ) `:110-117`,
  duplicating `lay_wood_chips` (`contact_work.rs:307-321`); its merge-into-one-heap logic `:121-134` is ADR-0049
  behaviour to keep.
- `is_sawable_timber`/`has_kept_branches` `world/solids.rs:108-127,92-102` (not owned; crown guard stays until W3-7);
  `ensure_solid` `solids.rs:132-265` (in-flight solid-bugs: staged, returns `(SolidBody, align)`); `commit_solid`
  `solids.rs:270-328`.
- `break_item_with_hardness` `world/making.rs:76-146` (W3-5 deletes the fn; we delete the `mech.rs` call). Hand
  caller: `broken_by` `making.rs:31-41`.

Shared sizing to join (does not exist yet — W3-4, §7):

- `plan_cut` `sim/src/solid/work.rs:102-381`: no-energy refuse `:128`; Chip for non-wood `:163-185` (hardness gate
  0.25× `:164`); Toothed `:188-221` (`u_saw = SAW_U_PER_ACROSS·across`, rip factor along grain `:195-198`; `reach =
  √(E/(u·kerf))` clamped by blade `length` `:199-201`); Blunt-on-wood falls through to Err "bruised" `:224-226`.
- Calibration `work/calibration.rs:64`: `SAW_U_PER_ACROSS = 100/3` (u_saw = 60 MJ/m³ at spruce across 1.8 MPa).
  Profiles `items/contact.rs:26-42`; `SolidHit` `solid/mod.rs:107-113` + `raycast` `:218-234`; hand pattern to mirror:
  raycast 0.45/0.8 m → apply → chips → commit (`contact_work.rs:241-303`).

Tests today: `world/mech_saw_tests.rs` (save round-trip `:11`, crowned refuse `:101`, cuts-only-by-feeding `:169` — last two call `advance_saw_cuts` directly); `world/mech_tests.rs:82` showcase
speeds; `mech_world/tests.rs:266` cam impulses; `save/mech_tests.rs`.

## 3. Steps (each commits alone, `cargo xtask fast` green over the step-0 baseline)

Design pinned: (a) sim stays the motion source and enriches `SawHit` with the blade power it already
computes — it cannot build a `Contact` (no solid, material law, or hit point there); the server
builds `Contact + SolidHit`. (b) Saw energy/tick `E = P·DT`, `P = |ω|·τ_resist`, DT = 1/60 s
(`world.rs:24`): the same τ the solver loads on the axle (`work.rs:309`), so shaft work removed =
cutting energy delivered. τ(material) stays future work (`future-improvements.md:129`). (c) Cam
needs no sim change: `CamStrike` already carries E, j, `at`.

0. **Start gate (no code).** Branch from merged W3-4 (+W3-1, W3-0/solid-bugs) tip. Re-grep: `apply_contact` signature
   + `Contact` fields (W3-4 plan §3.6: `{profile, hardness_pa, edge_dir, aim_dir, energy_j, impulse_n_s}`,
   `WorkOutcome{kind, removed_m3, cut, wear_m3}`), `Densities::law`/`MatterLaw` names, `Bulk::of`, staged
   `ensure_solid`/`commit_solid`, W3-5 cam-interim status. Baselines: mech tests above, `mech_showcase` speeds,
   failing-test list re-baselined on tip (ARCH §6), `cargo xtask` line count. **Hardness gate (stop if unresolved):**
   replace 6.0e9 with no literal. Law(steel).hardness today: mild steel 3·360 MPa = 1.08 GPa (`kit.rs:122`,
   `engineering.ron:40`) vs catalogue tool steel 6.0e9 Pa (`data/tools.ron:18-28`) vs granite mean ≈8.2 GPa (volume-mean of `data/geology/minerals.ron` over `rocks.ron:29-30`) ⇒ 0.25× gate = 2.06 GPa: mild fails granite, tool steel
   passes. If W3-1's steel value is mild, cam tests use limestone (mean ≈1.7 GPa, gate 0.42 GPa) and granite refusal
   is logged as a data gap for the lead.
1. **Sim transport.** `SawHit` gains `power_w` (filled where τ is computed, `work.rs:309`); delete redundant `at`
   (server reads `part.world_pos`, `mech_saw.rs:23-36`). Server ignores it yet. Test T6 (§5).
2. **Saw → contact.** Rewrite `advance_saw_cuts` as a contact builder in `mech_saw.rs` (helpers here; `mech.rs` at 394
   lines has no headroom): local frame via pose (+`align` when staged); feed = solid-material velocity at disc centre
   relative to blade centre, in-plane part; if feed·DT < clip resolution in `plane_slab` (1e-4 m) no material is
   presented — skip (stationary fact, no gameplay threshold); raycast along feed from `centre − feed·(R + bounds
   diag)`, require hit within R in-plane; `edge_dir = axis × into` (⇒ `into × edge = axis`, the disc plane; cf.
   `work.rs:189-190`); `Contact{Toothed{kerf: blade kerf, pitch: 0, length: 2R, tip_radius: 0}}` (pitch/tip unused by
   today's sizing `work.rs:188` — re-verify; if used, stop at gate), `hardness_pa`: steel law, `aim_dir`: feed,
   `energy_j`: `power_w·DT`, `impulse_n_s`: `τ·DT/R`} (drop impulse to 0 if W3-4 ignores it — grep at step 0).
   Crown/bounds guards, dust-merge heap, `commit_solid`, sever note preserved. Rewrite T1–T3 in the same commit.
3. **Cam → contact.** Replace `mech.rs:298-313`: impulse→velocity unchanged (free body first, ARCH §2 step 2); then
   blunt contact via the same helper: target solid (existing or staged), raycast from `at − dir·0.45` (fallback 0.8,
   cf. `contact_work.rs:241-243`) along impulse; `Contact{Blunt{tip_radius: ∛(3·m_hammer/(4π·ρ_steel))}`,
   `hardness_pa`: steel law, `aim_dir`: impulse dir, `energy_j`: `strike.energy`, `impulse_n_s`: `|strike.impulse|`}
   (spherical-head assumption stated in ADR; m from Cam part, ρ from steel law). Err ⇒ impulse only. Chip ⇒ W3-5
   flake/grit handling if landed, else grit `Bulk` via dust path (step-0 decision, W3-5 plan step 3).
4. **Delete leftovers.** `lay_sawdust` `Bulk` literal → `Bulk::of` if W3-0 landed (else keep fn, note dependency);
   unused imports (`mech_saw.rs:7`); prune allowlist (§4). If `mech_saw_tests.rs` (307 today) would pass 400, split
   cam tests + one-line mod at `world.rs:365` (reported).
5. **Close-out.** ADR addendum to ADR-0049 (`docs/adr/00XX-powered-contact.md`): Prior work — ADR-0049's deferred
   `plan_cut` routing, ADR-0048/`tool-work-calibration.md` u bands, Hlásková 164/86 MJ/m³ (`unified-matter-prior-work.md:243-246`); Measured-and-rejected — energy-gating the raw plane (two planners), sim-emitted `Contact` (no
   hit/law sim-side), disc-exact round extent (box ≤√2·R, deferred as in ADR-0049). Update `future-improvements.md:129` (partial; τ(material) remains), keep `:130`, add hammer-head data gap + patch-vs-chord limit.
   Report `cargo xtask` count before/after.

## 4. Deletion list

| Item | Location |
|---|---|
| `advance_saw_cuts` (raw `SolidCut::Plane` apply) | `world/mech_saw.rs:20-103` (apply `:73-79`) |
| `lay_sawdust` hand-built `Bulk` literal | `mech_saw.rs:110-117` (merge logic stays) |
| Cam magic energy/hardness + `break_item_with_hardness` call | `world/mech.rs:310-311` |
| `SawHit.at` (duplicate of part pose) | `mech_world/types.rs:228`, filled `work.rs:314` |
| `FaceSurface`/`SolidCut` imports in `mech_saw.rs` | `mech_saw.rs:7` (if unused after step 2) |

`break_item_with_hardness` itself is W3-5's deletion (`making.rs:76-146`); we remove its last mech
caller. Banned-words allowlist: line 132
(`mech_saw_tests.rs:powered_saw_refuses_a_crowned_felled_trunk_…`) disappears when T1 is renamed.
Lines 129–131 (`chop`, `felled`, `feller` imports, `mech_saw_tests.rs:5`) stay until W3-7 deletes
the crowned-part model. No new entries. Expected Δ ≈ −150 production lines; report xtask count.

## 5. Tests (machine/player-action outcomes; no assertion weakened)

Rewritten same-fact (mechanism changes, facts don't):

- T1 `a_spinning_disc_does_not_promote_a_part_still_carrying_its_crown` (was `:101`): crowned part fed to spinning
  disc 10× ⇒ still a tree part, no solid, body+laid mass ±1e-9 kg (ADR-0049 C5 fact).
- T2 `powered_saw_cuts_only_by_feeding_and_keeps_its_dust_in_one_heap` (name kept, `:169`): spruce rod r = 0.12 m
  (`:187-194`). Stationary 10 ticks ⇒ mass ±1e-9 kg. Fed through ⇒ ≥2 solids. Solids + dust = promoted ±1e-4 rel
  (existing tolerance; `removed_m3` is clip-exact). Dust heaps == 1. Through `step()` + crank/belt, not the deleted
  fn.
- T3 `disc_removes_only_what_its_power_pays_for`: rod above, blade R = 0.18 m, fixture ω = 60 rad/s (tip 10.8 m/s), τ
  = 14·0.18 = 2.52 N·m ⇒ P = 151 W; feed 0.05 m/s × 120 ticks (E = 302 J): implied u = E/V_removed ∈ [5,170] MJ/m³ —
  power circular saw 5–35 and hand gross 40–150 (`tool-work-calibration.md:189-191`), Hlásková beech 164/86
  (`unified-matter-prior-work.md:245-246`). Fast feed 0.5 m/s: V/tick ≤ E_tick/5 MJ/m³ (no free material).
- T4 `trip_hammer_chips_rock_by_its_drop_energy`: showcase cam (15 kg, lift 0.34 m, arm 0.72 m;
  `mech_showcase.rs:103-109`): E_drop ≤ 15·9.81·0.34 ≈ 50 J, j ≈ 39 N·s. On limestone/granite block
  (`mech_showcase.rs:111` pattern): ≥2 strikes ⇒ lost mass == grit/flake ±1e-9 rel; gate arithmetic from `law()`
  values read in-test. Sim fact unchanged: `trip_hammer_cam_delivers_periodic_drop_impulses`
  (`mech_world/tests.rs:266`).
- T5 `trip_hammer_only_pushes_timber`: same cam on spruce rod ⇒ mass ±1e-9 kg (Blunt-on-wood Err, `work.rs:224-226`);
  downward velocity gained, order j/m (sign + tolerance stated in test).
- T6 `saw_hit_carries_blade_power` (sim): cranked blade + timber probe ⇒ `power_w = |ω|·14·radius`; below
  `SAW_MIN_OMEGA` ⇒ no hit.
- Regression (before/after): `mech_parts_survive_a_save_load`, `mech_showcase_spins_…_and_runs_saw`
  (`mech_tests.rs:82`, saw >2.3× rotor), `save::mech_tests`. No `--play-bench` mech scene exists (grep `play/`);
  evidence = these suites + wall-times; interactive `--mech` (station 3 feed, station 1 hammer) is not agent-verifiable — lead playtest.
- If W3-0 landed: disc groove survives save/load bit-identical (ADR-0049 limit, `future-improvements.md:131`).

## 6. Risks and early detection

- **Perf:** raycast+clip only for emitted hits (probes pre-filtered 3 m + timber, `mech.rs:217-241`); `commit_solid`
  rebuild per changed tick is today's cost. Detect: T2 wall-time, showcase 180-tick step. Budget: no per-tick work
  when nothing is fed.
- **Determinism:** f64 only; probe order = body index order; `HashSet` at `mech.rs:201` is membership-only, unchanged.
  Server-only caller ⇒ client/server cut identity by construction.
- **Save/protocol:** none expected — `SawHit` is runtime output (not in the `MECH` snapshot,
  `mech_world/persist.rs:12`), `MechSpec` unchanged. If step-0 hardness demands a new `MechSpec` field: stop; lead
  renumbers (vs solid-bugs 39/W3-3).
- **File limits:** `mech.rs` 394, `mech_saw_tests.rs` 307 today — helpers in `mech_saw.rs`, split per step 4.
- **Intended slowdown:** raw plane severed in one pass at any power; energy cutting at low ω takes minutes on Ø0.24 m
  spruce (u·V ≈ 60 MJ/m³ × 1.8e-4 m³ ≈ 10.8 kJ). Detect unwanted stall via showcase speed assertions staying green.
- **Near-miss:** sim engagement test (`work.rs:308`) over-emits; server raycast + in-disc check is the gate. Test:
  timber beside disc plane ⇒ zero removal.
- **W3-5 overlap:** both touch the cam site. Either merge order must compile (W3-5 first ⇒ its interim magic call
  replaced at step 3; W3-6 first ⇒ W3-5 re-points to this helper). Decide at step 0, record in AGENT_REPORT.

## 7. Dependencies on in-flight branches

Verified by `git diff g3...<branch>` at plan time; step 0 re-verifies:

- **W3-4 `tools-items` (hard):** `apply_contact(&mut SolidBody, &MatterLaw, SolidHit, &Contact) ->
  Result<WorkOutcome{kind, removed_m3, cut, wear_m3}, &'static str>`, `Contact{profile, hardness_pa, edge_dir,
  aim_dir, energy_j, impulse_n_s}` (W3-4 plan §3.6/§7), ADR-0048 sizing retained inside. Absent on this tip (grep-verified) — we are its first non-hand caller; fields freeze there.
- **W3-1 `matter-law` (hard, via W3-4):** `Densities::law(id)`, `MatterLaw` hardness/density/cutting names,
  `WorkMaterial::wood/stone` deleted, steel-hardness value (step-0 gate). Today `agent/w3-matter-law` = merged solid-bugs base only, no `law()`.
- **W3-0 `shape-truth` / `agent/solid-bugs` (hard):** staged `ensure_solid -> (SolidBody, align)` + pending consumed
  at commit, oriented `PlaneExtent`, `Bulk::of(material, mass, temperature_k)` (ARCH §1.4; if absent keep literal,
  note it), `SOLI` section for T2 round-trip. Both tips currently carry the same solid-bugs merge.
- **W3-5 `stone-chip` (parallel, cam only):** flake/grit outcome handling + `break_item_with_hardness` deletion timing
  (§6). Saw dust stays merge-heap.
- **W3-2 `bond-graph` (soft):** only `commit_solid(id, solid) -> usize` semantics assumed; re-grep at step 0.
- **None assumed:** `agent/strike-timing`, `agent/w3-dead-delete`, `agent/w3-hand-feel` (no commits beyond `g3` at
  plan time), `agent/one-tree-look`, `agent/failing-tests` — none touch mech files. Re-baseline failures at step 0
  regardless (ARCH §6).
- **Ownership exceptions (minimal-touch, reported):** `sim/src/mech_world/types.rs` + `work.rs` (step 1, ~10 lines);
  `world.rs` mod line only if tests split. All else in `mech_saw.rs`, `mech.rs` strike block, and their tests.
