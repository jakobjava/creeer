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
   perpendicular to `into` (the surface tangent), taken along the
   contact's edge axis for a saw (the blade's length — so kerf plane
   orientation follows the hand) and along the push for a wedge (edge
   across the push by the same grain/turned rule `work_body` uses).
   The contact itself is the existing `Contact` struct through the
   existing `apply_contact`: no second cut path, no drag law in sizing.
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
   `lay_mark_contact`.
4. **Scribe drag.** A marker point's streamed aims resolve a hit exactly
   as `work_body` does (the hit-finding is extracted to one helper both
   use) and call `lay_mark_contact` unchanged — successive ticks join
   through `lay_mark`'s coalescing, cap and refusal rules as they stand.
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
   with Use held, a tool in hand and the crosshair on a body, the client
   streams `DragAim` per frame and suppresses the discrete repeat-swing
   for those ticks (the press swing still lands once, starting the
   kerf/mark); releasing Use sends `held: false`. No cut is predicted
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
  arm-capped `E_tick = 4.6 J` → groove depth
  `√(0.28·E/denom) ≈ 1.5 mm`, asserted band `[0.4, 5] mm` at the path
  midpoint, removed volume > 0, ledger exact. (There is no `u_chisel`
  band to assert against — see Context; this integral *is* the wedge
  energy law, and the stroke energy feeds it unchanged.)
- **Slow scratch** (test 5b: spokeshave, 0.1 mm/tick): sizing plans
  `depth ≈ 0.75 · travel ≈ 0.075 mm`, but the clip culls it (below) —
  asserted as planned-depth-≤0.1 mm + culled-to-nothing in the sim,
  and never-gouges-past-the-band through the player stream.

## Perf (measured, test 7)

Staged blank: 150 box cells (`from_cells` grid, the brief's ≥150-cell
mid-carve worst case), saw dragging at 8 mm/tick, isolated run
(`--test-threads=1`): no-stream baseline median ≈0.8 ms (worst 5.4 ms —
a periodic harness spike the baseline itself carries); drag ticks
after the first-cut coalesce: median ≈2 ms, worst mid-carve tick
4.1 ms — inside the 5 ms gate. Stream: **36 bytes/tick**. The first
cut tick costs ≈8 ms once (102 coplanar merges of the pristine grid
in one `apply` — a blank carved to that state arrives incrementally,
never in one tick). In the parallel suite every wall-clock tick
inflates with neighbour contention (baseline worst 9.3 ms in the same
run), so the test asserts the median and prints worsts beside it.

Two findings costed real time and are recorded honestly:

- **Physics-hull merging was O(n²) rescans** (40–60 ms a commit at
  170 cells): rewritten as bbox-priced lazy-heap agglomerative
  merging with bit-identical merge choices (same hulls, verified by
  the existing sim/server suites). Commit body-build fell to ~17 ms,
  of which parry `Hull::new` over the merged groups' vertices is
  ~15 ms (~15 µs/point) — a pre-existing engine limit a discrete
  strike commit pays identically; filed in future-improvements.
- A wedge-notched blank holding 150 *refused-merge* cells therefore
  still commits at ~17 ms/tick (measured, ticks printed in-session
  during development): not drag-introduced and not fixed here beyond
  the merge pricing above.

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
`Target`; round-trip coverage added to the net message tests. Stream
size measured in the perf test (encoded `DragAim` bytes/tick).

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
- Physics-hull rebuild cost at ≥150 refused-merge cells (parry
  `Hull::new` ~15 µs/point dominates commit; measured ~17 ms).

## Consequences

Protocol 56 clients/servers only. One `apply_contact` path now carries
hand strikes, powered contacts and hand strokes; `work_body` and
`powered_contact` share the hit/emission helpers with the drag path, so
the next motion source (auger turns) adds a caller, not a pipeline.
