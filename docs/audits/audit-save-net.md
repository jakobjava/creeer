# Audit — save codecs and the protocol crate (`audit-save-net`, read-only)

Base: `g3 cbde6ae7` (worktree `creeer-agents/audit-save-net`). Read-only bug hunt: nothing was
fixed. Scope read in full: `crates/creeer_sim/src/save/**` (codecs, fixtures, `v*_tests.rs`,
`decoded.rs`, `io.rs`), `crates/creeer_net/**` (protocol) with `creeer_math::codec` beneath it,
and named callers only where a codec/protocol defect crosses (`creeer_server` world persist /
session / predicted / replicate, `creeer_client::planet_net` consumption). `creeer_network`
(shared sim-networks infra) was not audited; no finding crosses there.

Versions on this base: **save `VERSION = 26`** (`crates/creeer_sim/src/save.rs:91`),
**protocol `PROTOCOL_VERSION = 51`** (`crates/creeer_net/src/lib.rs:36`). The parallel
`g3-metal-pool` branch's numbers are not on this base, as the brief expects.

Verification: existing tests only, plus two scratch reproductions (deleted afterwards; the
tracked diff is this file only). Results:

- `cargo test -p creeer_sim --release save::` → **33 passed**, 15 ignored (fixture writers),
  `target/agent-tmp/save-tests.log`.
- `cargo test -p creeer_net --release` → **41 passed**, `target/agent-tmp/net-tests.log`.
- Scratch (temporary test module, since removed): a `MACH` section with `amounts: vec![]`
  round-trips through `Save::from_bytes` **Ok**; `SURR` water `[NaN, ∞]` loads **Ok**;
  a 3000-deep nested `Item::Piece` (≈114 KiB of `ITEM` bytes) decoded on a 2 MiB-stack
  thread dies with `STATUS_STACK_OVERFLOW` (0xc00000fd), not a clean error;
  a version-0 header over current bytes is `Damaged`, but for an incidental reason
  ("a box without volume"), not a version refusal.

Findings are ranked blocker > major > minor. Each gives: player-visible effect, root cause
with `file:line`, a concrete scenario (inputs, physically expected result from first
principles/LAWS, what the code does), severity + frequency/confidence, the failing-first test
a fix branch should write, and save/protocol/perf impact (worst server tick budget 5 ms).

---

## Blockers

### B1. Loading an old save that contains a machine panics the server — honest old saves crash, high confidence

- **Player sees:** load an F7-era (or any pre-powerhouse-expansion) world (matter-of-fact path:
  `Server::load` of a v7-shaped save in today's game) → the server thread panics inside
  `from_save`; the world never comes up. LAWS 10 and the brief's goal ("an older save either
  migrates correctly or is refused loudly — never silently corrupted", here: never crashes)
  are both broken. ADR-0008's contract — damaged/foreign saves are "refused with where, never a
  crash" — is broken on an *honestly written* input, not only a crafted one.
- **Root cause:** `machines_from` (`crates/creeer_sim/src/save/machines.rs:73-121`) performs no
  length, `kind`, or finiteness checks. Restore then indexes blindly:
  `Powerhouse::set_amounts` reads `amounts[0]`, `amounts[1]`, `amounts[2..5]`, `amounts[5..8]`,
  `amounts[8]`, `amounts[9]` (`crates/creeer_sim/src/powerhouse/machine.rs:70-87`, reached via
  `Abstract::restore` at `crates/creeer_sim/src/abstraction/snapshot.rs:80-81`), and stretch
  restore indexes `rates[k]`/`trends[k]` (`crates/creeer_sim/src/abstraction/probe.rs:171-175`).
  Every machine is restored as a `Powerhouse` whatever `kind` says
  (`crates/creeer_server/src/world/persist.rs:149-151`), and `next_machine` is `m.id + 1`
  (`persist.rs:148`), which overflows at `u32::MAX`.
- **Scenario:** the committed v7 fixture itself. `machine_tests.rs:23,36` writes machines with
  `amounts` of length **3** (F7 powerhouse stocks); today's `set_amounts` needs **10**
  (2 tank volumes + 3 species moles + 3 heat stores + air + reactor temperature,
  `machine.rs:62-67`). Years change nothing here — the fixture is honest bytes from a real
  writer version. Expected (ADR-0008): either a migration padding/mapping the old stocks, or
  `Err(Damaged("machine 1: 3 stocks, this game keeps 10"))` at decode. Actual:
  `Save::from_bytes` accepts (verified in scratch), `from_save` panics on the slice/index.
  Note no existing test ever restores the v7 fixture into a server:
  `the_version_7_fixture_keeps_its_machines` is codec-only, which is exactly how this survived.
- **Severity/frequency:** blocker; frequency = every load of a pre-expansion save containing a
  machine (a real player file from F7/G1-era play), plus any future stock-count change repeats
  it. Confidence high (construction + scratch acceptance; panic site is unconditional indexing).
- **Failing-first test:** `loading_the_v7_fixture_into_a_server_does_not_panic`
  (`creeer_server` world tests): `Save::from_bytes(v7_fixture)` → `ServerWorld::from_save`;
  assert it either returns a world whose machine stocks match the F7 numbers under an explicit
  documented mapping, **or** `Save::from_bytes` itself returns `Err(Damaged(_))` — the test must
  pick the branch the fix ADR chooses and assert the other branch's absence (no panic, no
  silent zero-fill). Companion codec test in `save::machine_tests`:
  `a_machine_with_short_amounts_is_damaged_not_a_panic` — `amounts: vec![]`, `vec![0.0; 9]`,
  stretch with 99 rates / 1 trend, `kind: "reactor"`; assert `Err(Damaged(_))` for each from
  `Save::from_bytes`.
- **Impact:** save format: fixing by refusal is format-free; fixing by migration needs the
  stock-mapping decision in one place (LAWS 12). Protocol: none. Perf: none (load-time checks).

### B2. A taken laid id is reissued after save/load — ghost items clients never drop, blocker, high confidence

- **Player sees:** lay small items until they come to rest (automatic), pick up the most
  recently laid one, save, reload, lay another small item, pick *it* up: your client keeps
  drawing and aiming at a stone the server says is gone, until you reconnect. LAWS 9/10
  (core reliable, corrections invisible) broken in ordinary play.
- **Root cause:** `next_laid` is rebuilt from surviving laid items only
  (`crates/creeer_server/src/world/persist.rs:82-85`); ids are handed out as
  `LAID | next_laid` and the counter incremented (`crates/creeer_server/src/world/laid.rs:42-43`);
  a pickup appends to `taken` only when the id is newly inserted into `taken_set`
  (`crates/creeer_server/src/world/loose.rs:152-153`); clients remove a laid item only on the
  `Taken` reliable message. `SavedItems` has no monotonic counter (the save format itself is
  innocent — this is the restore derivation).
- **Scenario (exact):** lay three items → ids `LAID|0, 1, 2` (`LAID = 1<<63`), pick up
  `LAID|2` (now in `taken`), save, reload, lay a fourth. Expected (LAWS 3/12-monotonic ids):
  the new item gets `LAID|3`, never reused. Actual: `next_laid` reloads as 2 (max surviving
  laid id 1, +1), the new item is `LAID|2` — already in `taken_set` — so picking it up never
  appends to `taken`, no `Taken` is sent, clients keep the ghost forever (until reconnect,
  when the full `taken` list is re-told).
- **Severity/frequency:** blocker (honest-play desync of world contents); frequency: needs the
  take-the-last-laid-then-save order — common in tidy-up play, invisible until it lands.
  Confidence high (all four sites read on this base).
- **Failing-first test:** `a_laid_id_taken_before_a_save_is_not_reissued_after_it`
  (server world tests): lay two items, take the second, `to_save`/`from_save`, lay a third;
  assert `third_id ∉ taken_set` and that picking it up appends it to `taken_since(0)`
  (the `Taken` trigger). Asserted ids: `LAID|2` for the third lay.
- **Impact:** save: fix is migration-free (derive the counter from laid ∪ taken ids carrying the
  `LAID` bit in `from_save`, or persist the counter under a version bump — fix branch chooses).
  Protocol: none. Perf: none.

---

## Majors

### M1. A reliable message over ~735 bytes can starve indefinitely behind budget-filling snapshots

- **Player sees:** in a busy world (or a join flood), large spawns/edits at the head of the
  reliable outbox never go out while snapshots keep saturating the byte budget: whole
  structures stay invisible, terrain edits your prediction walks on never arrive. Recovers
  only when the scene quiets. LAWS 10 neighbour-consistency broken.
- **Root cause:** `Pacer::may_send` truncates the length to `SNAPSHOT_MOST`
  (`crates/creeer_net/src/channel.rs:110-113`) while `snapshot_budget`
  (`channel.rs:122-126`) spends essentially all tokens above a ~70-byte reserve every round;
  the caller drains reliable first, then spends the rest on the snapshot
  (`crates/creeer_server/src/session.rs:327-376`).
- **Scenario (arithmetic from the code's own stated budget, `BYTES_PER_SECOND = 32_000`,
  `SEND_EVERY = 2` ticks at 60 Hz → refill 1066⅔ B/round):** steady state with a
  budget-filling snapshot: tokens after refill ≈1067, `snapshot_budget` ≈997, snapshot spends
  it, tokens back to ≈0. `may_send(L)` needs `min(L,1100)+6+326` tokens (packet overheads +
  snapshot floor 192): for `L = 2000`, that is 1432 > 1067 — **never**, round after round,
  while the world stays busy. Threshold: any head message `L ≳ 735 B` (structure `Spawn` of a
  few KB, `Edits` chunk ~950 B, `Inventory`, `Trees`) starves; everything reliable queued
  behind it (FIFO) starves with it. First-principles expectation: the 32 kB/s budget
  (`plan.md` §5: ≤256 kbit/s per client) is a *rate*, so a head message must be sent within a
  bounded number of rounds by reserving its cost or letting it go into bounded debt.
- **Severity/frequency:** major; frequency: any busy scene with a large spawn/edit joining —
  routine multiplayer moments. Confidence high.
- **Failing-first test:** `pacer_sends_a_large_reliable_message_after_the_bucket_drains`
  (`channel.rs` tests): drain the bucket with full-budget snapshots for 100 rounds, queue a
  2000-byte message, keep snapshots filling the budget; assert the message is sent within
  60 rounds (2 s) and the long-run wire rate stays ≤ `BYTES_PER_SECOND` + burst allowance.
  (The existing pacer test sends its 100 kB message first, from a full bucket — it cannot see
  this.)
- **Impact:** protocol only. Perf: reserving head cost slightly reduces snapshot bytes in busy
  rounds (bounded); no tick impact.

### M2. The avatar is reconciled against a stale (baseline) state when the snapshot budget left it out

- **Player sees:** under budget pressure the avatar slides backwards then forwards — a visible
  rubber-band while walking — most noticeable exactly when the world is crowded.
- **Root cause:** stale generation (`crates/creeer_net/src/snapshot.rs:100-115`): bodies the
  budget leaves out are written with their *baseline* state and listed in `Snapshot::stale`;
  the avatar is an ordinary "near" body (`crates/creeer_server/src/session.rs:362-371`), so it
  can be stale-listed. `Predicted::reconcile` has no avatar-stale check: it sets
  `reconciled = tick`, builds afresh from the (old) snapshot state, and replays only inputs
  after `last_input` (`crates/creeer_server/src/predicted/rewind.rs:31-48,61-85`). Nearby
  bodies get the stale treatment via history seeding; the avatar — the one body that always
  has history — does not.
- **Scenario:** walk at 5 m/s; baseline acked 10 ticks (0.167 s) before the snapshot; the round's
  budget leaves the avatar out. Expected: reconcile skipped (next snapshot's priority
  accumulation includes it — the sender already does this for other bodies), pose continuous.
  Actual: inputs the server applied between baseline and `last_input` are dropped from the
  replay; the drawn avatar jumps back ≈5 m/s × 0.167 s ≈ **0.83 m**, then forwards again at
  the next included snapshot — a textbook rubber-band (LAWS 10: "corrections invisible, no
  rubber-banding").
- **Severity/frequency:** major; frequency: budget-exhaustion rounds with motion (crowded/fast
  scenes, join floods). Confidence high (traced both sides).
- **Failing-first test:** `reconcile_skips_a_snapshot_that_left_the_avatar_stale`
  (server predicted tests): snapshot at tick 100 whose avatar state is the tick-90 baseline,
  `stale = [avatar]`; assert predicted pose and `reconciled` are unchanged after reconcile,
  then an included snapshot reconciles exactly (pose error < 1 quantisation step of
  1/1024 m in position).
- **Impact:** protocol/prediction only. Perf: skipping a reconcile *saves* a rewind.

### M3. A load/gas change is not applied when a snapshot agrees with the prediction — stale predicted mass

- **Player sees:** pick up (or drop) a load that otherwise agrees with the server's snapshot:
  the client predicts jetpack thrust from the old mass — with a ~3 kg tank, essentially any
  rock makes it predict no lift-off (or lift on an empty tank) until the error grows into a
  corrective rewind. One avoidable misprediction per load change.
- **Root cause:** `set_gas`/`set_load` only store fields
  (`crates/creeer_server/src/predicted.rs:218-226`, "set at the next correction"); the agreeing
  fast path returns without touching body mass (`crates/creeer_server/src/predicted/rewind.rs:48-54`);
  mass is set only in `afresh` (`rewind.rs:138-142`: `DRY + gas + load`). The predicted step
  derives jetpack gas from body mass (`creeer_sim/src/character/mass.rs`, `jetpack.rs:26`).
- **Scenario:** alone on the ground (the agreeing common case), `set_load(+20 kg)` arrives via
  `Own`; reconcile with an agreeing snapshot. Expected (LAWS 3: carried matter is carried
  mass): predicted body mass increases by exactly 20 kg and the next predicted step matches an
  afresh-built world. Actual: mass unchanged; derived gas low by 20 kg (clamped at 0 with a
  3 kg tank → predicted thrust zero while the server thrusts).
- **Severity/frequency:** major; frequency: every pickup/drop while standing still — the most
  common case. Confidence high.
- **Failing-first test:** `an_agreeing_snapshot_applies_new_gas_and_load` (predicted tests):
  `set_load(20.0)`, reconcile with an agreeing snapshot, assert body mass delta = +20 kg
  (±1 kg from quantisation of `Own.load`, which is sent as f64) and next-step velocity matches
  an afresh world with the new mass within 1e-6 m/s.
- **Impact:** protocol/prediction only. Perf: none (mass bookkeeping on the fast path).

### M4. Mech replication is resent whole every round, unpaced and unculled — a multiple of the whole byte budget

- **Player sees:** one mounted axle anywhere in the world taxes every connected client
  ~120-140 bytes/part × 30/s forever, however far away it is: 15 parts ≈ 57-63 kB/s against
  the client's entire 32 kB/s budget — real bandwidth, fragmentation and loss for everyone,
  for as long as any machine exists. Not a visible pop, but a standing desync/lag risk; also
  server-tick CPU (below).
- **Root cause:** `Session::send` sends the whole `Mech` state every round while any part
  exists and never charges the `Pacer` (`crates/creeer_server/src/session.rs:377-390`, decided
  by `mech_send` at `crates/creeer_server/src/session_mech.rs:29-37`: active → always
  `Unreliable`); built unculled from all parts
  (`crates/creeer_server/src/world/mech.rs:282-329`), sized by
  `crates/creeer_net/src/message/mech_codec.rs:197-218`. `Session::own`
  (`session.rs:305-318`, called every round) likewise bypasses the pacer (~50 B/round).
- **Scenario (budget from first principles, `plan.md` §5 ≤256 kbit/s = 32_000 B/s per client):**
  a world with 15 mech parts: downlink ≥ 15 × ~129 B × 30/s ≈ **58 kB/s on top of** the paced
  snapshot/reliable 32 kB/s — nearly double the budget, fragmenting into multiple unreliable
  packets (losing any fragment loses the whole update). The client already extrapolates angles
  from `speed`; most bytes (spec/pos/axis) are static.
- **Severity/frequency:** major; frequency: whenever any mech part exists (i.e. the G3 loop
  itself). Confidence high.
- **Failing-first test:** `mech_state_stays_within_the_byte_budget` (server tests over
  `SimulatedLink`): world with 20 parts, 600 ticks (10 s); assert total downlink
  ≤ 32_000 × 10 × 1.01 bytes. (Static fields only on `mech_revision` change; angles/speeds
  delta-quantised or charged to the pacer — fix branch chooses.)
- **Impact:** protocol: needs a mech delta/revision scheme within protocol 51's successor.
  Perf (tick): `mech_view()` is rebuilt **and encoded per session per round**
  (`session.rs:382-388` inside the per-session loop) — O(clients × parts) allocation+encode on
  the server tick thread; at 32 clients × 100 parts that is 3200 part-encodes per round before
  fragmentation. Charging to the pacer and sending deltas removes most of it.
  Save: none.

### M5. A snapshot can exceed its budget (and the one-packet size) when many entities leave view at once

- **Player sees:** on respawn teleport, fast crossing of the 660 m view edge, or world reload,
  the world freezes/stales for a burst: the oversize snapshot fragments, losing any fragment
  loses all of it, and the same oversize removals are re-sent whole each round until a copy
  survives.
- **Root cause:** removals from the acked baseline are always emitted
  (`crates/creeer_net/src/snapshot.rs:79-84`) and only *estimated* at 6 bytes each in the
  initial size (`snapshot.rs:101`); the budget check (`snapshot.rs:103-115`) applies only to
  changed states. `encode` (`snapshot.rs:181-211`) therefore exceeds `budget` whenever
  removals alone do. Amplifier: `Session::restart`
  (`crates/creeer_server/src/session.rs:115-129`) does not reset the `Sender`, so a world
  reload writes removals for the entire previous world's baseline in one round.
- **Scenario:** acked baseline of 2000 entities, empty new view, budget 256 B. Expected: each
  packet ≤256 B (the ≤1100 B one-packet bound at `channel.rs:32-33` is the physical reason for
  budgets at all), removals spread over ≈2000×~3 B/256 B ≈ 24 rounds. Actual: one ~6 kB
  snapshot that fragments on the unreliable channel and is resent identically next round.
- **Severity/frequency:** major; frequency: respawn/world-reload/fast-exit moments — exactly
  when the player is looking hardest. Confidence high.
- **Failing-first test:** `removals_are_spread_to_fit_the_budget` (`snapshot/tests.rs`):
  acked baseline 2000 entities, empty view, budget 256; drive `Sender`/`Receiver` rounds;
  assert every `write().len() ≤ 256` and the receiver reaches empty within 60 rounds.
- **Impact:** protocol. Perf: a pending-removal queue in `Sender` is O(1) amortised; removes
  the oversize encode entirely.

### M6. Deeply nested `ITEM` bytes stack-overflow the loader instead of being refused — verified crash

- **Player sees:** opening a crafted/damaged save crashes the loading process outright
  (stack-overflow abort), instead of the promised clean refusal (ADR-0008). In singleplayer
  the game dies; on a dedicated server the host dies on `load`.
- **Root cause:** `Item` decode is recursive with no depth bound:
  `Item::Piece(piece, inside)` decodes `inside: Vec<Item>`
  (`crates/creeer_sim/src/items/codec.rs:170`), reached from `Save::from_bytes` via
  `items_from` (`crates/creeer_sim/src/save/items.rs:64-75`) and `built_from`
  (`save/built.rs:32`). Each nesting level costs only ~38 bytes on the wire
  (tag + minimal `Piece` + count) but consumes a full decode frame stack.
- **Scenario (measured, scratch):** one item-body nested **3000 deep ≈ 114 KiB** of `ITEM`
  bytes, decoded on a 2 MiB-stack thread (the host thread's default spawned size,
  `crates/creeer_server/src/host.rs:116-119`): **`STATUS_STACK_OVERFLOW`, process abort.**
  Depth 500 (≈19 KiB) decoded cleanly. Expected: `Err(Damaged(_))` past a stated depth
  (containers nest shallowly in honest play — a crate in a crate is 2-3 levels; any bound like
  64 is orders of magnitude above honest use and orders below the crash).
- **Severity/frequency:** major; frequency: crafted/damaged saves only (honest writers nest
  ≤ a few levels). Confidence: **confirmed by execution** on this base.
- **Failing-first test:** `a_deeply_nested_item_is_damaged_not_a_crash`
  (`save::items` tests): build the 3000-deep byte string above (iteratively, in the test),
  decode on a spawned 2 MiB-stack thread; assert `Err(SaveError::Damaged(_))` and the thread
  returns. Also assert a depth-32 nest still round-trips (honest containers unaffected).
- **Impact:** save format: a depth limit is decode-only (no version bump needed; honest saves
  are far below any sane bound). Protocol: none (`Item` is not sent on the wire as sim items).
  Perf: none.

### M7. Fixture coverage gaps: v18/v21 fixtures are never read; v12–v15, v22, v25 have no golden; PEOP has no test at all

- **Player sees:** nothing today — this is the hole where tomorrow's silent corruption lives.
  The next save-format edit that breaks a v18/v21/v25 migration (or the pre-18 `PEOP` layout)
  merges green, and players' old saves then load wrong or not at all, discovered in play.
- **Root cause:** `FIXTURES` (`crates/creeer_sim/src/save/decoded.rs:15-32`) lists 16 fixtures,
  but `reads_as_before` is never called for `v18_g3_world` or `v21_g3_world` in any
  non-ignored test (grep-verified; they are read only by the ignored
  `write_decoded_references`). Worse, their *content* doesn't exercise their version's change:
  the v18 fixture is the mech scene with empty `people`/`solids`, so it contains **no `PEOP`
  and no `SOLI` section at all** (section tags verified by scan) — v18's two changes
  (`SOLI` introduction, `PEOP.hurt`/`blade_turned`) are unexercised by it. No fixture files
  exist for v12 (`PITS`), v13 (anchor bump), v14 (`BILT`), v15 (warm cache), v22 (item `Point`
  tag), or v25 (`MECH` node/belt/elem-state as a whole save). `PEOP` has no codec test at any
  version (`people_from` is exercised only incidentally through whole-save scenes whose
  `people` vec is empty). `v25_tests.rs` hand-crafts a *section*, which is good, but no
  whole-save v25 golden pins the version-25 framing end-to-end. Also noted: the docs disagree
  on `BILT`'s version — `save/built.rs:1` says version 13, `save.rs:41-42` says 14 (see Open
  Questions).
- **Scenario:** a fix branch edits `people_from`'s `version >= 18` gate to `>= 19` (or the
  spec-codec pith gate `>= 21` to `>= 22`): every active test still passes (no active fixture
  has `PEOP` at v16/v17 layout or `SOLI` pith at v21), while real v18/v21 saves silently
  desync. Expected (LAWS 10/12, brief's hunt class): every version × domain that has a gate
  has a golden that fails when the gate moves.
- **Severity/frequency:** major as a coverage defect (confidence high, grep/scan-verified);
  player impact is deferred to the first gate edit.
- **Failing-first test:** `the_version_18_and_21_fixtures_read_as_before` — call
  `reads_as_before("v18_g3_world")` and `reads_as_before("v21_g3_world")` in active tests
  (fixtures and references already exist — today this passes trivially, which is the point:
  it makes future gate edits fail). Plus new goldens: v12/v13/v14/v15/v22 whole-save fixtures
  with their domain populated (a `PEOP` with a fallen person for the v17-layout and v18-layout
  pair; assert pre-18 bytes decode `hurt == [0, 1−health, 0, 0]` and v18 bytes round-trip
  exactly), and a whole-save v25 golden with a mounted part + belt + elem-state.
- **Impact:** save only (tests/fixtures). No format change implied.

---

## Minors

### m1. Non-finite floats accepted by `MACH`, `SURR`, `PARK`, `AGES`, mech elem-state and SOLI part records

- **Player sees:** a bit-flipped/crafted save with `NaN`/`∞` in a machine stock, floater
  water, weathering rate, mech twist, or part profile loads "successfully"; `NaN` then spreads
  through tank heads/reactor temperature, buoyancy, or drivetrain state, and the world may
  refuse its *own* next load — a save bricked by its own damage.
- **Root cause:** `r.f64()` instead of `r.finite()` at `save/machines.rs:27,79,87,89,101`
  (stocks, time, stretch, measured), `save.rs:278` (`SURR` water), `save/park.rs:46` (parked
  water), `ageing.rs:99-102` (`Weathering::read`, used by `save/ages.rs:27`),
  `save/mech.rs:351-352` (elem `twist`/`carried`), `save/solids.rs:123-133` (part
  `origin_z`/`length`/profile). Neighbouring sections (`people.rs:53,63`, `pits.rs:28-29`,
  `mech.rs` parts/belts, `trees.rs`, item codec) all use `finite()`, as does
  `Decode for f64` itself (`codec/impls.rs:13-17`). `Item::Made.hold` (`items/codec.rs:197`)
  is deliberately exempt for `∞` ("may be unbounded") but also admits `NaN`.
- **Scenario:** flip one stock word in a valid save to a `NaN` bit pattern. Expected:
  `Err(Damaged(_))` at decode (as `PEOP`/`PITS` already do). Actual: loads; `NaN` enters the
  powerhouse and poisons subsequent steps. (Scratch-verified for `SURR`: `[NaN, ∞]` loads Ok.)
- **Severity/frequency:** minor; frequency: damaged/crafted saves only. Confidence high.
- **Failing-first test:** `nan_in_any_saved_float_is_damaged` (save tests): for each section
  above, take `scene()` + that field set to `NaN` (and separately `∞`), assert
  `Save::from_bytes` returns `Err(Damaged(_))`. For `Made.hold`, assert `∞` still loads and
  `NaN` is refused.
- **Impact:** save decode only; honest writers never emit non-finite here (sim invariant), so
  no valid save changes meaning. No version bump needed.

### m2. Structurally inconsistent saves are accepted: ghost cross-references, duplicate sections/records, incidental version refusal, overflowing counters

- **Player sees:** with a damaged/crafted save: items/built/ages/people/tree-parts for entities
  that don't exist persist and re-save forever; duplicate `BILT` records silently last-win;
  a second `META`/`WRLD` section silently overrides the first; a `next_id` of `u32::MAX`
  eventually wraps in release and reissues live ids; machine id `u32::MAX` wraps
  `next_machine` (`persist.rs:148`). Never a clean "damaged: …" — silent wrong state or
  eventual collision, contradicting ADR-0008 ("indices in range").
- **Root cause:** validation exists only for `ENTS`/`PARK` id uniqueness + `next_id` bound
  (`save.rs:266-273`) and fallen-person parts (`save.rs:306-312`). `ITEM` checks ordering only
  (`save/items.rs:77-85`), `BILT` nothing (`save/built.rs:27-36`), `AGES` ordering only,
  `PEOP` ids never checked (`save/people.rs:48-73`), `TREE` part/buck/limbing/hinged ids never
  checked against the entity set (`save/trees.rs:108-162`), mech hosts/axles/hooks unchecked
  at decode (restore-side `sanitize_*` drops some — `creeer_sim/src/mech_world/persist.rs:93-96`
  — but silently), `SOLI` body/standing/part ids unchecked (`save/solids.rs:104-157`), machine
  ids/kinds/duplicates unchecked. Section framing: `from_sections` assigns
  `meta = Some(body)` etc. (`save.rs:224-238`), so a duplicated tag silently last-wins.
  Version: only `version > VERSION` is refused (`save.rs:211-213`); a `CREEERSV` header with
  version 0 or 1 (never written by any version — v1 is the `CREEDITS` magic) is fed to the v2
  layout and refused only if the misread happens to trip a value check (scratch-verified:
  incidental `"a box without volume"`). Lenient tags: machine stretch/measured accept any
  nonzero flag (`machines.rs:82-102`), mech elem-state maps any tag ≥4 to `Brake` and unknown
  grip/flow codes to `Stuck`/`Forward` (`save/mech.rs:223-249,344-354`), and a v25+ `MECH`
  section truncated exactly at `revision` is accepted with empty elem-state instead of
  `Damaged` (`save/mech.rs:338`, the `remaining() > 0` guard — contrast `solids_from`, which
  correctly errors).
- **Scenario:** take `scene()`, set one `items.bodies` id to `next_id` (9). Expected:
  `Damaged`. Actual: loads; assembly inserts a ghost item body for entity 9, re-saves it
  forever, and the next real body handed id 9 overwrites/conflicts with the ghost. Same shape
  for a duplicated `built` id (last-wins in the `BTreeMap` at `persist.rs:107`), a ghost
  `ages` entry, or `next_id = u32::MAX` (first `add_body` in release wraps to 0, colliding
  with the mech sentinel space).
- **Severity/frequency:** minor (needs a damaged/crafted file; the writer never produces
  these). Confidence high (code-traced; the sorted live∪parked id list needed for the check
  already exists at `save.rs:267-268`).
- **Failing-first test:** `inconsistent_references_are_damaged` (save tests): cases —
  item-body id `= next_id`; duplicated `built` id; duplicated `META` section;
  `PEOP` id not in live∪parked; machine id `u32::MAX`; `CREEERSV` + version 0/1 header;
  v25 `MECH` section cut after `revision`. Assert `Err(SaveError::Damaged(_))` for each.
- **Impact:** save decode only; honest saves unaffected (writer invariants already hold).
  Perf: one binary search per cross-reference at load (the quadratic scan in m7 disappears
  into the same fix).

### m3. `SavedTrees::is_empty` / `SavedMech::is_empty` omit fields — whole sections silently dropped on save

- **Player sees:** (a) dig holes, walk away until tree cells are evicted, autosave on an empty
  server: the `TREE` section vanishes; on load the first step re-processes **every terrain
  edit ever made** (`remake_edited_cells`) — a load hitch that grows with digging history.
  (b) Dismantle every mech part: the `MECH` section vanishes, id counters and revision reset
  to 0 (near-invisible: one forced resync).
- **Root cause:** `SavedTrees::is_empty` ignores `hinged`, `bucks`, `limbing`, `edits`
  (`crates/creeer_sim/src/save/trees.rs:31-38`); `SavedMech::is_empty` ignores
  `next_id`/`next_belt`/`revision`/`elem_state` (`save/mech.rs:27-29`). `Save::to_bytes` gates
  both the section count and the section on these predicates (`save/io.rs:18,21,61-72`).
  (`bucks`/`limbing`/`hinged` imply a part in live states, so the reachable loss is `edits`
  and the mech counters.)
- **Scenario:** `SavedTrees { edits: 7, ..Default::default() }` → `to_bytes`/`from_bytes` →
  comes back `edits: 0` today. Expected: exact round-trip (the section already encodes
  `edits` faithfully when written).
- **Severity/frequency:** minor; frequency: empty-server autosave after digging (a), rare (b).
  Confidence high (predicates read directly).
- **Failing-first test:** `a_trees_section_with_only_edits_seen_round_trips` and mech twin
  (`SavedMech { next_id: 9, revision: 41, .. }`): assert both survive `to_bytes`/`from_bytes`
  unchanged — today both come back empty/default.
- **Impact:** save: no format change (sections already encode the fields). Perf: removes the
  unbounded load-time re-scan; autosave writes a few more bytes when only counters remain.

### m4. Deadwood flags are not saved — weathered branches change colour on load

- **Player sees:** pick up a weathered deadwood branch (or let one be laid), save, load: it is
  drawn in fresh-wood colour. A visible pop (LAWS 4: representation changes must be invisible).
- **Root cause:** `deadwood`/`deadwood_laid` id sets
  (`crates/creeer_server/src/world/items.rs:44-45`) have no counterpart in `SavedItems`
  (`save/items.rs:13-22`) and are not restored (`world/persist.rs:74-89`). The flag is purely
  the weathered-bark colour (`world/loose.rs:15-25`, `world/laid.rs:86-96`).
- **Severity/frequency:** minor (cosmetic), common. Confidence high.
- **Failing-first test:** `a_deadwood_branch_keeps_its_colour_through_a_save` (server tests):
  rouse a branch, save/load, assert `item_colour(id)` is still the weathered token.
- **Impact:** save: two id sets added to `ITEM` (or derive laid deadwood from the item) —
  format addition under a version bump, or an optional trailing field. Protocol/perf: none.

### m5. The world's wind is not saved

- **Player sees:** set a wind (creative command/bench), autosave, restart: the air is calm
  again; every wind-driven machine and drifting body changes behaviour with no explanation.
  (Clients are even told the zeroed wind via `MechNetState`, `world/mech.rs:323-327`.)
- **Root cause:** `sky.wind` (`crates/creeer_sim/src/aero.rs`, set at
  `crates/creeer_server/src/world/mech.rs:224,266`) has no field in `Save`; `from_save` builds
  fresh `Surroundings::of(...)` with wind `ZERO` (`crates/creeer_sim/src/surroundings.rs:54`,
  via `world/boot.rs:24`).
- **Severity/frequency:** minor; frequency: only debug/creative-set wind exists today.
  Confidence high.
- **Failing-first test:** `the_wind_survives_a_save` (server tests): set wind east × 7 m/s,
  save/load, assert loaded `sky.wind` equals it component-wise.
- **Impact:** save: three `f64`s in `META` (version bump) or an optional section. Protocol:
  none (already replicated). Perf: none.

### m6. `write_save` renames without `fsync` — power loss can still zero the newest save

- **Player sees:** machine loses power inside the rename window: the new path exists but its
  bytes never reached disk; the previous good save is gone and the new one reads as damaged.
  Autosave every 60 s keeps the window in regular reach.
- **Root cause:** `write_save` writes `.part` then renames, with no `sync_all` anywhere in the
  write path (`crates/creeer_server/src/host.rs:23-29`). Process-crash safety holds (the
  doc comment's claim); OS-crash/power-loss safety does not on filesystems that persist the
  rename before the data.
- **Severity/frequency:** minor, platform-dependent; frequency: power loss in a millisecond
  window, recurring every autosave. Confidence high (code read; consequence is
  filesystem-dependent).
- **Failing-first test:** fault-injection-free: assert by construction — factor the sync into
  a `#[cfg(test)]`-observable step (or a trait seam) recording call order
  `write → sync_all → rename`, plus a directory-sync attempt after rename where the platform
  allows. (Not unit-testable end-to-end without power-fault injection; say so in the fix ADR.)
- **Impact:** save durability only. Perf: one `sync_all` per autosave (off the tick thread —
  `host.rs` writes on the caller's thread; note a slow sync stalls that thread, not the sim).

### m7. The fallen-persons load check is a linear scan per part

- **Player sees:** nothing (load-time only). With `P` fallen people × ≤15 parts × `L` live
  entities, loading does `P×15×L` comparisons for a check the same function already made free
  by sorting the ids (`save.rs:267-268`): at 32 players, 100k live entities (a maximal
  builder world), ≈48M comparisons — tens of ms of load time, on the load path only. (The
  earlier hunt's 10⁷–10⁸ figure at stress-scene scale was wrong — those bodies are parked,
  ~400 live; see reconciliation.)
- **Root cause:** `let live = |id| entities.iter().any(...)` (`crates/creeer_sim/src/save.rs:307`),
  applied per part at `save.rs:308`.
- **Severity/frequency:** minor (load-time, bounded by live count). Confidence high that the
  scan is linear; medium that it ever matters (needs a huge *live* entity count).
- **Failing-first test:** `a_fallen_persons_wrong_part_is_still_damaged` — behaviour guard
  (scene with many entities + one fallen person; wrong part id → `Err(Damaged(_))`), which
  must pass before *and* after the fix swaps the scan for binary search on the sorted ids
  already built. (A timing assertion would be flaky; the regression guard is the deliverable.)
- **Impact:** save load only. Perf: load-time O(P×15×log L).

### m8. Interpolation draws a body at its future pose for a whole snapshot span (and drops it a span early)

- **Player sees:** with loss creating a long receiver gap (burst of dropped baselines,
  re-acquisition after a stall), a body entering view is frozen at its end-of-gap pose for up
  to ~0.5 s while everything else interpolates, moving at up to its full speed × span ahead of
  where it should be drawn; a departing body disappears a span early. At the normal 2-tick
  span this is ≤33 ms — subtle; over loss gaps it is a visible pop-in/freeze.
- **Root cause:** the between-snapshots branch iterates only the later snapshot's states
  (`crates/creeer_net/src/interp.rs:106-120`): a body absent from the earlier snapshot is drawn
  with `still(sb)` — its later pose, at rest — for the entire span; absent from the later, it
  vanishes from the span's first tick. This contradicts the stated rule that a body is drawn
  from the first snapshot that has it.
- **Scenario:** snapshots at tick 10 (without body X) and tick 30 (X at position P, moving at
  5 m/s). Expected: `sample_at(20)` lacks X; `sample_at(30)` has X at P. Actual:
  `sample_at(20)` has X at P (≈50 m ahead of truth at 5 m/s × 10 ticks... precisely, at its
  tick-30 pose, 10 ticks early).
- **Severity/frequency:** minor (33 ms normally, grows with loss gaps). Confidence high.
- **Failing-first test:** `a_body_is_not_drawn_before_the_snapshot_that_introduces_it`
  (`interp/tests.rs`): snapshots at ticks 10/30 as above; assert `sample_at(20)` lacks the body
  and `sample_at(30)` has it at X; mirror case for early vanish.
- **Impact:** protocol/client draw only. Perf: none (same iteration).

### m9. Vec decoding reserves capacity from the wire count — a crafted packet amplifies ~100× before failing

- **Player sees:** nothing in honest play. Host/operator-facing: a hostile or buggy client
  reserves ~100× its packet size per message on the dedicated server — repeatable
  denial-of-service on the host, from a peer that has not even said hello (the `Inputs` path
  is decoded pre-Hello at `crates/creeer_server/src/server/inbox.rs:63-73`).
- **Root cause:** `Vec<T>` decode trusts the count for capacity: `(0..n).map(T::decode).collect()`
  with `n` from `Reader::count(1)` (`crates/creeer_math/src/codec/impls.rs:67-72`;
  `Reader::count` at `codec.rs:287-293` bounds `n` only by *remaining bytes*). `collect` over a
  range reserves `n × size_of::<T>()` up front. Same pattern in `read_inputs`
  (`crates/creeer_net/src/message/inputs.rs:112-155`, `count(1)` + `collect`, with
  `AvatarInput` ≈136 bytes).
- **Scenario:** a ~1 MB crafted `Inputs` message (the unreliable channel's configured ceiling)
  claiming ~10⁶ inputs: the server reserves ~136 MB before the first element decode fails on
  truncation — per packet, repeatable. Amplification ≈136× payload.
- **Severity/frequency:** minor (not honest-play reachable; conditional crash by repetition).
  Confidence high (pattern read directly; range-collect reservation is std behaviour).
- **Failing-first test:** `vec_decode_reserves_at_most_the_bytes_left` (`codec` tests): a
  truncated vector payload whose count equals the remaining bytes, with `T` sized like
  `AvatarInput` (e.g. `[u64; 17]`), under a counting test allocator; assert reservation
  ≤ ~2× packet length and a clean `Err(DecodeError)`. Fix sketch: decode by pushing without
  trusting the count for capacity (reserve `min(count, remaining/min_encoded)`), keeping
  `count` as the sanity bound only.
- **Impact:** protocol decode (server + client). Perf: honest packets allocate as today.

### m10. A freshly spawned structure can pair told members with current radii/boxes — the `Spawn` is then dropped and the structure invisible

- **Player sees:** a new viewer arriving within 6 ticks of a member split/change sees the
  structure missing (not merely mis-sectioned) until it leaves and re-enters view.
  Narrow window, glaring when it lands.
- **Root cause (two layers):** (a) caller: `Shapes::kind` overrides current `frame()` members
  with the told list but keeps `frame()`'s current radii/boxes
  (`crates/creeer_server/src/replicate.rs:130-139,179-181`); `Told` stores no radii/boxes
  (`replicate.rs:143-148`), and plastic updates send radii/boxes only when members change
  (`replicate.rs:218-222`) — all inside the `SHAPE_EVERY = 6` tick gate (`replicate.rs:25`).
  (b) codec (in scope): `Kind::Structure` encode writes **all** `frame.radii`
  (`crates/creeer_net/src/entity_codec.rs:52-54`) but decode reads only `members.len()` radii
  (`entity_codec.rs:121-123`), then boxes — so a length mismatch desyncs the rest of the
  `Spawn` message and the client silently drops it.
- **Scenario:** a member splits (members 5→6) and radii change within the 6-tick window after
  clients were last told; a new client gets the structure in view. Expected: `Spawn` frame with
  `radii.len() == members.len()`, each radius its member's. Actual: told members (5) with
  current radii (6): decode reads 5 radii, interprets the 6th varint as the boxes flag, and
  the message errors downstream → structure invisible until re-entry.
- **Severity/frequency:** minor (narrow timing window). Confidence high (both layers read).
- **Failing-first test:** `a_structure_spawned_after_a_member_change_has_matching_radii`
  (replicate tests): split a member and change radii inside the window, call `kind` for a
  second viewer; assert `radii.len() == members.len()` and each radius matches its member;
  plus a codec test: a `Frame` with `radii.len() != members.len()` must not silently desync —
  encode should assert/truncate to the members' count (the codec must never emit bytes its
  own decoder misreads).
- **Impact:** protocol. Perf: none.

### m11. `Piece` encode drops `edge` whenever a `working` end is present — save round-trip is lossy for edge+working pieces

- **Player sees:** nothing today (no shipped recipe combines both, and the contact law prefers
  `working` when both are set — physics-neutral). A modder's tool with both an edge and teeth
  would lose its edge on the first save/load.
- **Root cause:** encode matches `(edge, working)` as `(Some, None) → tag 1`,
  `(_, Some(Toothed/Auger/Point)) → tags 2/3/4` (`crates/creeer_sim/src/items/codec.rs:40-66`);
  decode of tags 2-4 sets `edge = None` (`items/codec.rs:87-118`). Construction permits both:
  `tools.rs:122-139` sets `edge` and `working = Toothed` by independent `if`s from recipe data.
- **Scenario:** `Piece { edge: Some(Edge{..}), working: Some(Toothed{..}), .. }` →
  bytes → back: `edge == None`. Expected: exact round-trip (LAWS 10 bit-for-bit is about the
  *world*, but the codec contract is round-trip equality), or the type forbids the combination.
- **Severity/frequency:** minor; frequency: currently zero shipped recipes (axe = edge only,
  bow saw = teeth only, `data/tools.ron:27,31`). Confidence high.
- **Failing-first test:** `a_piece_with_edge_and_teeth_round_trips` (items codec tests):
  construct the combined piece, encode/decode, assert equality.
- **Impact:** save format: preserving both needs a layout change (new tag or a second flag
  byte) under a version bump, or an explicit construction-time refusal of the combination —
  fix branch chooses and records why in an ADR.

### m12. Duplicated and dead codec paths for the same wire values (LAWS 12)

- **Player sees:** nothing today; the risk is the next tag change landing in one copy only and
  silently desyncing `Spawn`/`Segment` streams.
- **Root cause:** three copies of the shape tag scheme in `creeer_net`: `encode_shape`
  (`entity_codec.rs:153-168`), an inline match in `Kind::Segment` decode
  (`entity_codec.rs:104-113`), and full `Encode`/`Decode for Shape` impls in
  `message/inventory.rs:95-123` that **no caller uses** (grep: no `get::<Shape>` /
  `put(shape)` trait use anywhere; `Kind` goes through `encode_shape`). Similarly,
  `Decode for AvatarInput` (`message/inputs.rs:163-170`) decodes via the framed
  `read_inputs` (expecting its own count varint), which is asymmetric with the generic
  `Vec<AvatarInput>` decode (`codec/impls.rs:67-72`) — a future caller mixing the two would
  desync, and nothing warns. (The framed `ClientMessage::Inputs` path is the only live one
  and is symmetric: `write_inputs`/`read_inputs`.)
- **Severity/frequency:** minor (maintenance hazard, no live bug found). Confidence high
  (grep-verified dead impls).
- **Failing-first test:** none behavioural — the fix is deletion/unification proven by the
  existing suite staying green (`cargo test -p creeer_net`), plus one round-trip test per
  `Kind` variant through the single remaining path (partially present in `message/tests.rs`;
  add `Segment` with each shape).
- **Impact:** protocol code only. Perf: none.

### m13. Wire decoders accept non-finite floats in `Command::started`/`Target.seen` and `Machines` views (callers currently guard the worst)

- **Player sees:** nothing in honest play. A crafted client can send `started = NaN`: the
  codec accepts it (`message/command.rs:338,367,374`; `Target.seen` at `command.rs:174`), and
  only a downstream `is_finite` check in `ready_to_swing`
  (`crates/creeer_server/src/world/strikes.rs:143`) saves the server from a never-landing
  swing. `ServerMessage::Machines` floats decode via `r.f64()`
  (`message/server.rs:346-348`), so a hostile/buggy server shows `NaN` on a client panel
  (contrast `Own`/`Age`, which correctly use `finite()` at `server.rs:355-367`).
- **Severity/frequency:** minor (defence-in-depth; today the strike path is guarded, the
  panel path is display-only). Confidence high.
- **Failing-first test:** `a_strike_with_nan_started_is_refused_at_decode`
  (`message/tests.rs`): encode `Command::Strike { started: f64::NAN }` by hand-editing the
  bytes; assert `from_bytes::<ClientMessage>` errors. Same for a `Machines` view with `NaN`
  water.
- **Impact:** protocol decode strictness only. Perf: none.

### m14. Fill edits naming an unknown rock are silently dropped on load (caller, named per brief)

- **Player sees:** load a save whose data packs have fewer rocks than the save's (older packs
  or a foreign planet file): filled spots vanish from the terrain with no message; the next
  save cements the loss. This is the one place the loader neither migrates nor refuses loudly.
- **Root cause:** `from_save` filters `Edit::Fill(_, rock)` with `rock >= rocks.len()` out of
  the rebuilt edit log, silently (`crates/creeer_server/src/world/persist.rs:28-39`).
  (The comment's rationale — a poisoned save must not crash a later blow — is sound; the
  silence is the defect: the host load path reports nothing.)
- **Severity/frequency:** minor; frequency: pack-version mismatch loads (including the honest
  case of opening an older save after a rocks rebalance). Confidence high.
- **Failing-first test:** `a_fill_for_an_unknown_rock_is_refused_loudly` (server tests):
  save with `Fill(brush, 99)` on a 3-rock planet → load must return/produce an explicit
  refusal (or a user-visible warning naming the edit index), and `edits.len()` must not
  silently shrink through a `to_save` round-trip.
- **Impact:** save-load policy (caller). No format change needed if refusal reuses `Damaged`
  at the `Server::load` boundary (`host.rs:52-58`).

### m15. Snapshot emission clones the full baseline per round and encodes changed entries twice; interest search is O(clients × cells) per round

- **Player sees:** nothing directly; this is tick-budget headroom (LAWS 11: worst tick ≤5 ms
  is a bug-gate, not an average). At large live-entity counts the snapshot path grows linearly
  with view size *per client per round*, on the server tick thread.
- **Root cause:** `Sender::write` clones `base_states` (`snapshot.rs:77`) — a full
  `BTreeMap<EntityId, BodyState>` clone with per-entry allocation — every round, then measures
  each changed entry by encoding it (`entry_size`, `snapshot.rs:140-144`) and encodes it again
  for real (`encode`, `snapshot.rs:119-125`): changed bodies cost 2× encode. `Sender` also
  retains `HISTORY = 32` full snapshots per client (`snapshot.rs:126-134`): memory
  ≈ 32 clients × 32 snapshots × view × ~112 B/state (e.g. 10k view ≈ 1.1 GB worst-case; honest
  views are far smaller — this is a scaling bound, not a measurement). Interest:
  `Grid::around` (`interest.rs:37-72`) either scans all occupied cells or walks the view box
  (~70k cells at 660 m / 32 m cells) **per client per round** (`server.rs:240` builds the grid;
  `session.rs:173` queries it) — O(clients × min(cells, box)) with hash lookups in the box
  branch.
- **Scenario:** 32 clients in one dense live world (≥70k occupied cells): per round,
  ≈32 × 70k hash lookups in the box branch alone, plus 32 baseline clones. Expected: snapshot
  emission bounded independently of client count growth (shared baselines are per-client by
  design; the clone and double-encode are not). Actual: linear-in-everything.
- **Severity/frequency:** minor (needs maximal scale to threaten 5 ms; the physics tick blows
  first at those sizes). Confidence: high on the scaling, medium on practical impact.
- **Failing-first test:** `snapshot_write_stays_in_budget_at_scale` (snapshot tests, timing
  with generous margin or an allocation counter): one `Sender::write` over a 20,000-entity
  view with 5% changed must complete in <1 ms release on the dev machine (the 5 ms tick is
  shared with physics; snapshots for all clients together must stay a small fraction).
  Record the measured number in the fix branch's bench notes.
- **Impact:** protocol (sender internals). Perf: improves worst-tick headroom; no wire change.

---

## Suspected, unverified (not findings)

- **Prediction-side avatar sparing vs server policy.** Server-side, avatars are no longer spared
  air/sea (ADR-0023 as implemented: `world.rs:176-179` comment, no `spare()` call server-side),
  which is what makes old saving #2 obsolete (see reconciliation). But prediction `afresh`
  calls `a.spare(0)` when it builds the avatar into an empty prediction world
  (`crates/creeer_server/src/predicted/rewind.rs:128`), and `Surroundings::retain` preserves
  that flag thereafter — so the *predicted* avatar may be spared while the server avatar is
  not, desyncing buoyancy/drag in the prediction only. Needs a lifecycle trace of
  `Predicted::new`/`around` creation beyond this audit's caller scope; if real, it's a minor
  prediction-consistency bug (see m3's neighbourhood), not a codec bug.
- **Version-0/1 `CREEERSV` headers.** Scratch showed rejection, but only incidentally
  (value-check trip). A minimal crafted v0 world might load. Folded into m2's test list
  rather than asserted here.
- **Rotation quantisation idempotence at exact component ties** (e.g. 45°-family quaternions):
  random tests pass (`quant/tests.rs:33-47`); the tie argument says stable, but no exhaustive
  structured sweep exists. Unverified either way.
- **Huge crafted `Hold.offset` values** (i64 quanta → ~10¹⁶ m): walk/thrust are clamped
  server-side (`legs::most`, `jetpack.rs:26` clamp, swim `SWIM_MOST`), and hands plan within
  spare strength — but the full hold path was not traced end-to-end. Suspected safe.
- **`Grid::around` worst-case tick cost** and **Sender memory at stress scale** (m15): scaling
  argued from code, not measured.
- **`PARK` filler statics** (`0.6`/`0.5` at `save/park.rs:14-15`) are hard-coded format filler,
  discarded on read — a LAWS 2 wart in appearance only; verified read back as filler.
- **Unbounded reliable-drain loops in the server inbox** (`server/inbox.rs:31,63` drain until
  empty per client per tick): a flooding UDP client (unsecure auth, `udp.rs:4-6` acknowledges
  the model) could starve the tick. Caller territory (`creeer_server`), named here only
  because the protocol crate's channel config (`channel.rs:47-51`, 32 MiB reliable) sets the
  ceiling. Not verified end-to-end.

---

## Coverage matrix — save versions × domains (on this base)

Legend: ● golden fixture actively read by a non-ignored test · ◐ fixture exists but not
actively read, or read without its domain content · ○ no golden (writer/current-codec tests
only) · — domain did not exist yet. `VERSION = 26` writes all domains present in the row's era.

| Ver | Fixture file | Active reader | New in this version (exercised?) |
|---|---|---|---|
| 1 | `v1_f3_edits.bin` | bespoke (`tests.rs`) | `CREEDITS` edits only ● |
| 2 | `v2_f5_world.bin` | bespoke | META/EDIT/WRLD/ENTS ● |
| 3 | `v3_f6_world.bin` | bespoke | WRLD thermal elongation ● (scene unheated — bytes equal v2's world) |
| 4 | `v4_f6_world.bin` | bespoke | WRLD solver loads ● |
| 5 | `v5_f6_world.bin` (+decoded) | `reads_as_before` | WRLD left energies ● |
| 6 | `v6_f7_world.bin` (+decoded) | `reads_as_before` | PARK ● |
| 7 | `v7_f7_world.bin` (+decoded) | `reads_as_before` (codec only) | MACH ● codec / ○ restore (B1) |
| 8 | `v8_g1_world.bin` (+decoded) | `reads_as_before` | WRLD joints ●; PEOP/system present but scene has no people ○ |
| 9 | `v9_g1_world.bin` (+decoded) | `reads_as_before` | AGES ● |
| 10 | `v10_g1_world.bin` (+decoded) | `reads_as_before` | ITEM (bodies/pockets/taken/laid) ● |
| 11 | `v11_g1_world.bin` (+decoded) | `reads_as_before` | TREE ● except `trunks = 0` in fixture ◐ |
| 12 | — none | — | PITS ○ writer round-trip only |
| 13 | — none | — | WRLD anchor bump ○ |
| 14 | — none | — | BILT ○ `built.rs` unit round-trip only (docs say 13 vs 14 — Open Questions) |
| 15 | — none | — | WRLD warm cache ○ (same ≥15 branches exercised by v16+ fixtures, but no v15 golden) |
| 16 | `v16_g3_world.bin` (+decoded) | `reads_as_before` | MECH (all 8 kinds, 1 belt) ● |
| 17 | `v17_g3_world.bin` (+decoded) | `reads_as_before` | SolidCut plane extent ◐ (scene has no plane cuts — encoding change unexercised by content) |
| 18 | `v18_g3_world.bin` (+decoded) | **never read** | SOLI + PEOP hurt: **absent from fixture** (no SOLI/PEOP sections) ○ |
| 19 | `v19_g3_world.bin` (+decoded) | bespoke (self-consistency, not `reads_as_before`) | WRLD joint batches ● |
| 20 | `v20_g3_world.bin` (+decoded) | `reads_as_before` + bond asserts | SOLI external bonds ● |
| 21 | `v21_g3_world.bin` (+decoded) | **never read** | SOLI pith ◐ (section present; gate `>=21` also exercised via v24/v26 reads) |
| 22 | — none | — | ITEM `Point` tag 4 ○ (codec is tag-driven, version-agnostic reader) |
| 23 | `v23_g3_world.bin` (+decoded) | `reads_as_before` | WRLD cylinder static (tag 3) ● |
| 24 | `v24_g3_world.bin` (+decoded) | `reads_as_before` | SOLI part solids ●; reads-cold at v26 also tested ● |
| 25 | — none (section-level hand-crafted test) | `v25_tests` | MECH node/belt-length/elem-state ◐ (section-level only) |
| 26 | `v26_g3_world.bin` (+decoded) | `reads_as_before` | SOLI heat state ● |

Domains vs fixtures (● = a golden fixture carries the section *and* an active test reads it):
META/EDIT/WRLD/ENTS ● (v2+), SURR ◐ (current-version round-trip only; no fixture carries
`SURR` — `parked_scene` water rides `PARK`, and `the_water_moving_with_floaters_is_kept` is
writer-only), PARK ● (v6+), MACH ● codec / ○ restore, PEOP ○ (no fixture carries it; no codec
test), AGES ● (v9), ITEM ● (v10), TREE ● (v11, `trunks` unexercised >0), PITS ○, BILT ○,
MECH ● (v16+; elem-state only via hand-crafted v25 section test), SOLI ● (v20 bonds, v24
parts, v26 heat; v18 introduction and v21 pith unpinned as goldens).

Protocol (v51): single-version by design — equality-gated at `Hello`
(`server/inbox.rs:83-86`) and `PROTOCOL_ID` (`udp.rs:20`); no versioned decode paths exist in
`creeer_net` (grep: no `.version()` use), so there is no cross-version wire matrix to cover.
Round-trip coverage exists per message family (`message/tests.rs`,
`roundtrip_tests.rs`, `items_tests.rs`, `mech_tests.rs`, `carried_tests.rs`); quantisation
tolerances are pinned at/below their stated values (`quant/tests.rs`: position ≤½ step =
1/2048 m per component vs stated 1/1024 m grid; rotation worst <1e-4 rad over 10⁴ random
quaternions vs stated ~4e-5 rad typical). Gaps are behavioural, not codec-shape: no tests for
M1/M2/M3/M5/m8/m10 scenarios above.

---

## Old-audit reconciliation

### `docs/audits/bug-hunt/saving.md` (11 findings)

| # | Old finding | Verdict on this base | Evidence |
|---|---|---|---|
| 1 | Mech parts on parked hosts deleted next tick | **Fixed** | `mech_before` now counts live **or parked** hosts (`crates/creeer_server/src/world/mech_step.rs:55-77`, comment cites "mech #1") |
| 2 | Loaded/unparked avatars lose sparing; SURR shifts | **Obsolete (fixed by policy inversion)** | Nobody is spared server-side now — avatars are in air/sea as every body (`crates/creeer_server/src/world.rs:176-179`, ADR-0023 implemented), so fresh == loaded == unparked and floater order matches writer order. Residual prediction-side question → Suspected |
| 3 | `next_laid` reissues a taken id | **Still present** | B2 above (`persist.rs:82-85` unchanged in substance) |
| 4 | Short `MACH` stocks panic on load | **Still present, upgraded** | B1 — now also honest-reachable via the v7 fixture (amounts len 3 vs 10 needed) |
| 5 | Non-finite accepted by MACH/SURR/PARK/AGES | **Still present, wider** | m1 — same sites plus mech elem-state and SOLI part records added since |
| 6 | Cross-section references unvalidated | **Still present, wider** | m2 — same gaps plus duplicate sections/records, overflow counters, lenient tags |
| 7 | `is_empty` omits fields; sections dropped | **Still present** | m3 — predicates unchanged (`trees.rs:31-38`, `mech.rs:27-29`) |
| 8 | Deadwood flags not saved (colour pop) | **Still present** | m4 — `SavedItems` still has no deadwood field |
| 9 | Wind not saved | **Still present** | m5 — still no `Save` wind field; zeroed by `Surroundings::of` |
| 10 | Fallen-persons check quadratic | **Still present as written; old quantification was wrong** | m7 — linear scan remains (`save.rs:307`); live-entity scale at stress is ~400, so practical impact is load-time-only at maximal builder scale |
| 11 | `write_save` renames without fsync | **Still present** | m6 — `host.rs:23-29` unchanged |

Sound items re-verified on this base: section framing + skip-unknown + `end()` checks;
`Reader::count` bounded pre-allocation for *counts* (but see m9 for *capacity*);
`BTreeMap` assembly order everywhere checked (`items`, `built`, `part_solids`, `ages`,
`people`, pits are `BTreeMap`s); `PARK` body-count agreement; `PEOP` health clamp on restore
(`people.rs:317`); mech counters raised past restored ids (`mech_world/persist.rs:101-102`);
all-`f64` save floats (no `f32`). New since: mech restore sanitizes degenerate parts/belts at
the one boundary (`mech_world/persist.rs:93-96`) — crafted mech sections are dropped, not
panicked, which is why m2's mech bullets are "silently dropped/defaulted" rather than crashes.

### `docs/audits/bug-hunt/network.md` (8 findings)

| # | Old finding | Verdict on this base | Evidence |
|---|---|---|---|
| 1 | Reliable >~730 B starves behind snapshots | **Still present** | M1 — `channel.rs:110-126` + `session.rs:327-376` unchanged in substance; recomputed threshold ≈735 B |
| 2 | Avatar reconciled against stale state | **Still present** | M2 — `predicted/rewind.rs:31-48` still has no avatar-stale check |
| 3 | Mech replication unpaced/unculled/whole | **Still present** | M4 — `session_mech.rs:29-37` still sends full state every round while active; `own()` still unpaced (`session.rs:305-318`). (The old "empty transition" reliability concern from the mech audit *was* addressed — `MechSend::Reliable` on transition to empty — but the per-round cost stands.) |
| 4 | Snapshot exceeds budget on mass view-exit | **Still present** | M5 — removals still uncapped (`snapshot.rs:79-84,101-115`); `Session::restart` still leaves `Sender` in place (`session.rs:115-129`) |
| 5 | Predicted mass stale on agreeing snapshot | **Still present** | M3 — `set_gas`/`set_load` store-only (`predicted.rs:218-226`); fast path `rewind.rs:48-54` |
| 6 | Interp draws future pose / drops a span early | **Still present** | m8 — `interp.rs:115` `still(sb)` verbatim |
| 7 | Vec decode reserve amplification | **Still present** | m9 — `codec/impls.rs:67-72` and `inputs.rs:115` patterns unchanged |
| 8 | Spawned structure frame mismatch | **Still present** | m10 — `replicate.rs:179-181` + `entity_codec.rs:52-54` vs `121-123` unchanged |

Sound items re-verified: quantisation wrapping/delta exactness and rotation idempotence on
random tests; baseline-miss drop + recovery; input delta codec symmetry (walk/thrust/hold,
including the default-hold first-input edge — `inputs.rs:82,101-107` vs `137-144` agree);
`InputQueue` dedupe/gap/cap behaviour; quintic blend C² (pinned in `interp/clock.rs` tests);
held-rounds atomicity; interest determinism (sorted output); `Hello` protocol+content gating;
walk/thrust magnitude clamps server-side (`legs::most`, jetpack clamp, swim clamp), so crafted
huge inputs saturate rather than explode (hold path: see Suspected).

---

## Scope covered / not covered

**Covered:** all of `crates/creeer_sim/src/save/**` (every codec, fixture, and `v*_tests.rs`),
`crates/creeer_net/src/**` (quant, snapshot, channel, entity/entity_codec, interp+clock,
predict, message/*, interest, link, udp), `creeer_math::codec` beneath both, and the named
callers `world/persist.rs`, `world/mech_step.rs`/`mech.rs`, `session.rs`/`session_mech.rs`,
`server/inbox.rs`, `predicted/rewind.rs`+`nearby.rs`, `replicate.rs`, `client/apply.rs`
(Edits path only), `host.rs` (write/read save), `planet_net.rs` consumption (ack = newest
received snapshot, `client.rs:340`).

**Not covered (by brief):** physics-side `WRLD`/structure codecs beyond their version gates
(literal gates verified, internals not audited for this cycle — the W3-7 rewrite owns them);
`creeer_terrain` edits codec internals (strictness noted, not audited); `creeer_network`;
client rendering of replicated kinds beyond decode-drop behaviour; server systems that consume
decoded values beyond the traced callers (hands/holding force paths, building restore beyond
the traced indexing); thermal/chem/fuel, mech solver internals, drafting/bench.

**Hard-coded constants that should be data (LAWS 2), for the record:** none found in the
protocol/save codecs beyond the `PARK` filler statics (Suspected) and the protocol's own
quantisation scales (wire constants by nature). Pacer/snapshot budgets are protocol policy in
`channel.rs`, not material data.

---

## Open questions for the lead

1. **MACH migration policy (B1):** refuse old-stock saves loudly, or migrate F7 stocks forward?
   If migrate: what is the honest mapping for the 7 stocks F7 didn't have (tanks existed;
   reactor/heat did not — zero-fill is a physics claim, not a default)? Needs an ADR addendum
   either way; refusal is the cheaper honest answer.
2. **`BILT`'s version:** `save/built.rs:1` says v13, `save.rs:41-42` says v14. Since `BILT`
   decode is presence-gated (not version-gated), no save breaks either way — but the header
   chronology should be corrected to whichever `git log` shows, before the next version bump
   cites it.
3. **Prediction sparing intent (Suspected):** is `a.spare(0)` in prediction `afresh` deliberate
   (prediction must not feel air/sea because the character controller models it via the
   `water` depth parameter), or a leftover of the pre-ADR-0023 server policy? Determines
   whether M-adjacent prediction desync in water is a bug or a design.
4. **`is_empty` semantics (m3):** write counters-only sections at the current version
   (format-compatible, proposed) — confirm no reader depends on section absence meaning
   "factory fresh" (mech restore defaults would change from 0 to saved counters only when the
   section is present, which is the point).
5. **Depth bound for nested items (M6):** what is the deepest honest container nest in shipped
   content (crate-in-crate-in-pocket ≈ 3)? 64 gives 20× headroom at ~2.4 KiB worst-case
   crafted size to refusal. The fix branch should pick and document the bound, not tune it to
   the test.
6. **Budget accounting exactness (M5/M1):** should `Sender::write`'s contract become
   "encoded length ≤ budget, always" (assertable), with the header/id-varint estimates made
   exact? That converts two approximate-estimate bugs into one enforceable invariant.
