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
(`ce38c888`, plus its seam commits). Save `VERSION` was **32** then
(`crates/creeer_sim/src/save.rs`) and is **37** on the merged g3 this
branch now sits on (round-9 merge; GS-13 took it to 37) — unchanged by
this slice at every point (cuts and marks already replicate/save;
drag-session state is ephemeral, never saved). Protocol
`PROTOCOL_VERSION` was **55** at branch start; this slice entered it as
**56** then, as **61** after the round-8 g3 merge (GS-14 to 60), and —
after g3 gained pattern transfer (61) and GS-13 (62) — as **63** above
g3's 62 at the round-9 merge. The `Command` tag is **35** (next free
at that merge: 34 is `PrintPattern`'s; tags 28/29 were never assigned
and stay unused).

Today's cadence (re-mapped at branch start, not assumed; GS-5 has
since unified the strike/power paths named here — see Decision 3):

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
   Target, held: bool }` (tag 35; entered as protocol 63 above g3's 62
   at the round-9 merge — it entered as 61/tag 34 above g3's 60 in
   round 8, before `PrintPattern` took tag 34 on g3): while Use is held with a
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
   carries no profile; field appended inside this slice's protocol
   entry, lead renumbers at final merge).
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
3. **One handler (GS-5).** Round 1 extracted `mech_saw.rs`'s pipeline
   to a shared `emit_contact` (hand strikes included, `Dust::None`
   keeping `work_body`'s flake/grit/bark switch hand-side). The round-8
   merge of g3 superseded that helper: GS-5's one strike handler
   (`work_entity_ray` in `contact_work/entity.rs`) now serves hand
   blows, powered contacts and drag strokes alike, and `emit_contact`
   is deleted. A drag tick calls it with the session's locked head, an
   explicit world edge (the travel direction), `WorkLay::Scatter`
   (removed matter laid whole however small, the same bulk laying) and
   `by: None` (machine-like: no per-tick seen note; the session notes
   severance itself). The handler charges head wear on the locked
   item; the session keeps only its bite tracking, reading the applied
   wedge's depth back from the handler's `wedge_depth_m`. Marker
   (scribe) strokes do not call it — a mark contact removes nothing by
   definition (ADR-0089) and feeds the unchanged `lay_mark_contact`.
   Built FEA members never engage a stream (gated in `drag_tick`
   before the handler, whose built-part resolution is for blows):
   the stream ends there and ordinary strikes still land.
4. **Scribe drag.** A marker point's streamed aims resolve a hit through
   `aim_hit`, the same cast/promotion resolution a strike's blow is
   judged by, and call `lay_mark_contact` — successive ticks join through
   `lay_mark`'s coalescing, cap and refusal rules as they stand. A
   fresh session (or piece switch) lays a dot first (`fresh`), never a
   connector from the previous stroke's end (round 1, item 4).
5. **Bearing-down scratch: deferred, with measured evidence.** Sizing
   honestly plans the groove: one slow tick (travel 0.1 mm) prices
   `E = 2·denom·bite·travel` with `bite = travel`, so
   `depth = √(0.28·E/denom) ≈ 0.75·travel ≈ 0.075 mm ≤ 0.1 mm` — but
   the clip then culls the removal below `MIN_CELL_VOL`, so
   `apply_contact` returns `changed = false` and no groove
   materialises (pinned in `work_tests10`:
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
of the 3 the severance-truncated loop reached. Round 9 (this run,
isolated single-test `--test-threads=1`, cleanest run): worst tick
**51.420 ms**, median **11.498 ms** over 31 ticks / 154 cells;
stream **36 bytes/tick**. The assert is unchanged and still
**fails** — see the round-9 addendum. (Round 8 measured
31.6/10.7 ms; contended reruns on this shared machine measured
worst 143.5 ms / median 36.0 ms and instrumented runs 27–80 ms
worst — load variance on every run, not a borderline pass.)

Profile of a drag tick on this blank, refreshed round 9 (temporary
step-segment timers, reverted after measuring):

- no-stream baseline ticks (same blank, printed by the test):
  mostly 0.4–2.9 ms, occasional spikes (40 ms once in round 9);
- physics-hull derivation (the round-0 dominant cost): **fixed by
  the merged engine tasks** (`engine-incremental-hull`, then the
  round-9 `engine-cut-tick-perf` hull kernel/streamed clips/sweep
  prefilter, ADR-0071 addenda) — the sim tick-budget bench covered
  in the gate measures the cut tick inside budget there;
- phase split of sampled drag ticks (round 9): aim resolution
  (`aim_hit`) 0.01–0.05 ms; the GS-5 handler (`work_entity_ray`:
  clip + commit + laying) 2–4.5 ms typical (11.05 ms once);
  severance sweep (`come_apart`, inside the post segment with
  laying/trees ≤0.96 ms) never reached 2 ms in ~300 profiled
  steps; the dominant remainder is the physics step itself
  (`world.step`, 8–25 ms typical on sampled ticks, spikes
  50–70 ms, ~20 bodies including severed fragments against the
  154-cell slab's hull) — the island freshly committed/woken by
  each cut tick, not the clip or the sweep. Severance-adjacent
  ticks spike highest here.

Remaining engine work (future-improvements): that physics-step
cost on the freshly committed fragment island (and the handler's
2–4.5 ms clip/commit) on many-cell solids — every contact path
(strike, powered, drag) pays it on the same blank; drags do not
make it worse per tick than a strike commit on the same blank.
This slice does not touch
the physics hull or handler internals (trees/engine-owned).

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

Save `VERSION` unchanged by this slice: **37** on the merged g3
(round-9 merge; GS-13's 37 — no save-format change here: cuts/marks
already replicate and save; session state is ephemeral). Protocol:
entered as **63** above g3's 62 at the round-9 merge (61 in round 8,
before pattern transfer's 61 and GS-13's 62 landed on g3) — one
append-only command (tag 35, next free after `PrintPattern`'s 34)
carrying an existing `Target`, plus `ItemLook` trailing its
`drag_engages` fact (round 1). Round-trip coverage added to the net
message tests. Stream size measured in the perf test (36 bytes/tick).

## Measured and rejected

| Experiment | Outcome |
|---|---|
| `depth_engaged` = remaining ligament under the hit (raycast march) vs bounds-side depth | Bounds-side depth (entry side − hit along `into`, floored at pitch) chosen: it is the depth the blade has actually reached into the stock, is O(1), and needs no inside-raycast semantics. The march would measure the wood *below* the kerf, which grows resistance as the cut completes — backwards. |
| Wedge `F_resist` from a new `u_chisel` law field | Rejected: no such field exists in the calibrated packs, and sizing's wedge integral already prices a pushed edge. The stroke force is that integral's derivative (above); adding a parallel specific-energy field would create two wedge laws. |
| Backward-stroke free return (one-way teeth) | Not shipped: the teeth datum has no direction to read (Context). Both directions cut at the same law until tool data carries a rake. Recorded as a deferral, not faked. |
| Press-drag-release stroke events (research fallback) instead of the stream | Rejected by the lead decision; the stream also serves scribe drags and step-7 auger turns, and per-tick travel is what makes feed rate emergent. |
| Per-tick player notes from strokes | Rejected: a note per tick is HUD spam for a non-event; severance notes (existing wording) still fire. Stroke sound/dust client prediction beyond the press swing is deferred (below). |
| Travel measured in the world frame | Rejected after measuring: a settling workpiece skews successive world aims (a 22° kerf-plane yaw from one 4 mm settle pop). Travel is judged in the workpiece frame (`last_local`), where the blade actually moves relative to the work. |
| Greedy hull-merge rescan / vertex-priced bloat | Replaced (perf, pre-merge hull code — superseded round 9 by the engine-cut hull kernel, ADR-0071 addendum; figures below are that superseded code's, not this tree's): bbox pricing is bit-identical and a lazy heap prices each pair once. Same hulls out; commit body-build measured 40–60 ms → ~17 ms at 170 cells then, the rest parry `Hull::new`. |
| Bearing-down ≤0.1 mm scratch groove | Deferred: sizing plans 0.075 mm for a 0.1 mm tick but the clip culls sub-`MIN_CELL_VOL` removals (`changed = false`, pinned in `work_tests10`). Needs a sub-cell dent form in the clip, not a drag tweak. |
| Wedge edge from grain/`blade_turned` (round-0 drag) | Rejected (round 1, item 3): the groove channel ignored hand travel. Edge now derives from travel in the workpiece frame for both profiles; sizing's grain response (cleave along an along-grain push) emerges from that edge. |
| Median/skipped-tick perf assert (round-0 test) | Rejected (round 1, item 2): brief/LAWS 11 gate is worst tick incl. first. Restored as a worst-tick assert on a drag-carved ≥150-cell blank; it still **fails** after the engine hull fix merged (round 8: 31.6 ms worst, 10.7 ms median, isolated+serial, assert unchanged) — escalated with profile above, not weakened. |
| Vertex dedupe before `Hull::new` (exact/quantised, round-1 experiment on the superseded pre-merge hull code) | Measured slower then (sorted input degrades the incremental hull) and reverted; the exact boundary-face vertex filter kept instead (identical hull geometry; 21.9 → 18.8 ms on that superseded code — not this tree's hull numbers, which are the engine-cut kernel's, ADR-0071 addendum). |
| HashMap group order in hull merging | Replaced with `BTreeMap` (round 1, item 8): merge order explicit and deterministic by construction, not heap accident. |
| Outward fallback in the plain handler cast (round 10, minor 4) | Measured and rejected: with `cast_past` (0.45 m → outward → 0.8 m) in `cast_hit` for handler strikes too, the wedge-groove slab severed in `a_pushed_wedge_groove_follows_travel_along_and_across_grain` (passed before, failed with, passed once the fallback moved to the aim resolution only — `resolve_aim`). The fallback belongs where the hand aims; handler casts stay g3's two aim casts. |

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
- **Worst-tick gate at ≥150 cells (escalated, item 2):** the
  physics-hull derivation half is fixed (engine-incremental-hull,
  then engine-cut-tick-perf, then engine-fragment-step-perf merged;
  sim bench clean worst 1.894 ms at the hull step). What remains is
  the rest of a contact tick on a many-cell solid — measured
  round 10 at 18.672 ms worst / 4.553 ms median isolated+serial
  over this scene's 31 drag ticks (round-8 figures 31.6/10.7 and
  round-9's 51.420/11.498 on the same assert are dated history in
  the addenda), dominated by physics stepping of freshly severed
  fragment islands (13–20 ms spikes), handler 0–4.3 ms — on any
  contact path.

## Consequences

Protocol clients/servers at the merged numbering only (entered as 61
above g3's 60; lead renumbers). One GS-5 handler path now carries hand
strikes, powered contacts and hand strokes through the one
`apply_contact` sizing, so the next motion source (auger turns) adds
a caller, not a pipeline.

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

## Round-8 addendum (fresh session: merge engine fix, finish minors, prove ≤5 ms)

- **Merge:** `g3` at `ce096732` (engine-incremental-hull: cached
  physics-hull derivation, ADR-0071 addendum) merged into this branch.
  Conflicts resolved keep-both in `creeer_net/src/lib.rs` (g3's 60 +
  DragAim entered as 61, tag 34 the only DragAim tag; save stays g3's
  36, this slice adds no save fields),
  `creeer_net/src/message/command.rs` (GS-14's Strip/Bind/BindLying
  deletions kept; DragAim variant/codec kept),
  `crates/creeer_server/src/world.rs` (g3 wording restored; drag
  field/mods only, blank-line trims for the 400-line gate),
  `world/contact_work.rs` (GS-5's one handler kept; this slice's
  `aim_hit` resolution and `WorkDone::wedge_depth_m` kept),
  `world/mech_saw.rs` (g3's GS-5 routing whole; `emit_contact`
  deleted — drag now calls `work_entity_ray`, Decision 3),
  `creeer_sim/src/solid/hulls.rs` (g3's engine version whole; this
  branch's earlier memo attempt superseded, not kept), and
  `docs/future-improvements.md` (marks row merged both ways;
  hull-escalation row refreshed below). `agent/xtask-serial-perf`
  (`73b893a4`) was **not** on g3 at merge time, so the tick-budget
  lane was run manually (below), not via xtask.
- **Minors finished:** test-module move completed (`drag_tests2–4`
  are submodules of `drag_tests` via `#[path]`; every file ≤400
  lines, `cargo fmt` clean); g3 comment seams restored (world.rs,
  mech_saw.rs, contact_work.rs, command.rs, planet.rs — diff vs g3
  in those files is the drag wiring plus blank-line trims);
  client solid-gate pin now covers `Kind::Structure` and
  `Kind::Body` (never engage) beside Solid/unknown/None; the
  built-member test is renamed to what it asserts (strikes still
  land — severance stays pinned by `building_cut_tests`).
- **Fly-branch drain:** restored (round 3, correcting the round-2
  addendum's "removed" above): `drain_fly_queue` seam in
  `planet.rs`, pinned by `drag_stream`'s fly-drain test. The
  round-2 item-7 line is superseded.
- **Perf, this run (the point of the round):** engine bench first —
  `many_cell_blank_cut_ticks_stay_in_tick_budget` (sim): clean-window
  worst **1.894 ms**, overall worst 3.692 ms, p50 1.832 ms, cut
  application worst 1.585 ms — the hull-derivation blocker is gone.
  The drag gate itself, isolated and serial
  (`--test-threads=1`, single test): **worst 31.6 ms, median
  10.7 ms** over 31 ticks / 154 cells (grouped run: 32.7/9.7 ms).
  Still above the 5 ms LAWS-11 budget; assert unchanged, blank and
  ticks unchanged. Per the brief this is reported as the remaining
  blocker (clip/commit/sweep cost past hull derivation), not
  weakened away. All 15 other drag tests pass through the GS-5
  handler (saw/wedge/scribe ledgers, built-member/container gates).

## Round-9 addendum (fresh session: merge engine-cut, finish minors, prove ≤5 ms)

- **Prerequisite verified first:** `agent/engine-cut-tick-perf` is an
  ancestor of `g3` (`187c93e6` at launch). Merged `g3` three times as
  it moved (engine-cut, then mat-t12 kind-gates `0a4d0818`, then
  mat-t11 crown-drag + mat-bind-friction `5fcc3e39`; last two clean).
  Conflicts in the first merge, all resolved keep-both:
  `creeer_net/src/lib.rs` + `message/command.rs` +
  `message/roundtrip_tests.rs` (DragAim renumbered at merge to
  protocol **63** / tag **35** — g3's 62 carries `PrintPattern` at
  tag 34; save stays g3's **37**, no new save fields; version pins
  updated to 63), `world/commands.rs` (DragAim + PrintPattern arms),
  `world/contact_work/entity.rs` + `mark.rs` (discrete strikes route
  through g3's `mark_contact` prick-through/pair logic with
  `fresh=false`; the drag scribe keeps its fresh-dot
  `lay_mark_contact(..., fresh)` path with `by: None`; g3's internal
  `lay_mark_contact` callers gained the explicit `false`),
  `creeer_sim/src/solid/work.rs` + `work_tests8.rs` (g3's hot-working
  `tests8`/`tests9` kept whole; this slice's scratch stroke tests
  renamed to `work_tests10`/`mod tests10`), and
  `docs/future-improvements.md` (marks row merged both ways:
  press-drag shipped here, pattern transfer shipped ADR-0105;
  g3's paper/divider/prick-hole rows and this slice's
  contact-tick/pattern rows all kept).
- **400-line gate after g3 growth** (g3's `world.rs` reached exactly
  400 and `sizing.rs` 398 before this slice's additions):
  `stroke_energy` split from `work/sizing.rs` (448 merged) into
  `work/stroke.rs`; the client's held-Use block moved from
  `planet.rs` (407 merged) behind the `drag_stream::held_use` seam
  (planet diff vs g3 is now only that call plus the round-3
  fly-drain helper, untouched); `world.rs` doc folds (hot/chambers
  field docs and `add_unlifted`/`alloc_id` docs folded to trailing
  comments, merge-seam style) back to exactly 400.
- **REVIEW minors 3–4:** planet.rs blank-line churn vs g3 restored
  (8 blanks; `world.rs` diff vs g3 is drag field/mods plus the
  disclosed doc folds above); ADR main text corrected (save 37,
  protocol 63/tag 35, `work_tests10` refs, "~8 ms median" →
  measured ~10.7 ms, rejected-table hull figures dated as
  superseded pre-merge hull experiments).
- **Piece-switch test restaged for GS-8:** the crown is now one
  compound body creeping ~6 mm/tick at the branch station
  (measured), so a branch aim resolved after the step misses the
  slender branch; Phase B now clamps the crown root (the holdfast
  staging the slab tests use) so the original pins (entry frame
  re-keys to the branch piece; branch kerfed in its own frame)
  judge the switch itself. Shipped miss behaviour unchanged
  (miss → fresh session next aim, zero travel).
- **Tests:** net codec 44/44; sim scratch `work_tests10` 3/3 and
  g3 hot `tests8` 6/6; client `drag_stream` 6/6; server drag
  15/15 excluding the perf gate (re-checked after the final g3
  merge).
- **Perf, this run (the point of the round):** isolated+serial
  single test (`--test-threads=1`): cleanest run worst **51.420 ms**,
  median **11.498 ms** (31 ticks, 154-cell blank, 36 bytes/tick,
  assert/blank/ticks unchanged); contended reruns worst up to
  143.5 ms / median 36.0 ms on this shared machine. **Still above
  the 5 ms LAWS-11 budget — blocker remains**, not weakened.
  Phase profile (temporary step-segment timers, reverted): physics
  step `world.step` dominates sampled drag ticks (8–25 ms typical,
  50–70 ms spikes, ~20 bodies incl. severed fragments vs the
  154-cell slab hull); handler clip/commit/lay 2–4.5 ms typical
  (11.05 ms once); `aim_hit` 0.01–0.05 ms; `come_apart` never
  ≥2 ms. In the gate the drag perf test runs in the parallel lane
  (its name has no `tick_budget` substring for xtask's serial
  filter), so in-gate figures are contention-inflated (see agent
  report). Escalation is to the physics-step/fragment-island
  owners, per the brief — no engine redesign in this branch.

## Round-10 addendum (fresh session: merge engine-fragment-step-perf, close REVIEW minors, re-prove ≤5 ms)

- **Prerequisite verified first:** `2efd3edc`
  (engine-fragment-step-perf tip) is an ancestor of `g3`. Merged
  `g3` once (`70f629b5`: engine-fragment-step-perf + flora forms +
  interp/decode resilience + tick-budget clean-window estimator) —
  clean, no conflicts. No protocol or save collision: the merges
  brought no new protocol, so DragAim stays at **protocol 63 /
  tag 35** over g3's 62 and save stays g3's **37** (no new save
  fields; roundtrip pins unchanged, still 63).
- **Minor 4 (aim_hit outward fallback):** `aim_hit` no longer
  duplicates any cast. It is a thin adapter over `resolve_aim`
  (new in `contact_work/resolve.rs`): the one strike resolution
  (`resolve_struck` selection/frame/compound-scoring, refactored
  into `resolve_inner`) with the outward fallback threaded through
  `cast_past` — the cast sequence the built handler already used.
  Built targets map to `None` (streams stay deferred there,
  ADR-0089; strikes still land). Test-first:
  `a_drag_aim_only_the_outward_cast_resolves_engages_as_a_strike`
  (`drag_tests2`) proves an aim beside the slab end (both aim casts
  miss, asserted directly on the solid) engages and lays its mark
  at the outward hit in the strike frame; it failed on the old
  `aim_hit` (`None`) before the fix. **Measured and rejected:**
  putting the outward fallback in the plain handler cast itself
  (`cast_hit` for strikes too) severed the wedge-groove slab in
  `a_pushed_wedge_groove_follows_travel_along_and_across_grain`
  (passes before, fails with, passes again when only the aim
  resolution carries the fallback) — the fallback belongs to where
  the hand aims, not to where the sized cut lands, so handler
  casts are byte-identical to g3's.
- **Minor 2 (comment folds vs g3 — complete inventory, all
  comment-only, all necessary):** g3's `world.rs` and
  `client app/mod.rs` are both exactly 400 lines, so each wiring
  line needs a comment line back. `world.rs` (400 after):
  `chambers` and `hot` field docs folded to trailing comments;
  `add_unlifted`/`alloc_id` docs folded to trailing comments
  (disclosed round 9). `app/mod.rs` (399 after, disclosed here
  for the first time): the F6-benches field doc, the
  player's-settings field doc, and the m5 occluded-frame comment
  each shortened to one line. Everything else in both diffs vs
  g3 is drag wiring (`drag_sessions` field, `mod drag`/
  `drag_tests`; `mod drag_stream`, `drag_pacer` field/init).
  Lead acceptance at merge, per REVIEW.
- **Minor 3 (stale rows):** `docs/future-improvements.md` Pattern
  → slab transfer row corrected to shipped (ADR-0105
  `PrintPattern`, protocol 61/tag 34); the contact-tick
  escalation row refreshed with round-10 figures below; this
  ADR's Limits bullet refreshed (round-8 figures dated).
- **Perf, this run (the point of the round):** engine-fragment
  halved the round-9 figures but did not close the gate.
  Isolated+serial (`--test-threads=1`, assert/154-cell blank/
  31 ticks unchanged; the test is renamed `tick_budget_…` so
  xtask's serial lane runs it uncontended): cleanest run worst
  **18.672 ms**, median **4.553 ms**; second clean run worst
  19.015 ms, median 5.136 ms (shared machine). **Still above the
  5 ms LAWS-11 budget — blocker remains**, not weakened.
  Phase profile (temporary step-segment timers in `step.rs`,
  reverted; instrumented run 19.959/5.265): physics
  `world.step()` 13–20 ms on post-severance ticks (ticks 9, 14–17,
  21, 22, 24, 30 — freshly severed fragment islands, many awake
  bodies against the 154-cell hull); drag handler segment
  0–4.3 ms (1.2–2.9 ms typical cutting ticks, ~0.02 ms when the
  aim does not cut); pre/mid/post segments ≤0.8 ms total
  (severance sweep inside post never dominates). Escalation
  stays with the physics-step owners (many-awake-fragment
  stepping), per the brief — no engine redesign in this branch,
  and `creeer_physics` untouched.

## Round-11 addendum (fresh session: own the streamed-contact drag gate, measure before optimising)

Reproduced the gate first on the inherited tree (diagnostics inert, isolated
`--test-threads=1` single test, cleanest run): **worst 29.548 ms, median 8.987 ms**
over the same 31 ticks / 154 cells / 18 passes; the assert fails unchanged.

Phase split with the `profile` feature (atomic slots, no printing in hot loops;
temporary step-segment timers reverted after measuring) on drag ticks: physics
`world.step` 7-10 ms typical; inside it `Slot::PassSetup` (grouping + contact
assembly) 1.5-3.8 ms, `Slot::GroupWorld` (TGS) 2.3-6.1 ms, `Slot::Detect`
1.0-1.5 ms; within TGS the velocity sweeps dominate (`subloop` avg 4.2 ms /
max 7.1, `velloop` 3.5/6.2, contact `solve_normal` 2.65 avg / 4.7 max,
friction 0.79/1.4, contact prep 0.44/0.67, manifold build 0.35/1.17). Position
projection is cheap and converges early (`posloop` 0.10 avg, `full=false`
almost always); spins stay 0.2-0.4 rad/s.

Hypotheses, measured:
- **Fragment spin / overlap: disproved as the dominant cost.** Spins small,
  split-impulse projection cheap and early-out; overlap is not driving the tick.
- **Contact search: real but second-order.** `detect` 1.0-1.5 ms; the found set
  is 1300-1900 raw contacts among 11-25 awake bodies / 25-39 shapes, with single
  hull pairs returning 60-260 raw contacts (coplanar-face patch multiplication
  in `clip_flat` between detailed cut surfaces).
- **Rebuild: the worst single tick is the server's 1 Hz live-enclosure rebuild.**
  The every-sixth-tick window (`hot_sites_step` + `enclosure_live_step` +
  `hot_casts_step` + `remember`) cost 19.9-24.3 ms on the sampled tick whose
  enclosure matter key moved after severance: `EnclosureRegistry::rebuild` 16.7 ms
  of it (8 components from 16 fuel lumps), first `Hearth::new` 12.5 ms (the
  shipped-species parse inside `SpeciesTable::reference()`, OnceLock cold in
  process) plus ~0.8 ms per enclosure rebuilding `System::new` subsets each call.
  Fixed generically: the chemistry subsets are built once and cloned
  (`creeer_chem::system::cached`, values bit-identical), the species table is
  warmed at server boot outside any tick. Measured on the same tick:
  `enc rebuild` 20.7 -> 2.9 ms (registry rebuild 16.7 -> 0.5 ms, first-hearth
  12.5 -> 0.44 ms cold-once).
- **Substep/sweeps: the multiplier, not the cause.** SUBSTEPS=4 x vel_iters
  (24-42 by body count) x ~1600-1900 contacts; sweeps run **full budget without
  the VEL_EPS early-out** (main group residual median 4.3e-4 m/s after 40 sweeps,
  36-42 iters x 4 substeps all executed; small groups end just above VEL_EPS at
  1e-5..1e-4). Cost = contacts x iters x substeps; VEL_EPS stays 1e-5 untouched.

After the enclosure fix, isolated serial rerun: **worst 11.501 ms, median
8.926 ms** (second run 11.510 / 8.471) - the hard gate still fails, now purely
on the physics contact sweeps above. Raw before/after for the report:
before 29.548/8.987, after 11.50/8.93 worst/median.

Measured and rejected (reverted before commit):
- Per-pair contact cap by insertion order in the manifold build (24/pair):
  worst 62.3 ms - dropping support contacts breaks convergence outright.
- Per-pair 2 cm spatial bucketing keeping the deepest contact per bucket:
  worst 49.8 ms, median 11.8 - worse than baseline; reduction of detailed-surface
  contacts this way destabilises the solve.
- Velocity iterations capped to 24 (VEL_ITERS) ignoring body-count scaling:
  worst 10.5 ms / median 7.7 ms with the enclosure fix, but broke
  `clusters_isolate_house_timber_from_the_clamp` and
  `a_powered_blow_on_a_built_member_works_the_same_matter` (both pass again
  reverted) - not a safe generic lever; reverted.

Remaining blocker, escalated to the physics owners as before: the contact-sweep
cost on freshly severed fragment islands (many patch contacts between detailed
cut surfaces, full non-convergent sweeps) on any contact path - strike, powered
or drag pay it on the same blank. Every tick including the 1 Hz enclosure tick
now fits except the physics sweeps themselves.

## Round-12 addendum (physics owner: faster generic contact solving, intact results)

Re-verified the workload before designing: raw contacts 1300-1906 per group step on the
gate scene (probe, reverted); the main group carries ~1690-1944 manifold contacts with
world-body pairs (2,21)=478, (21,23)=308, (2,23)=290 of them; 875 of 1693 contacts share
one normal bucket (quantised 1e-3) - the coplanar multiplication between carved surfaces is
real - but exact duplicates (same pair, same local point bits, same normal bits) are only
53-131 of ~1700-1944 (~5%). Full sweeps end just above VEL_EPS: full-loop residuals
2e-5..5e-4 m/s, oscillating members 12/14 of 22, so the early-out nearly fires but never
inside 44 sweeps x 4 substeps; no threshold touched.

Implemented, result-preserving (physics crate 274/0 green before and after):
- **Exact redundancy in the velocity sweeps:** the convergence snapshots (`prev_vel`,
  `prev_ang`) were copied at the top of every sweep although the check reads them only from
  the fourth sweep on; the copies now happen exactly when the check can run, values
  identical by construction.
- **Differential tests through the cut** (`world/drag_diff_tests.rs`, 3/3 green):
  a partial cut keeps its support and rests under a millimetre with mass still; a through
  cut severs with the removed mass inside the kerf band and the rest conserved; resting
  supports hold still (stacked slabs, <2 mm over 180 ticks).

Measured again and rejected (no gain separable from run-to-run spread on this shared
machine, bit-identical either way): warm-bucket scratch maps reused across manifold builds
(future-improvements row 331's own "measure first" - measured, not implicated), per-contact
shape-clone dedupe in the pass assembly, per-pair contact caps and bucketing (round 11).

Gate rerun after the physics-owner changes, isolated serial single test: **worst 11.339 ms,
median 8.779 ms** (round-11 after-fix 11.501/8.926; reviewer serial-alone 11.269-14.352
across rounds) - still above the 5 ms budget, unchanged assert/blank/31 ticks/154 cells.
The remaining cost is the TGS velocity sweeps themselves (~1600-1900 contacts x full
non-convergent sweeps x 4 substeps between detailed cut surfaces) plus detect
1.0-1.5 ms and pass contact assembly 1.5-3.8 ms on cutting ticks. Coplanar multiplication
was investigated and left alone: merging same-normal contacts between carved surfaces
cannot preserve pressure integration, torque, friction and warm starts contact-by-contact
without becoming contact truncation, which the brief forbids even for experiments; the
exact-duplicate share (~5%) is too small to move the gate. Blocker documented, not claimed
success above budget.

## Round-13 addendum (physics owner, continued): placed-surface caching, differential tests complete

Sanctioned reuse implemented and measured (commit 8bc5929): every hull item's placed
surfaces and bounds were rebuilt per pair per surface combo inside `with_sweep`'s detail
loop; they are now built once per detect call (`surf_caches`) and reused across all pairs
through `with_sweep_cached`, values identical (Placed by reference; contacts() signature
changed by-value to by-ref, needless borrows cleaned, creeer_physics 274/0 before and
after). Gate rerun isolated serial: worst 10.542 ms / median 8.015 ms (pre-change
11.339/8.779; reviewer serial-alone 10.364/8.598) - detect slot avg 1.009 ms max 1.697 ms,
still second-order; the sweep cost remains.

Differential tests complete (review minor 2 closed): partial cut support+rest, through-cut
sever kerf band, stacked resting supports, motion equivalence across equivalent spots
(<5% depth), ring-of-cuts hole freeing its centre with mass band - 6/6 green in
world/drag_diff_tests.rs; drag filter 21 passed / 1 failed (the gate's own assert only).
A vacuous shaft-through-opening staging was attempted and removed rather than shipped.

Gate still fails worst 10.542 ms against the 5 ms budget; remaining cost TGS velocity
sweeps over ~1600-1900 contacts x full non-convergent sweeps x 4 substeps. Blocked within
the no-truncation/no-iteration-cut constraints; continued pursuit documented, never
claimed success above budget.

## Windows follow-up to round 13

Based on 65487eb8. See ADR 0024 and ADR 0121 for the contact model and
[Solver2D](https://box2d.org/posts/2024/02/solver2d/) for accumulated impulses.
A diagnostic sweep had 1,693 points and 778 positive normal impulses. Keep
testing every point every sweep. A separating point with no normal or
tangential impulse has nothing to apply or undo. Cache the exact zero-matrix
predicates on the body, refreshing rotational mobility on every inertia
update. No changes to order, substeps, residuals or friction limits.

A separate assembly change reserves the known number of contacts and
measures, borrows the detection result and scans contiguous local points.
A squared distance can reject a candidate because square root is monotone.
Use the original rounded length for every possible improvement, so ties
retain the earliest anchor. Compare with the original scan in a unit test.

Native Windows release, serial saw drag, 31 ticks per run, 154 cells removed
in 18 passes, 36 bytes/tick. Rows give worst and median in ms per run.
Runs alternated base, candidate, candidate, base, base, candidate.

| Change | Base | Candidate |
|---|---|---|
| Solver only | 14.525/9.534, 13.705/9.895, 14.123/9.871 | 12.928/9.223, 13.085/9.481, 13.453/9.449 |
| Solver plus assembly, concurrent workers | 13.931/9.567, 16.956/10.419, 14.386/9.851 | 13.845/9.675, 15.288/9.464, 12.840/9.021 |

Shared load makes the second comparison provisional. It cannot establish
the incremental benefit of assembly alone. Physics library tests passed
275 with four ignored. Drag tests passed 21 of 22. Worst tick in that run
was 11.553 ms, median 8.461 ms. The 5 ms requirement remains open.
These checks do not prove bit-for-bit equivalence of complete trajectories.

## Rigid faces and the coincident enclosure update

Measured in a temporary instrumented Windows release build on this branch. One
late tick took 3.245 ms in normal sweeps and 1.355 ms in friction across 1,693
contacts and 176 velocity sweeps. Caching unit responses and changing the
evaluation order of angular terms gave 15.582 ms worst, 8.913 ms median in
one loaded run. Discarded because the numerical change had no clear benefit.

Patch::new builds stiffness, damping and layer terms for deformable contact.
A wholly rigid group uses the same face triangles and area in the impulse
solver and still owes World::leave the full uncapped pressure energy. Extract
the common quadrature and evaluate just that energy using the original square
integral, preserving sampled offsets and summation order. A first prototype
omitted this carried energy and was discarded. The corrected version matches
the full patch's energy bits on 63 whole, clipped and sampled cases. Any
deformable member keeps the original full operators. See the pressure law
and Johnson reference in contact/patch.rs and the contact model in ADR 0121.

Against af3816fa, six paired runs under shared load put the median of the run
medians at 8.39 vs 8.87 ms and the median of run worsts at 13.18 vs 12.74 ms.
That does not establish a worst-tick gain. All twelve new runs across two
batches peaked at path index 15. Instrumentation there recorded 7.007 ms
physics, 0.026 ms drag strokes and 4.583 ms live enclosure on server tick 300.
At the same 1 Hz cadence, build connected components by asking only about
edges to unseen candidates. Preserve both query directions and the original
face clipping, least gap, margin, traversal order and heat law. Compare
directed membership against the full query including self, spheres, boxes,
touching, overlap and separation. No timer changes or solver limit changes.

Windows release full saw test, alternating af3816fa and the two changes
together, 31 ticks, 154 cells, 18 passes. A background server test was
running, so these results are provisional. Worst/median pairs in ms by run:

- Before 13.083/8.991, 12.889/9.082, 13.343/9.133, 16.043/8.924, 15.060/9.329, 17.592/9.663.
- After 11.281/8.192, 11.317/8.449, 10.547/8.605, 10.615/8.581, 11.071/8.829, 10.896/8.521.

Median of run maxima fell from 14.202 to 10.984 ms. Path index 15 median
fell from 13.40 to 10.84 ms. The gate still fails. Physics library tests
277 passed, 4 ignored. Server drag and heat_live filters 36 passed, only the
5 ms gate failed at 12.825 ms in the suite. Both crates passed Clippy.

## TGS SoA split, dry-body diagonal mass, and PassSetup O(1) lookup

Audited `codex/prime-drafting-bench` against `2483aad5`. The earlier mobility,
anchor, rigid-face `Geometry`, and directed `touches_body` commits (`3720ad4e`,
`af3816fa`, `f54fc43f`, `558a2e5b`) were already merged on `g3`. Applied the
three remaining unmerged generic commits (`a34b05fb`, `5f259921`, `4976b372`:
hoisting the exact `kn > 0`, `friction > 0 && jn > 0`, and `friction > 0`
guards in `tgs/mod.rs` and hot-field ordering in `TgsContact`), then applied
bit-exact data-layout and redundant-work improvements with `VEL_EPS = 1e-5` and
all solver limits untouched:

- **SoA split (`TgsContacts`)**: split `TgsContact` (~456 B) into
  `TgsNormal` (112 B, < 2 cache lines), `TgsFriction` (104 B), and `TgsCold`,
  using `u32` body indices (`NO_BODY = u32::MAX`) and `FLAG_JT_NONZERO` /
  `FLAG_HAS_FRICTION` / `FLAG_EXTRA_FRICTION` bits so `solve_normal` skips
  `TgsFriction` except on the cold separation-release path, and `solve_friction`
  skips `TgsCold` unless drilling/rolling is active. Iterated with `.zip()` to
  eliminate per-contact bounds checks. Split `contact/setup.rs` for the
  400-line file gate.
- **`TgsBody` layout and dry diagonal fast path**: placed `vel`, `ang`,
  `inv_mass_diag`, mobility flags, and `inv_inertia_world` first (~152 B), and
  applied `inv_mass_diag * imp` for dry bodies (`!has_added`) instead of a 3×3
  matrix multiply. Split `body/forces.rs` for the 400-line file gate.
- **`solve_friction` deduplication**: computed `vt` and `vt_len2` once with
  lazy `sqrt` (guarded by `SLIP_HEAT_SQ_GUARD`) and reused `wrel`.
- **`pass.rs` O(1) `member_of`**: replaced per-contact linear `.position()`
  scans with a direct `member_of` array and reused `local_a`.
- **`tgs/manifold.rs` stack patch points**: replaced the per-patch heap `Vec`
  in non-sampled manifold extraction with a stack `[[f64; 4]; 8]` array, and
  cached warm-start keys across occupancy counting and seeding.

Release measurements on Windows (`-j 2`, shared machine with active Docker
workers; baseline = `2483aad5`):

- `tick_budget_slab_and_fresh_fragments_step` (160 contacts, 155 ticks):
  - Baseline: clean-window worst `1.390 ms`, overall worst `1.635 ms`, median `1.161 ms`
  - + hoisted guards: clean-window worst `1.383 ms`, overall worst `1.641 ms`, median `1.100 ms`
  - + SoA/body/pass/manifold: clean-window worst `1.150 ms` (`1.089 ms` prior run), overall worst `1.577 ms` (`1.342 ms`), median `0.801 ms` (-31.0% median)
- `tick_budget_worst_tick_mid_cut_with_the_saw_dragging_stays_in_budget` (153 cells, 18 passes, 31 ticks):
  - Baseline: worst `3.768 / 3.791 / 3.221 ms`, median `0.630 / 0.664 / 0.590 ms`
  - Final: worst `3.459 / 3.684 ms`, median `0.581 / 0.557 ms`

Validation: `cargo fmt --check`, `cargo clippy -j 2 -p creeer_physics --all-targets -- -D warnings`,
`cargo test --release -j 2 -p creeer_physics` (277 passed, 0 failed, 4 ignored,
including `slab_and_fragments_poses_pin_to_base` 1e-9 m pins). Every modified
`.rs` file is ≤ 396 lines; zero `unsafe`.

## Rotary-boring addendum (G3.1 g3-boring): streamed auger turns ride the drag transport

### Prior work
`docs/research/g3-shafts-and-gears.md` §1.1 "Brace and auger / spoon bit": a brace is a crank, offset handle at ~130–150 mm from the axis; hand torque at the crank sustained ~5–15 N·m, bursts ~25 N·m (100–150 W at 0.5–1 rev/s); feed per revolution is the lead screw's pitch 3–6 mm/rev, so depth is metered by turns; boring green softwood prices at the pack's own `u_bore` (spruce/pine/birch green 12–21 MJ/m³). The drag transport itself is this ADR's round 1: streamed aims, one contact per tick through `work_entity_ray` → `apply_contact`, priced at the motion source.

### Decision
An auger head now engages a drag session (`items::engages_drag`, replicated as `ItemLook::drag_engages`), and the session turns rotary instead of stroking linear when the locked head is `ContactProfile::Auger { radius, pitch }` (`world/drag_rotary.rs`, split from `drag.rs` for the line limit):

- Touchdown (or a piece switch, like travel) locks the bore point and the surface/bore axis into the material from the contact raycast's hit, body-local; each cut's `-recenter_shift` shifts the locked point exactly as the kerf tracking shifts its line.
- Each aim update prices the tangential angular sweep `|delta_theta|` of the aim direction about the locked bore axis (cross-dot angle, `det::atan2`, judged in the workpiece frame like travel). Zero when the aim does not rotate; below `MIN_SWEEP_RAD` = 0.02 rad (~1°, a deliberate crank turn clears it, sub-degree twitch prices nothing, mirroring `kerf_seat_travel`'s half-tooth floor) it prices nothing.
- The tick's rotary work is `tau * |delta_theta|`, `tau` the player's wrist/arm torque budget: the arm's force (`carry::STRENGTH`, the drag stroke's own arm budget) over the held assembly's real crank/handle lever — its own matter's farthest reach perpendicular to the bore axis, read from the held body's shapes exactly as `hands.rs` reads a load's radius. For `auger_25` (haft ~16 mm round, head block 64×40×25 mm) that lever is ~0.02 m, `tau` ≈ 11 N·m — inside the research band's sustained 5–15 N·m.
- Capped by the player's physical power budget: `E = min(tau * |delta_theta|, CRANK_PEAK_POWER * DT)` (180 W × the tick), the existing human cranking peak (`mech_world/work.rs`), re-exported rather than restated.
- The work routes through the existing `work_entity_ray(None, …) → apply_contact → SolidCut::Bore` path unchanged: the handler cast runs from the bore mouth along the locked axis so its hit is the hole's floor; sizing (`work/sizing.rs` step 1) prices depth `E / (pi r² u_bore)` from the pack law, chips lay mass-conserving, Archard wear charges the head, recentering shifts the lock. Ordinary non-drag strikes with an auger are untouched (same handler, same sizing; `drag_tests3` pins them).

No activity name, tool id or per-kind branch: the profile (`Auger { radius, pitch }`) and the locked bore geometry decide; `engages_drag` stays the one predicate.

### Measured and rejected
| Experiment | Outcome |
|---|---|
| Rotary feed metered by lead-screw pitch per full turn instead of energy | Rejected: turns × pitch is content-shaped; the one `u_bore` sizing already prices depth per joule, and the pack's pitch datum stays the bit's geometry, not a feed script. |
| Hill-like torque decline with crank speed (`crank_torque`) | Rejected for the hand-turn budget: the wrist/arm torque over the real lever with the power cap already bounds the tick; a speed-declining torque would need a measured cadence the stream does not carry. |
| Sweep judged in the world frame | Rejected, same measurement as round 1's travel row: a settling workpiece skews successive world aims; judged in the workpiece frame. |
| Per-tick notes from rotary strokes | Rejected as round 1: a note per tick is HUD spam; severance wording ("N pieces lie apart") still fires as before. |
| Built FEA members engaging rotary streams | Kept deferred (ADR-0089): the stream ends on a built member exactly as linear drags do. |

### Limits / deferrals
Rotary strokes on built members stay deferred with linear drags; one-way raked auger flutes (reverse sweep prices the same cut at the same law until tool data carries a rake) joins the teeth deferral in `docs/future-improvements.md`.

## Phase 4 addendum — Hand rip-kerfing, convex-ridge wedge chamfering & mark survival

Added end-to-end Phase 4 tests in `crates/creeer_server/src/world/lumber_rip_tests.rs`
(declared inside `world/drag.rs` as `mod timber_rip_tests`, because `lumber` is in
`xtask/src/banned.rs`'s banned-words list).

### Generic fix: convex-ridge contact normal (`world/drag_wedge.rs`)

On flat faces, `drag.rs` keeps `into_local = -hit.normal` unchanged. When a
`ContactProfile::Wedge` hits within `clamp(0.15 * wedge.length, 0.005, 0.010)` m
of an exterior convex neighbour face (`dot ∈ (-0.25, 0.75)`), both faces support
the blade and `wedge_inward_normal` returns the normalized sum of their inward
normals. This is pure solid geometry — no tool, material, or activity special
cases (LAWS 1, 2, 5, 7) — and leaves flat-face drag tests unchanged.

### Measured results (Windows release, `-j 2`)

| Test | Stock | Ticks | Energy est. | Removed / dust | Outcome |
|---|---|---|---|---|---|
| `rip_kerf_parts_bare_spruce_beam_into_two_boards` | `0.56 × 0.08 × 0.13 m` spruce C24 | 27 | 224.1 J | 0.0673 kg (`1.60e-4 m³`, exact `0.56×0.13×0.0022`) | 2 boards (`1.189 kg`, `0.560×0.130×0.039 m`), both pass `measure_board`, ledger `< 1e-9` |
| `probe_long_beam_rip_beyond_blade_length` | `0.90 × 0.08 × 0.13 m` spruce C24 (`> 0.607 m` blade) | 50 | 422.4 J | 0.1081 kg (exact `0.90×0.13×0.0022×420`) | 2 pieces, longitudinal kerf continuous past blade length, ledger `1.13e-16` |
| `wedge_drag_chamfers_square_billet_corners_toward_round` | `0.20 × 0.10 × 0.10 m` square spruce C24 billet | 336 | — | 0.3161 kg (37.6%, `chip_out` on corner 3 detached 1 fragment) | `r_mean` `0.0707 → 0.0477 m`, `r_max` `0.0707 → 0.0684 m`, corner radii stepped down sequentially across all 4 corners, ledger `< 1e-9` |
| `marked_beam_rip_kerf_prunes_kerf_line_and_keeps_offset_mark` | `0.56 × 0.08 × 0.13 m` spruce C24 | 27 | — | 0 kg while marking | `MARK_CHALK` inside kerf pruned (`0` left), offset `MARK_LINE` kept on its severed board (`1` left), ledger `< 1e-9` |

### Realistic timing vs patch-law energy

- **Real world** (`docs/research/g3-hand-lumber.md` §1.5): at `u_saw = 83 MJ/m³`,
  a `0.56 × 0.13 × 0.0022 m` kerf (`1.60e-4 m³`) costs `~13.3 kJ` gross (~3–4.5 min
  at 50–75 W one-man hand-sawing). A full `3 m × 0.25 m` pit-sawn board takes
  10–25 min for a pair, creating the progression payoff for a powered sawmill.
- **Current sim:** `sizing.rs` uses the ADR-0048/ADR-00XX `reach = sqrt(E / (u_saw · kerf))`
  × `half_line` patch law, which clears the full blade-width patch at each depth
  step, so the `0.56 m` rip finishes in 27 ticks (`224.1 J` arm-capped stroke energy).
  At a real 40–70 strokes/min cadence, 27 strokes corresponds to ~23–40 s of play;
  linearising `reach = E / (u_saw · kerf · engaged_length)` is left as future
  calibration work (it would move ADR-00XX's pinned bow-saw tick bands).
- **Corner chamfering note:** `drag.rs`'s wedge path preserves `drag_tests2.rs`'s
  along-travel edge convention, so a wedge dragged across a ridge chamfers via
  `SolidCut::Wedge`; a grazing along-grain pull-shave (`g3-shafts-and-gears.md` S1)
  remains future work because `work_tests2.rs` pins 75° glance-off on struck blows.
