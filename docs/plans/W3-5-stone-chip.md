# W3-5 `stone-chip` — implementation plan (ARCHITECTURE.md §5 row)

Row: ARCHITECTURE.md §5 W3-5 (after W3-4 `tools-items`); audit merge 1. Owns: server
`world/contact_work.rs` (gate), `world/making.rs`; `sim/src/making.rs`. Line numbers are this
tip (`483a213`); step 0 re-maps them — prerequisites are still in flight (see §7).

## 1. Goal

- Player strikes a chert core with a basalt hammerstone and a usable flake comes off at the
  struck face, the core keeps a worked face (no more uniform shrink); granite crumbles to grit;
  a soft wooden stick only bruises it. Mass is conserved to 1e-9 every blow.
- Becomes one: stone goes through the same `apply_contact → SolidBody::apply → commit_solid`
  path as wood. The wood gate, the server hardness branch and `sim::knap` shrink logic die.
- Flake = removed component spawned as its own solid; grit = `Bulk` of the same removed mass.

## 2. Current code map (grep-verified)

Sim:
- `making::knap(piece,breaks,energy)` — `sim/src/making.rs:51-96`: crack area
  `0.005·E/G_c` (`INTO_CRACKS:26`), flake `L×0.8L×0.2L`, `L≤0.6·longest`, volume `≤core/3`,
  `SMALLEST_FLAKE 5mm:28` else `None`, crumbles if `grain>0.1·thickness:67`, shrinks the whole
  `Piece` by uniform `scaled():98-108`, sets `Edge{FLAKE_ANGLE 30°:30, CORE_ANGLE 70°:31,
  radius≥grain/2}`. `Broken::{Flake,Grit}:42-47`. Only prod caller: server `making.rs:100`.
- `plan_cut` Chip — `sim/src/solid/work.rs:161-185`: unreachable server-side. Hardness gate
  `tool.hardness < 0.25·mat.hardness → Err` (`:164`); depth `0.6·(E/σ_c)^⅓` clamp 8 cm
  (`CHIP_DEPTH_FACTOR`, `work/calibration.rs:79`); `SolidCut::Plane{kerf:1mm, extent:(p,span)}`.
- `WorkMaterial::stone(hardness,strength)` — `work.rs:36-43` (deleted by W3-1; §7).

Server:
- Wood gate — `world/contact_work.rs:218-231`: solid has grain, or felled part, or loose *wood*
  piece; else `None`. Material hard-coded `WorkMaterial::wood(across):260` (fallback 4.0e6).
  Chip handling exists only as the note `"chipped":300`; removed mass → `lay_wood_chips:307`
  (hand-built `Bulk`, magic 288.15K/0.03/0.35ρ) for every kind.
- Fallback — `world/strikes.rs:246-249`: `contact_body → None` ⇒ `broken_by` ⇒
  `break_item_with_hardness` (`world/making.rs:76-146`): requires `Item::Piece` +
  `Densities::breaks`, duplicates the hardness branch with `HARDNESS_RATIO=0.25`
  (`contact_work.rs:20-22`, used `making.rs:93`), calls `knap`, replaces the core entity
  (laid if `≤LAID_LARGEST` else re-bodied `:112-124`), lays flake/grit at `at+side·0.12:138`.
- Cam caller — `world/mech.rs:311`: `break_item_with_hardness(None, target,
  0.5·j²/15.0, 6.0e9)` (discards `CamStrike.energy`, `mech_world/types.rs:212-218`). W3-6 owns
  this file (§7 gate).
- Reusable machinery: `ensure_solid` Case 2 already promotes non-wood `Piece` (Lump/Ball/Block,
  grain `None`) — `world/solids.rs:178-264`, but drops `piece.edge`; `commit_solid:270` (1 comp
  in place, ≥2 fragments via `add_unlifted(body_for_solid)` `:313-325`); `CutResult.removed_volume`
  exact (`sim/src/solid/ops.rs:11-18,122`); `body_for_solid` `solids.rs:31`.
- Data: chert Gc 32 J/m², grain 0.01 mm, σc 300 MPa; granite Gc 45, grain 3 mm, σc 200 MPa;
  basalt Gc 57, grain 0.2 mm (`data/geology/rocks.ron:29,33,86`); hardness = volume-mean of
  minerals (`sim/src/dig.rs:67`, via `Densities::hardness` `kit.rs:118-123`): chert ≈11 GPa,
  basalt ≈7 GPa, spruce stick 3.5e7 Pa (today's stub).
- Tests today: `sim/src/making/tests.rs:36-71` (knap facts), `:223-251` (word from edge);
  `world/making_tests.rs:92-112` (server strike, mass+edges), `:196-260` (bind the flake);
  scene `play/toolmaking.rs:158-189` (4 players, `client_work≤7` while striking).

## 3. Design (pinned; numbers from first principles + existing calibration)

Sizing inside the Chip branch of `apply_contact` (W3-4 extracts it; §7), law-driven:
`A_new = CRACK_SHARE·E/G_c(law)` with `CRACK_SHARE=0.005` (today's `INTO_CRACKS`, calibrated:
20 J on chert ⇒ ~4 cm experimental flake, `making.rs:23-25`); `L=√(A_new/1.6)` (two faces
L×0.8L), capped by `0.6·`solid longest bounds extent and by the solid's span along `edge_dir`
(wedge `engaged` logic, `work.rs:348-352`); `t=0.2L`; target volume `V=(π/6)·L·0.8L·t`, then
scaled down by `cbrt` if `(2·0.5L)²·t > V_solid/3` (today's ⅓ cap, `making.rs:61-65`).
Cut: `Plane{point: hit+into·0.4t, normal: into+0.55·across (as today), kerf: t,
extent:(point, extent_r)}` with `extent_r=CHIP_EXTENT_FACTOR·L/2` fitted once (below).
Hardness: one gate, in sim only — refuse iff `Contact.hardness_pa <
CHIP_HARDNESS_RATIO·law.hardness`, ratio 0.25 as a named calibration constant
(`work/calibration.rs`, with the existing evidence comment). The server decides nothing.
Crumble (server, owns): `grain(law) > 0.1·t` ⇒ removed mass becomes grit `Bulk`;
else spawn the flake. Grain from `law` if W3-1 carries it, else `Densities::breaks` (§7 gate).
Spawn (server `contact_work.rs`, next to `lay_wood_chips`): flake = `SolidBase::Lump` solid
whose measured cell volume equals `removed_m3` (build unit lump, scale half-extents by
`det::cbrt(removed/unit_volume)` once — replayable on any tip, mass exact by construction),
at `hit_world + normal_world·(flake_half_thickness+0.01) + side·0.05`, basis
`(edge, across, normal)` frames, velocity/spin inherited at the hit (fragment law,
`solids.rs:319-320`), via `body_for_solid`+`add_unlifted`, inserted in `solids.bodies`.
Edges: set flake `Edge{30°, L, max(grain/2,1e-9)}` and core `Edge{70°, min(old+L, rim), …}`
(`rim=π·0.5·(bounds_x+bounds_y)`, today's formula `making.rs:69-75`) through the tip's edge
carriage (§7 gate — if none exists, stop and escalate; do not add a server sidecar map).

## 4. Steps (each commits alone, `cargo xtask fast` green over step-0 baseline)

0. **Start gate (no code).** Branch from merged W3-4 (+W3-1, W3-0) tip. Re-grep: `apply_contact`
   signature/`Contact.hardness_pa` (W3-4 plan §3.6), `Densities::law` + `MatterLaw` field names
   for hardness/fracture-energy/grain, edge carriage on `SolidBody`/`Piece.edited`, `Bulk::of`.
   Record baselines: `--play-bench knap --seconds 6` output, `toolmaking` test, failing-test
   list (16 known at `7571bdc`, `status.md:23`), `cargo xtask` line count. Decide mech-cam
   (§2): if W3-6 landed, nothing; else lead-approved one-site swap in step 3. Gate fail ⇒ stop.
1. **Sim sizing.** Rewrite Chip branch per §3 (+ calibration constants; delete
   `CHIP_DEPTH_FACTOR`). Rewrite `work_tests2.rs:55-91` (encodes the old depth law) and
   un-ignore/adapt `law2_tests.rs:299-349`. Game behaviour unchanged (gate still closed).
2. **Server generic path.** Delete the wood gate (`contact_work.rs:218-231`): workable =
   solid entity, felled part, or loose `Item::Piece` hollow-checked (`inside.is_empty() &&
   wall==0`, any material — containers stay unworked, ARCH §1.4). Material from `law()`.
   Chip outcome ⇒ §3 spawn/grit + notes (`"a flake came off: …"` / `"it crumbled: … g"` —
   today's strings, `making.rs:128,132`). Remove the `strikes.rs:246-249` fallback arm
   (minimal touch, W3-4 owns that file; `Some(0.0)` refusal path already notes + wears).
   Rewrite `making_tests.rs:92` test (§6 T5). `knap` now unreachable except mech cam.
3. **Delete the old path.** `sim::knap`+`Broken`+`scaled`+`SHARPEST` move-out (§5);
   server `broken_by`/`break_item_with_hardness`; `HARDNESS_RATIO`; mech cam one-site swap
   to the same contact helper (`at`+impulse dir+`CamStrike.energy`, W3-6 re-parameterises);
   prune banned-words allowlist (§5). Rewrite `making/tests.rs` knap facts (§6).
4. **Close-out.** ADR addendum `docs/adr/0063-stone-chip.md` (Prior work: ADR-0030 calibration,
   ADR-0048 integrals, Dibble & Pelcin 1995 geometry-dominance; Measured-and-rejected:
   radius-capture of removed cells — needs `ops.rs` outside owns and no field in ARCH §2's
   `WorkOutcome`; old `0.6·(E/σc)^⅓` depth law — 20 J ⇒ 2.4 mm/≈0.1 g vs measured ~4 cm flake).
   `docs/future-improvements.md`: EPA/platform-thickness geometry not modelled (energy-scaled
   share remains), flagged estimate per ARCH §6 Q4 values.

## 5. Deletion list

| Item | Location | Notes |
|---|---|---|
| `knap()`, `Broken`, `scaled()` | `sim/src/making.rs:51-96,42-47,98-108` | constants `INTO_CRACKS/SMALLEST_FLAKE` move to `calibration.rs` renamed; `FLAKE_ANGLE/CORE_ANGLE/SHARPEST` stay in `making.rs` as edge definitions |
| `break_item_with_hardness`, `broken_by` | `world/making.rs:76-146,31-41` | `CONTACT:14`, `strip/bind` stay |
| `HARDNESS_RATIO` | `world/contact_work.rs:20-22` | sole user `making.rs:93` |
| wood gate → any-material gate | `contact_work.rs:218-231` | incl. `is_wood` material branch `:254-260` |
| strikes fallback arm | `world/strikes.rs:246-249` | minimal-touch (W3-4 owns) |
| cam magic energy/hardness | `world/mech.rs:310-311` | minimal-touch (W3-6 owns; step-0 gate) |
| `CHIP_DEPTH_FACTOR` | `calibration.rs:79`, use `work.rs:170` | replaced by §3 sizing |
| test helper `mass(Broken)`, `CHERT/GRANITE` consts | `sim/src/making/tests.rs:28-33,9-16` | facts move to §6 T1–T3 |

Banned-words allowlist lines that disappear: `world/making.rs:knap` (:74),
`world/making_tests.rs:a_hammerstones_blow_knaps_…` (:76, test renamed),
`sim/src/making.rs:knap` (:101), `sim/src/making/tests.rs:a_hard_blow_knaps_…` (:102) and
`:knap` (:105). All other knap/lumber entries (play scenes, `play_scripts`) stay — not owned.
Expected Δ ≈ −100…−200 production lines (ARCH −200; flake-spawn helper is new, §3);
report `cargo xtask` count before/after per wave rules.

## 6. Tests (LAWS 12: player actions + exact energies; nothing weakened silently)

- T1 `chip_sizing_from_fracture_energy` (sim, replaces `work_tests2:55`): chert law clicks
  (Gc 32 J/m², σc 300 MPa, law hardness), E=20 J, hard striker — removed volume in
  2.3e-6…1.8e-5 m³ ⇔ L 3…6 cm (`V=0.0838L³`, band = old test's; source `making.rs:24`).
  Old assertions (`span/1.4=0.6(E/σ)^⅓`, 8000 J) rewritten: at 8000 J caps bind —
  `removed ≤ V/3`, still one component. Reason in test comment (ADR-0048 addendum).
- T2 `invented_stone_fracture_energy_reaches_the_chip_plan` (un-ignored `law2_tests:300`):
  invented stones Gc 38 vs 80 J/m², E=40 J, striker 1.5× hardness ⇒ tougher span < plain span.
- T3 `invented_stone_chips_under_a_hard_striker_only` (`law2_tests:231`, via `law()`):
  invented hardness 8.2 GPa — 12 GPa ok, 3 GPa ok, 1.5 GPa refused (threshold 0.25·8.2=2.05).
- T4 `a_weak_blow_moves_almost_nothing` (replaces `a_weak_blow_only_bruises`): E=0.05 J chert
  ⇒ `removed < 1e-9 m³` (<3 µg; old law returned `None`, §3 gives L≈2.2 mm). Fact kept, form new.
- T5 server `a_hammerstones_blow_takes_a_flake_off_a_chert_core_and_loses_no_mass` (rename of
  `making_tests:92`): basalt hammer, `Command::Strike` — core entity survives as solid, flake
  exists (longest extent 2…7 cm: collision E is indirect, `strikes.rs:238`; mass 1…100 g),
  flake+core(+pockets) mass = before ±1e-9 rel (`items_mass` extended with `solids.bodies`).
- T6 server granite: same blow ⇒ grit `Bulk` laid, mass 1…100 g (Gc 45 ⇒ L≈3.7 cm at 20 J),
  no flake, `core_mass_before−after == grit_mass` ±1e-9 rel, core edge stays `None`.
- T7 server soft stick: spruce stick on chert ⇒ core mass *bit-equal*, nothing spawned,
  note contains `"too soft"` (`work.rs:165`).
- T8 repeated blows shape locally: 3 hammer blows ⇒ core mass down 3…20%, struck-face
  raycast recessed ≥2 mm cumulative (uniform shrink cannot pass this), cells ≤48.
- T9 `every_player_makes_a_tool_and_digs_with_it` (toolmaking scene, unchanged assertions:
  made=4, blows≥24, knapping client work ≤7) + flake binds (rewritten `making_tests:196`
  discovery per tip's solid-flake workflow). Before/after `--play-bench knap --seconds 6`
  (row proof: mass conserved line from T5/T6, frame p50/p95 recorded, ≤10% regression);
  `--play-bench fell` unchanged (wood regression check via `contact_work_tests` too).

## 7. Dependencies (brief §7) and risks (brief §6)

Hard deps (verify at step 0; tips today hold only the merged `solid-bugs` base):
- **W3-1 `matter-law`:** `Densities::law(id)->Option<MatterLaw>` (`kit.rs` facade, ARCH §1.2);
  fields for hardness (Pa), isotropic fracture energy (J/m²), grain size (m) — confirm names,
  `WorkMaterial::wood/stone` deleted. Fallback if grain absent: `Densities::breaks` (`kit.rs:94`).
- **W3-4 `tools-items`:** `apply_contact(&mut SolidBody,&MatterLaw,SolidHit,&Contact)
  ->Result<WorkOutcome{kind,removed_m3,cut,wear_m3},&str>`, `Contact{…,hardness_pa,…}`
  (its plan §3.6); held head is sole striker source (today's fallbacks 3.5e7/1e7 die there).
- **W3-0 `shape-truth`:** flake/core as `Shape::Cells` solids saved in `SOLI` (without it a
  spawned flake is the orphan-hull bug); `Piece.edited`/`Piece::solid_body()` for pocketing a
  chipped core; `Bulk::of(material,mass,temperature_k)` for grit (§3 uses it if present).
- **Edge carriage (gate):** flake/core `Edge` must survive pocket/hands/save on the tip
  (today `ensure_solid` drops it, `solids.rs:255`). Missing ⇒ stop, escalate to lead.
- **W3-6 `powered-contact` (parallel):** owns `mech.rs`; cam swap is the only overlap —
  sequence or minimal-touch per step-0 decision; W3-6 deletes the interim call.
- `agent/strike-timing`, `agent/failing-tests`, `agent/solid-bugs`: no API assumed beyond
  `blow()` timing/`apply` signatures; re-baseline failure list at step 0, diff at the end.

Risks: awake flake body per blow ⇒ knap/toolmaking perf (detect step 2: T9 + bench p95;
mitigation is escalating, not silently laying it); spawn overlap (offset along normal, T5
asserts settled separation); determinism (all sizing from `volume()`/bounds + `det::cbrt`,
no map iteration — `solids.bodies` is `BTreeMap`); save/protocol: none expected (flake is an
ordinary solid; any `Edge` wire change belongs to its owning branch's bump); file limits
(`contact_work.rs` 389 lines today — chip helper may need its own module file, split don't grow).
