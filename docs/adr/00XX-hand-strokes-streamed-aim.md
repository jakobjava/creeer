# ADR-00XX: Hand-work contacts — streamed aim, dragged saw + pushed wedge (research §4 step 6)

- **Status:** Implemented on `agent/g3-hand-strokes` (2026-12-15); number
  assigned at merge (ADR-00XX).
- **Authority:** `LAWS.md` laws 5, 6, 7, 8, 11, 12; `docs/research/g3-drafting-jig.md`
  §1.6, §3.1, §3.3, §3.6, §3.7, §4 step 6, §6 risk 2;
  `docs/milestones/g3-plan.md` "Decided with the user (2026-12-12)" (no
  prebuilt parts, real-time physics, cuts stay ordinary contacts, no new
  player action, no HUD numbers); ADR-0046 (one contact path), ADR-0048
  (sizing calibration), ADR-0049 addendum (powered contacts), ADR-0053
  (client never predicts the cut), ADR-0089 (marks; this lifts its
  press-drag and bearing-down-scratch deferrals). Lead decision
  (`creeer-agents/orch/tracks/drafting-bench/plan.md`, via the task brief):
  step 6 uses the **streamed aim**; build the transport **once** — scribe
  drags here and auger turns (step 7) reuse it.

## Prior work

- The research (§4 step 6, §3.1) specifies the shape and it is followed
  almost literally: while Use is held with a toothed/wedge tool engaged,
  the client streams aim per tick; the server turns travel since the last
  tick into one `Contact` per tick through the existing `apply_contact`,
  exactly as the powered saw's per-tick contacts (`mech_saw.rs`,
  ADR-0049 addendum) already do. The powered blade is the in-tree template
  of "a motion source emits contacts"; this slice generalises it (below)
  rather than copying it.
- Specific cutting energies: `docs/research/tool-work-calibration.md`
  (step-0 calibration, merged): spruce C24 `u_saw = 83 MJ/m³` gross
  hand-sawing (`(100/3)·f_c,90`), `u_bore = 21 MJ/m³`. Human sustained
  power figures: hand-sawing 25–75 W, hand-pushed paring 10–30 W
  (research §1.6, same human engine as the ADR-0045 crank at 180 W peak /
  40 N·m stall).
- Games surveyed in the research §2 (Vintage Story's grid minigame,
  KCD's timing windows, Hardspace's preview lines) are all refused by
  LAWS 6–8; nothing from them transfers beyond "close work deserves a
  readable framing", which the merged bench stance already provides.
  This slice changes no camera and no aim logic: the stream carries the
  same `Target` the discrete Strike carries, from both the walking and
  bench cameras (`planet_aim::aimed_now`, one aim path).
- Transport precedent in-tree: avatar input is already a per-tick
  reliable stream with per-session server state (`steer`). The drag
  stream reuses that shape (one command per tick while held) at similar
  size (measured below), not a new channel.

## Context (remapped on this base)

Start gate, verified before any code: the g3-marks merge is an ancestor
(`ce38c888`, plus its seam commits). Save `VERSION` **32**
(`crates/creeer_sim/src/save.rs:123`) — unchanged by this slice (cuts and
marks already replicate/save; drag-session state is ephemeral, never
saved). Protocol `PROTOCOL_VERSION` **55** at branch start; this slice
takes the next free number, **56**, and the next free `Command` tag,
**34** (tags 0–33 are assigned; 28/29 were never assigned and stay
unused).

Today's cadence (re-mapped, not assumed):

- Client: `Action::Use` press → `PlanetView::use_tool`
  (`planet_view.rs`) → one `Command::Strike` per swing cycle; holding
  repeats swings (`swing_held` + `ready_to_swing`). There is no held-Use
  aim stream anywhere.
- Server: `Command::Strike` → `strikes::strike` locks the head
  (`LockedHead`: profile, hardness, material, mark style) → the blow
  falls in `blows_fall` → `world/contact_work.rs::work_body` raycasts,
  intercepts marker points to `lay_mark_contact`, else builds a
  `Contact` and calls `apply_contact` (`creeer_sim/src/solid/work.rs`),
  whose sizing (`work/sizing.rs::plan`) is the only cut planner.
- Powered: `mech_saw.rs::powered_contact` duplicates the
  raycast → `apply_contact` → dust → `commit_solid` pipeline with a
  hardened-steel head and a 0.1 g dust threshold.

Two brief assumptions did not survive the remap, and the design follows
the tree instead (recorded here so the lead can see both):

1. **There is no `u_chisel` in pack data.** Step-0 calibration shipped
   `u_saw`/`u_bore` only (`MatterLaw` has no chisel field); a pushed
   wedge's energy law is the wedge-driving integral already in sizing
   (`W(p) = σ̄·m_r·L_eng·(tan(θ/2)+μ)·p²`). The drag energy law below is
   that integral's derivative, so paring inherits the identical numbers
   as a struck wedge — one law, no new constant, no new law field.
2. **There is no chisel catalogue row** in `data/tools.ron` (rows are
   axe, adze, drawknife, …; the scribe/awl rows 22–23 came with marks).
   A "pushed chisel" is a `Wedge` profile at a low angle; the stroke law
   is profile-generic, so the tests push the shipped adze (35°, 90 mm
   edge) and spokeshave (28°) as the wedge stand-ins. Adding a chisel
   content row is not this slice's file list and not needed to prove
   the physics; it is data work for whoever ships the chisel item.

## Decision

1. **Transport (generic, built once).** `Command::DragAim { target:
   Target, held: bool }` (tag 34, protocol 56): while Use is held with a
   tool in hand aimed at a body, the client sends the frame's aim
   `Target` each tick, and one `held: false` on release. The shape is
   deliberately the auger step's future shape (a per-tick aim stream
   keyed by player, not by tool): nothing in it names a saw, a wedge or
   a rotation. The server keeps per-avatar drag-session state
   (`world/drag.rs`): the `LockedHead` locked at engagement, the piece,
   the last aim point and arrival tick, a travel accumulator (last aim),
   and the last wedge bite depth. A session is **ended** (state dropped,
   no contact) by: release (`held: false`), tool swap (the held entity
   differs from the locked one at any arrival/emission — a swapped tool
   starts a fresh session at zero travel, never inherits the stroke),
   the tool leaving the hands, the aim leaving reach, or staleness
   (no aim for 30 ticks = 0.5 s at 60 Hz: a dropped stream ends cleanly,
   and the next aim starts a new session whose first tick carries no
   travel). Non-finite aims are refused at the command boundary and
   never stored. At most one contact is emitted per player per tick,
   only on ticks an aim arrived (travel is measured between successive
   arrived aims, so a silent client's hand cannot drag in absentia).
   Round 1: client and server agree on engagement before any strike
   is suppressed — one shared predicate (`items::engages_drag`:
   marker/toothed/wedge) judged server-side and replicated as the
   minimum fact `ItemLook::drag_engages` (the client's `Part` data
   carries no profile; protocol stays 56, field appended pre-merge).
   The client streams only for engaging heads on `Kind::Solid`
   targets, paced to ≤1 aim per server tick and only on aim change.
2. **Stroke energy (the travel-energy entry).** One sim-side helper,
   `solid::work::stroke_energy(law, profile, friction, engaged_m,
   edge_span_m, travel_m, arm_n) -> J`, beside the sizing it feeds:
   - *Toothed:* `F_resist = u_saw · kerf · depth_engaged` (J/m³ · m · m
     = N; research §4 step 6), `depth_engaged` = kerf depth at the hit
     (entry side minus hit, along `into`, from the solid's bounds),
     floored at one tooth pitch (the teeth in the wood on first
     contact). `E = min(F_resist, F_arm) · travel`.
   - *Wedge:* `F_resist = 2·σ̄·m_r·L_eng·(tan(θ/2)+μ)·bite` — the
     derivative of sizing's own driving integral (`σ̄` from the law's
     `f_c_perp × SEVER_PRESSURE_RATIO`, `m_r` the dullness law,
     `L_eng` the engaged edge length), with `bite` the current bite
     depth (the session's last wedge outcome; floored at this tick's
     travel so a first press bites). Same `E` form.
   - `F_arm` is the hands' strength through the existing carry law
     (`creeer_sim::carry::STRENGTH`, 575 N — the one grip model's
     strength): when resistance exceeds what the arms can push, the
     delivered energy is the arm's force times the hand's travel and
     order (kerf advance per stroke, groove depth per push) emerges
     slower — feed rate is never scripted. Auger and plain-blunt
     profiles engage no session here (step 7 and the peel path own
     them; the transport admits them later without a wire change).
   Travel is the aim's displacement since the previous tick projected
   perpendicular to `into` (the surface tangent), measured in the
   workpiece frame (a settling workpiece otherwise skews the world
   delta — measured 22° kerf yaw from one settle pop). The contact
   edge axis is the travel direction for both profiles (round 1,
   item 3: the cut plane follows the hand, never a grain/`blade_turned`
   rule): a saw travels along its blade; a pushed wedge's edge lies
   along its push, so sizing's own grain response emerges from that
   edge — along-grain pushes cleave along the travel line, across-
   grain pushes notch along it (both pinned in tests). The contact
   itself is the existing `Contact` struct through the existing
   `apply_contact`: no second cut path, no drag law in sizing. The
   engaged entry normal is keyed by piece with a named 45° cone
   (`ENTRY_FACE_COS = √2/2`, the geometric midpoint between slot
   floor 0° and slot wall 90°), refreshed only within the cone on
   the same piece; a piece switch resets it like travel.
3. **One emission helper.** `mech_saw.rs::powered_contact`'s pipeline
   (own the solid, raycast, `apply_contact`, lay removed matter by the
   cut, commit) is extracted to `emit_contact`, returning the outcome
   (count, removed volume, wear, cut). The powered saw/cam keep their
   wrapper (hardened-steel head, heap dust, 0.1 g threshold); a hand
   stroke calls the same helper with the locked head's material and a
   zero dust threshold (removed matter is laid whole however small, as
   `work_body` lays struck chips). Hand-only extras stay at the call
   site: head wear charged to the locked item, the session's bite
   tracking. Marker (scribe) strokes do not call it — a mark contact
   removes nothing by definition (ADR-0089) and feeds the unchanged
   `lay_mark_contact`. Round 1 (item 5): `work_body` itself now emits
   through the same helper (`Dust::None` — its flake/grit/bark laying
   switch stays hand-side, keyed on the emitted cut as before); the
   two pipelines are one. A compound-pose ordering bug this surfaced
   (pose resolved after taking the piece solid out read `None` and
   the contact silently missed) is fixed by resolving the piece pose
   before the take.
4. **Scribe drag.** A marker point's streamed aims resolve a hit exactly
   as `work_body` does (the hit-finding is extracted to one helper both
   use) and call `lay_mark_contact` — successive ticks join through
   `lay_mark`'s coalescing, cap and refusal rules as they stand. A
   fresh session (or piece switch) lays a dot first (`fresh`), never a
   connector from the previous stroke's end (round 1, item 4).
5. **Bearing-down scratch: deferred, with measured evidence.** Sizing
   honestly plans the groove: one slow tick (travel 0.1 mm) prices
   `E = 2·denom·bite·travel` with `bite = travel`, so
   `depth = √(0.28·E/denom) ≈ 0.75·travel ≈ 0.075 mm ≤ 0.1 mm` — but
   the clip then culls the removal below `MIN_CELL_VOL`, so
   `apply_contact` returns `changed = false` and no groove
   materialises (pinned in `work_tests8`:
   `a_scratch_sized_wedge_is_culled_below_cell_resolution`). The
   player-facing half ships as far as physics allows today: a slow
   knife drag never gouges past the scratch band and moves no matter
   (server test). A sub-cell dent form in the clip is the remaining
   work (future-improvements). It is a shallow wedge groove question,
   not the sizing's bark-`Peel` variant (that branch needs a bark face).
6. **Client.** While walking (bench stance included — same `aimed_now`)
   with Use held, the client streams `DragAim` only when the held head
   engages (replicated predicate, decision 1) on a solid target, paced
   to ≤1 aim per server tick on aim change, and suppresses the discrete
   repeat-swing only on those engaged ticks (the press swing still
   lands once, starting the kerf/mark); releasing Use sends
   `held: false` at once and resets pacing. No cut is predicted
   (ADR-0053): the client sends aims only — sound/dust prediction for a
   stroke rides the existing swing feedback of the press, and per-tick
   stroke sound synthesis is recorded as a limit below.

## Bands (derived before coding, from pack data)

Spruce C24 (the tests' slab): `u_saw` 83 MJ/m³ (`engineering.ron`
row, step-0 calibration), kerf (bow saw) 2.2 mm, pitch 8 mm,
`f_c_perp` 2.5 MPa → `σ̄ = 8.0 MPa`; `F_arm` = 575 N.

- **Saw drag** (test 1: 0.4 m at 8 mm/tick through 52 mm): resistance at
  the pitch floor alone is `83e6 · 0.0022 · 0.008 ≈ 1461 N > F_arm`, so
  every tick is arm-capped: `E_tick = 575 · 0.008 = 4.6 J`,
  `reach = √(E/(u·kerf)) ≈ 5.0 mm` of kerf depth per tick from the hit
  (sizing's own patch law), through 52 mm after ≈11 ticks (≈90 mm of
  travel), after which the blade rides the slot and removal stops.
  Removed volume ≈ `kerf · thickness · cut_length` with `cut_length`
  the patch-clipped extent along the edge (path 0.4 m, slab 0.44 m,
  patch half-width 0.25 m) → asserted band `[2.2e-5, 6.5e-5] m³`
  (geometric centre `0.0022 · 0.052 · 0.40 ≈ 4.6e-5`), mass ledger
  exact (slab + laid dust = start), dust = removed mass.
- **Backward drag** (test 2): `WorkingEnd::Toothed { kerf, pitch,
  length, tip }` carries **no rake/direction datum** — the pack models
  teeth as symmetric, so a reversed stroke cuts at the same law.
  Asserted: backward removed volume in the same band. Modelling a
  one-way rake needs a teeth-direction datum in the item data first
  (deferred below); inventing it here would be content, not physics.
- **Wedge push** (test 4: adze, 35°, 90 mm edge; `m_r` 1.21 at its
  20 µm tip, `μ` steel/spruce ≈ 0.3 from the pack table):
  `denom = σ̄·m_r·L_eng·(tan 17.5° + μ) ≈ 570 kN/m` (per unit depth²);
  arm-capped `E_tick = 4.6 J` → one tick's bite ≈1.5 mm. Round 1
  corrected claim: successive ticks ride the groove floor, so a
  sustained push trenches (depth accumulates ≈1.5 mm/tick at a
  point, as repeated blows into a notch do) — asserted as a real
  trench (≥4 mm) with the ledger exact, while the item-3 test pins
  the channel staying on the travel line. (There is no `u_chisel`
  band to assert against — see Context; this integral *is* the wedge
  energy law, and the stroke energy feeds it unchanged.)
- **Slow scratch** (test 5b: spokeshave, 0.1 mm/tick): sizing plans
  `depth ≈ 0.75 · travel ≈ 0.075 mm`, but the clip culls it (below) —
  asserted as planned-depth-≤0.1 mm + culled-to-nothing in the sim,
  and never-gouges-past-the-band through the player stream.

## Perf (measured, test 7) — ESCALATED (round 1, item 2)

LAWS 11's gate is **not met** on the representative scene; the test
asserts worst-tick ≤5 ms over every tick (first included, no median,
no skipping) and **fails** — this section is the escalation record
the brief asks for, not a pass claim.

Scene: blank **carved by player drags** (18 short saw drags at
spread angles, LAWS 12 staging — long passes trench through and
sever, measured) to **154 cells**, bow saw dragging at 8 mm/tick,
isolated run (`--test-threads=1`). Every tick printed. Round 2
(item 5) extended sampling across the whole cut — re-engaging the
largest fragment after each severance, **31 ticks** sampled instead
of the 3 the severance-truncated loop reached: worst tick
**36.0 ms**, median **13.1 ms** this run (peak run 141 ms during a
severance cascade; 18.8 ms was the pre-extension 3-tick figure;
stream **36 bytes/tick**).
Profile of a drag tick on this blank (phase-timed in-session):

- physics step: 2–4 ms (154-cell clamped blank in the contact group;
  no-stream baseline ticks mostly 0.6–4 ms with occasional
  severance-sweep spikes — one run to 143 ms during a cascade);
- `apply_contact` (clip + coalesce): ~1 ms;
- components derivation at commit: ~1.2 ms;
- body rebuild — merged-group hulls: **dominant**. The greedy merge
  pricing is now bbox/heap (bit-identical choices, 40–60 ms → ~17 ms
  at 170 cells, round 0) and unchanged groups hit a thread-local
  hull memo (identical hulls), but a saw kerf crosses most groups,
  so several groups rebuild per tick through parry `Hull::new`
  (~15 µs/point over ~200–400 points/group; the wrapper exposes no
  merge/incremental API). Exact-duplicate vertex dedupe and 1 µm
  quantised dedupe were both measured **slower** (sorted input
  degrades the incremental hull) and reverted.

Concrete engine-task proposal (future-improvements): incremental
physics-hull maintenance in `creeer_physics::world::hull` — hull
merge from member hulls (per-cell hulls cached by cell signature,
group hull by merging hull vertices/1-ring expansion), so a commit
touches only the hulls whose cells changed, plus tick-sweep
severance cost on many-cell solids. Until that lands, any contact
path (strike, powered, drag) pays the same commit cost on a
≥150-cell refused-merge blank; drags do not make it worse per tick
than a strike commit on the same blank.

## Tests (red first, LAWS 12)

Red commit `49a5df83` before the implementation (4 compile errors:
no `Command::DragAim`), then green per slice. All tests drive the
server the way a client does — made items through `Recipe::item`
staging (as the marks tests stage them), then `Command::DragAim`
streams at slab-local aims converted per tick (as a client's raycast
lands on the drawn slab), checking physical outcomes (mass ledgers
to rel. 1e-9, kerf depth against the bands above, mark deviation
≤0.5 mm, cap refusal at 2048). Staging note: blanks are clamped
under the stream (the holdfast) on a bench crate — an unsupported
blank load-severs at a partial kerf before through-cut (measured,
tick 3–4), which is correct bond physics, not a drag artefact.

## Save / protocol

Save `VERSION` unchanged at **32** (no save-format change: cuts/marks
already replicate and save; session state is ephemeral). Protocol
55 → **56**: one append-only command (tag 34) carrying an existing
`Target`, plus `ItemLook` trailing its `drag_engages` fact (round 1;
56 is unmerged, so the field appends inside it — lead renumbers at
merge regardless). Round-trip coverage added to the net message
tests. Stream size measured in the perf test (36 bytes/tick).

## Measured and rejected

| Experiment | Outcome |
|---|---|
| `depth_engaged` = remaining ligament under the hit (raycast march) vs bounds-side depth | Bounds-side depth (entry side − hit along `into`, floored at pitch) chosen: it is the depth the blade has actually reached into the stock, is O(1), and needs no inside-raycast semantics. The march would measure the wood *below* the kerf, which grows resistance as the cut completes — backwards. |
| Wedge `F_resist` from a new `u_chisel` law field | Rejected: no such field exists in the calibrated packs, and sizing's wedge integral already prices a pushed edge. The stroke force is that integral's derivative (above); adding a parallel specific-energy field would create two wedge laws. |
| Backward-stroke free return (one-way teeth) | Not shipped: the teeth datum has no direction to read (Context). Both directions cut at the same law until tool data carries a rake. Recorded as a deferral, not faked. |
| Press-drag-release stroke events (research fallback) instead of the stream | Rejected by the lead decision; the stream also serves scribe drags and step-7 auger turns, and per-tick travel is what makes feed rate emergent. |
| Per-tick player notes from strokes | Rejected: a note per tick is HUD spam for a non-event; severance notes (existing wording) still fire. Stroke sound/dust client prediction beyond the press swing is deferred (below). |
| Travel measured in the world frame | Rejected after measuring: a settling workpiece skews successive world aims (a 22° kerf-plane yaw from one 4 mm settle pop). Travel is judged in the workpiece frame (`last_local`), where the blade actually moves relative to the work. |
| Greedy hull-merge rescan / vertex-priced bloat | Replaced (perf): bbox pricing is bit-identical and a lazy heap prices each pair once. Same hulls out; commit body-build 40–60 ms → ~17 ms at 170 cells, the rest parry `Hull::new`. |
| Bearing-down ≤0.1 mm scratch groove | Deferred: sizing plans 0.075 mm for a 0.1 mm tick but the clip culls sub-`MIN_CELL_VOL` removals (`changed = false`, pinned in `work_tests8`). Needs a sub-cell dent form in the clip, not a drag tweak. |
| Wedge edge from grain/`blade_turned` (round-0 drag) | Rejected (round 1, item 3): the groove channel ignored hand travel. Edge now derives from travel in the workpiece frame for both profiles; sizing's grain response (cleave along an along-grain push) emerges from that edge. |
| Median/skipped-tick perf assert (round-0 test) | Rejected (round 1, item 2): brief/LAWS 11 gate is worst tick incl. first. Restored as a worst-tick assert on a drag-carved ≥150-cell blank; it currently **fails** (18.8 ms worst after boundary-filter + memo, isolated) — escalated with profile above, not weakened. |
| Vertex dedupe before `Hull::new` (exact/quantised, round-1 experiment) | Measured slower (sorted input degrades the incremental hull) and reverted; the exact boundary-face vertex filter kept instead (identical hull geometry, 21.9 → 18.8 ms). |
| HashMap group order in hull merging | Replaced with `BTreeMap` (round 1, item 8): merge order explicit and deterministic by construction, not heap accident. |

## Limits / deferrals (also in `docs/future-improvements.md`)

- One-way (raked) teeth: needs a direction datum on the toothed working
  end; until then return strokes cut at the same law.
- A chisel catalogue row (the pushed-wedge law is proven on the adze/
  spokeshave; a 25–30° chisel item is content data).
- Per-tick stroke sound and kerf-dust client prediction (ADR-0053
  forbids cut prediction; synthesised stroke audio from the server's
  applied cuts is future polish on the sound path).
- Dragging on built FEA members and standing trees keeps today's
  discrete paths (the marks deferral stands for those bodies); auger
  rotary strokes ride this transport in step 7.
- Sub-cell scratch (above): the clip needs a dent form below
  `MIN_CELL_VOL` before a ≤0.1 mm groove can materialise.
- **Worst-tick gate at ≥150 cells (escalated, item 2):** incremental
  physics-hull maintenance in `creeer_physics::world::hull` (merge
  member hulls; cache per-cell hulls) plus tick severance-sweep cost
  on many-cell solids. Until then a ≥150-cell refused-merge blank
  commits at 10–22 ms/tick on any contact path (measured).

## Consequences

Protocol 56 clients/servers only. One `apply_contact` path now carries
hand strikes, powered contacts and hand strokes; `work_body` and
`powered_contact` share the hit/emission helpers with the drag path, so
the next motion source (auger turns) adds a caller, not a pipeline.

## Round-2 addendum (REVIEW 17:21 dispositions)

- **Item 2 (merge g3):** merged `g3` into this branch; conflicts in
  net/lib, command, world, contact_work, mech_saw resolved keeping
  both behaviours — gs-3's TurnBlade deletion and edge-from-pose win
  in `work_body`; drag transport survives (tag 34 free on g3,
  protocol stays at g3's 59 with `drag_engages` appended inside the
  branch's 56 numbering for the lead to renumber at final merge;
  save behaviour is g3's v35, this branch adds no save fields).
  world.rs churn removed (g3 wording adopted; diff vs g3 is only the
  drag field/mods plus four merged comment lines for the 400-line
  gate). `git merge-tree g3 HEAD` clean afterwards.
- **Item 3 (tests):** built-member + container player-level pins
  (stream engages nothing; ordinary strikes land, reports prove it —
  severance itself stays pinned by building_cut_tests), client
  wiring tests (`carried_head_engages`, `target_on_solid`,
  `held_use_action` matrix, `DragPacer` transitions).
- **Item 4 (depth pins):** `0 < depth ≤ 0.1 mm` now asserted in the
  sim scratch pin; server scratch test asserts positive planned
  energy alongside the culled zero — the band no longer passes
  vacuously at zero on the plan side.
- **Item 5 (perf sampling):** 31 ticks sampled across the cut
  (re-engaging the largest fragment after each severance, asserted
  worst unchanged at ≤5 ms): isolated worst **36.0 ms**, median
  **13.1 ms** this run (peak run 141 ms); in-gate numbers in the run
  log. The blank severs repeatedly during the sampled drag — each
  sever tick pays fragment commits + severance sweeps on top of
  hull rebuilds, which is the escalation's substance.
- **Item 6 (hull cache):** entries store the full point list and
  hits compare it (hash is a pre-filter only); alias test pins that
  distinct sets never return each other's hull.
- **Item 7 (scope creep):** fly-branch mech-queue drain removed
  (round-1 addition outside items 1–9; walk-branch drain unchanged).
- **Item 8 (docs):** duplicated dedupe row deleted; future-
  improvements figures refreshed to this round's labelled numbers
  (isolated extended-sampling worst/median above; in-gate figure in
  the agent report).
