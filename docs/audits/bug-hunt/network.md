# Bug hunt — network (creeer_net, replication, interpolation, avatar prediction)

Read-only review (no compiling). Scope traced in full: `crates/creeer_net/src`
(codec, quant, snapshot, channel/pacer, link/udp transport, interp + clock,
predict), the underlying `creeer_math::codec`, and the callers in
`creeer_server` (`session.rs`, `server.rs`, `replicate.rs`, `client/*`,
`predicted/*`). Findings are ordered by player impact. Trigger arithmetic uses
the constants in the code (`BYTES_PER_SECOND = 32_000`, `SEND_EVERY = 2` ticks
at 60 Hz, so the pacer refills 1066⅔ bytes per send round).

Excluded as already known (checked first, not repeated): interaction-audit
F3/F8/F10 and ADR-0050's limits (turn-blend velocity matching, loss-only
buffer growth, linear-vs-Hermite reach judging, quantisation floor);
future-improvements networking items (prediction drift, structures absent
from the prediction world, replay cost when the server stalls, look direction
not replicated); LAWS.md's known breaches; and every path ARCHITECTURE.md §5
deletes in wave 3 (legacy tree-cut/notch replication).

## Findings

### 1. A reliable message over ~730 bytes can starve indefinitely behind budget-filling snapshots — desync, confidence high

- **Where:** `crates/creeer_net/src/channel.rs:110-126` (`Pacer::may_send`,
  `Pacer::snapshot_budget`), caller `crates/creeer_server/src/session.rs:319-368`
  (reliable outbox drained first, snapshot spends what is left, every round).
- **Failure scenario:** In a busy world the snapshot fills its budget every
  round (~1100 bytes of moving bodies). The pacer then settles into a fixed
  cycle: tokens after refill ≈1066, `may_send` needs
  `326 + min(len,1100) + 6` (snapshot floor 192 + overheads), and
  `snapshot_budget` spends essentially all tokens above a 70-byte reserve.
  `may_send` therefore never returns true for any head-of-outbox message
  longer than ~730 bytes, round after round, while snapshots keep the world
  moving. A structure `Spawn` (a few KB of nodes/members), an `Edits` chunk
  (~950 bytes), an `Inventory`, or a `Trees` list reaching the head of the
  FIFO outbox is never sent; everything reliable queued behind it (spawns,
  despawns, edits) is stuck with it. The client keeps receiving snapshots
  for entities whose kinds it was never told (invisible) and misses terrain
  edits its prediction walks on. It only recovers when snapshots stop
  saturating the budget long enough for tokens to rebuild to the message's
  cost. The existing pacer test sends its 100 kB message first, while the
  bucket is still full, so it cannot see this.
- **Fix sketch:** Make `snapshot_budget` reserve the head message's cost
  (pass the outbox head length into `Session::send`'s budget), or let a head
  message go into debt after waiting a bounded number of rounds. Stop
  truncating `len` to `SNAPSHOT_MOST` in `may_send`'s cost.
- **Test:** `pacer_sends_a_large_reliable_message_after_the_bucket_drains`
  (`channel.rs` tests): drain the bucket with full-budget snapshots, queue a
  2000-byte message, keep snapshots filling the budget; assert it is sent
  within N rounds and the long-run rate stays within budget + burst.

### 2. The avatar is reconciled against a stale state when the snapshot budget left it out — desync, confidence medium

- **Where:** stale generation `crates/creeer_net/src/snapshot.rs:100-115`;
  avatar is "near" `crates/creeer_server/src/session.rs:354-364`; no stale
  check for the avatar in `crates/creeer_server/src/predicted/rewind.rs:31-48,61-85`
  (caller `crates/creeer_server/src/client/receive.rs:107-114`).
- **Failure scenario:** When a round's budget is exhausted (join flood,
  crowded fast scene), the moving avatar can be omitted like any near body:
  it is listed in `Snapshot::stale` and its state in that snapshot is the
  older baseline state. `Predicted::reconcile` nevertheless sets
  `reconciled = tick`, builds afresh from that old state, and replays only
  inputs after the snapshot's `last_input` — the inputs the server applied
  between the baseline and `last_input` are lost from the prediction
  (at 5 m/s over a 0.1 s baseline age, ~0.5 m). The drawn avatar slides
  backwards, then is corrected forwards again by the next snapshot that
  includes it: a visible rubber-band. Nearby bodies get the stale treatment
  (`Templates::add` seeds them from prediction history); the avatar, the one
  body that always has history, does not.
- **Fix sketch:** In `reconcile`, return before setting `reconciled` when
  `snapshot.stale` contains the avatar (the next snapshot's priority
  accumulation will include it). Optionally also make `Sender` treat the
  avatar as must-include.
- **Test:** `reconcile_skips_a_snapshot_that_left_the_avatar_stale`
  (`predicted/tests.rs`): feed a snapshot whose avatar state is from 10
  ticks earlier with `stale = [avatar]`; assert the predicted pose and
  `reconciled` are unchanged, then an included snapshot reconciles exactly.

### 3. Mech replication is unpaced, unculled, and resent whole every round — perf, confidence high

- **Where:** `crates/creeer_server/src/session.rs:369-374` (sent with every
  round while any part exists; `Pacer` never charged), built by
  `crates/creeer_server/src/world/mech.rs:346-393`, sized by
  `crates/creeer_net/src/message/mech_codec.rs:197-218` (~120-140 bytes/part).
- **Failure scenario:** One mounted axle anywhere in the world taxes every
  connected client ~130 bytes × 30/s forever, however far away it is.
  Fifteen parts ≈ 1.9 kB × 30/s ≈ 57 kB/s — nearly twice the client's whole
  32 kB/s budget (`channel.rs:24`) — on top of the paced snapshot/reliable
  traffic, and large enough to fragment into multiple unreliable packets
  (losing any fragment loses the whole update that round). The client
  already extrapolates part angles from `speed`
  (`creeer_client/src/mech_view.rs:119`), so most of this is static data
  (spec, position, axis) repeated 30 times a second. `Session::own`
  (`session.rs:297-310`) likewise bypasses the pacer, though at only
  ~50 bytes/round.
- **Fix sketch:** Charge mech (and own) traffic to the `Pacer`, latest-wins;
  send topology/static fields only on `mech_revision` change and quantised
  angle/speed deltas in between; cull by distance like other entities.
- **Test:** `mech_state_stays_within_the_byte_budget` (server tests over
  `SimulatedLink`): a world with 20 parts, 600 ticks; assert downlink
  ≤ `BYTES_PER_SECOND` × 1.01, extending the play-scene bandwidth gate.

### 4. A snapshot can exceed its budget and the one-packet size when many entities leave view at once — perf, confidence medium

- **Where:** `crates/creeer_net/src/snapshot.rs:79-84,101,181-211` (removals
  are always emitted and only estimated at 6 bytes each; the budget check at
  `:105` applies only to changed states), limit `crates/creeer_net/src/channel.rs:32-33`.
- **Failure scenario:** Teleport/respawn, a fast crossing of the 600 m view
  edge, or a world reload (`Session::restart` does not reset the `Sender`)
  can put a thousand-plus baseline entities out of view in one round. The
  encoded snapshot then carries every removal — several KB against a budget
  of at most 1100 bytes — contradicting the module's "removals and the
  header always fit" invariant. On the unreliable channel it fragments;
  losing one fragment drops the whole snapshot, and because the client
  never acked it, the next round writes the same oversize removals against
  the same baseline until one survives intact.
- **Fix sketch:** Cap removals per round like changed states: keep a pending
  removal queue in `Sender` and retain the entity in `has` until its removal
  actually went out. Assert `encode(..).len() <= budget` in debug/tests.
- **Test:** `removals_are_spread_to_fit_the_budget` (`snapshot/tests.rs`):
  acked baseline of 2000 entities, empty view, budget 256; assert every
  write is ≤256 bytes and the receiver reaches empty within a bounded
  number of rounds.

### 5. New gas/load mass is not applied when a snapshot agrees with the prediction — wrong physics, confidence high

- **Where:** `crates/creeer_server/src/predicted.rs:203-211` ("set at the
  next correction"), fast path `crates/creeer_server/src/predicted/rewind.rs:48-54`
  returns without touching body mass; mass is only set in `afresh`
  (`rewind.rs:138-142`). The step then derives jetpack gas from the stale
  mass (`creeer_sim/src/character/mass.rs:8-10`, `jetpack.rs:20`).
- **Failure scenario:** The player picks up (or drops) a load, or burns the
  tank to empty, while the prediction otherwise agrees with the snapshot —
  the common case alone on the ground. The agreeing fast path keeps the old
  body mass: after a pickup the derived gas reads low by the load's mass
  (zero if the load exceeds the remaining gas, so the client predicts no
  thrust while the server thrusts); after dropping a load it reads high
  (thrust predicted with an empty tank). Legs also step with the old mass.
  The error persists — rewinds are the only place mass is refreshed — until
  it grows past the agreement tolerance and forces a corrective rewind,
  i.e. exactly one avoidable misprediction per load change.
- **Fix sketch:** On the fast path, adjust body mass by the gas/load deltas
  since the last `afresh` (track applied gas/load; do not double-count burn,
  which the body mass already tracked step by step).
- **Test:** `an_agreeing_snapshot_applies_new_gas_and_load`
  (`predicted/tests.rs`): `set_load(+20)`, reconcile with an agreeing
  snapshot, assert body mass increased by 20 and the next predicted step
  matches a world built afresh with the new mass.

### 6. Interpolation draws a body at its future pose for a whole snapshot span (and drops it a span early) — wrong physics, confidence high

- **Where:** `crates/creeer_net/src/interp.rs:106-120` (`sample_at_derivs`):
  the between-snapshots branch iterates only the later snapshot's states; a
  body absent from the earlier snapshot is drawn with `still(sb)` — its
  later pose, at rest — for the entire span, and a body absent from the
  later snapshot vanishes from the span's first tick.
- **Failure scenario:** With loss creating a long receiver gap (a burst of
  dropped baselines, re-acquisition after a stall), the span can be tens of
  ticks: a body entering view is frozen at its end-of-gap pose for up to
  ~0.5 s while everything else interpolates, moving at up to its full speed
  times the span ahead of where it should be drawn; a departing body
  disappears a span early. At the normal 2-tick span this is a ≤33 ms
  effect, hence minor.
- **Fix sketch:** Show a body only from the snapshot tick that first
  contains it, and until the tick that first lacks it (the same rule the
  held-rounds machinery applies to kinds).
- **Test:** `a_body_is_not_drawn_before_the_snapshot_that_introduces_it`
  (`interp/tests.rs`): snapshots at tick 10 (without the body) and tick 30
  (body at X); assert `sample_at(20)` lacks the body and `sample_at(30)`
  has it at X.

### 7. Vec decoding reserves capacity from the wire count, amplifying a crafted packet ~100× — crash, confidence medium

- **Where:** `crates/creeer_math/src/codec/impls.rs:67-72` (`Vec<T>` decode
  uses `Reader::count(1)` at `codec.rs:282-293`: the count is only bounded
  by remaining *bytes*, then `collect` pre-reserves `count × size_of::<T>()`);
  reached from the network at `crates/creeer_net/src/message/inputs.rs:115`
  (`AvatarInput` ≈120 bytes), caller `crates/creeer_server/src/server.rs:283-293`.
- **Failure scenario:** A crafted `Inputs` message of ~1 MB (the unreliable
  channel's configured ceiling) claiming ~10⁶ inputs makes the dedicated
  server reserve ~120 MB before decoding fails on the first truncated
  input — repeatable per packet, from a client that has not even said
  hello. The same pattern applies to every large `T` (`DVec3` hulls,
  strings), bounded only by each type's encoded minimum being 1 byte in
  `count(1)`.
- **Fix sketch:** Decode sequences by pushing incrementally without trusting
  the count for capacity (or reserve `min(count, remaining/min_encoded)` per
  type); keep `count` as the sanity bound only.
- **Test:** `vec_decode_reserves_at_most_the_bytes_left` (`codec/tests.rs`):
  truncated `Vec<AvatarInput>`-sized payload with count = remaining bytes,
  under a counting allocator; assert reservation ≤ ~2× packet length and
  a clean `Err`.

### 8. A freshly spawned structure mixes told members/nodes with current radii/boxes — minor, confidence medium

- **Where:** `crates/creeer_server/src/replicate.rs:167-178` (`Shapes::kind`
  overrides `frame.members` with the told list but keeps `frame()`'s current
  radii/boxes from `:127-136`); `Told` (`:140-145`) stores no radii/boxes,
  and plastic updates send radii/boxes only when members change (`:216-219`).
- **Failure scenario:** A member splits or changes section within the
  6-tick `SHAPE_EVERY` window after clients were last told, and a new client
  gets the structure in view in that window. Its spawn frame pairs the old
  member list with the new members' radii/boxes (different lengths), so
  members are drawn with the wrong thickness/section — and in the zip-based
  draw paths (`member_runs`, crossings) members past the radii list end are
  skipped — until the next plastic update aligns them.
- **Fix sketch:** Store radii/boxes in `Told` and send the told set together
  at spawn, or send the current consistent frame at spawn and let the
  absolute-valued plastic updates overwrite it for everyone.
- **Test:** `a_structure_spawned_after_a_member_change_has_matching_radii`
  (`replicate/tests.rs`): split a member and change radii inside the window,
  call `kind` for a second viewer; assert `radii.len() == members.len()` and
  each radius matches its member.

## Checked and found sound

- Quantisation: wrapping delta arithmetic is exact; rotation coding is
  idempotent under the tested random rotations; `Rotation::read` rejects
  the all-ones word; snapshot delta flags cover the asleep transition in
  both directions.
- Snapshot baseline/ack recovery: a snapshot whose baseline is missing is
  dropped and the next is written against the last acked tick; priority
  aging gives every changed body its turn within the budget test's bound;
  receivers keep out-of-order snapshots sorted for interpolation.
- Input codec: delta-coded walk/thrust/hold round-trips, including the
  default-hold first-input edge; sequence steps reject zero/overflow.
  `InputQueue` dedupes repeats, inserts late inputs in order, lets gaps
  stand in, and caps a fast client at `QUEUED` (covered by tests).
- Playback clock/blend: the quintic is C² at both ends (pinned numerically),
  run-on taper integrals and derivatives check out, aged-out history falls
  back to cached poses, and the drawn tick never steps except past the
  documented `RESET` threshold.
- Held rounds: every held-type reliable message is preceded by its `Round`
  marker on the single paced path; despawn/spawn replacement within a round
  is applied atomically at the drawn tick.
- Interest grid: deterministic output (sorted by id) on both the occupied-
  cell and box-scan paths; hysteresis (`LEAVE`) prevents edge flapping.
- Transport wrappers (memory link, simulated link/relay, UDP listen/connect
  with protocol-versioned id) showed no player-reachable faults beyond the
  findings above; decode paths reject non-finite floats and out-of-range
  matter, and no production `unwrap`/indexing on network data was found in
  the traced callers.

## Verification

Independent re-trace of every finding (callers, upstream guards and existing
tests), read-only and without compiling. Verdicts:

| # | Verdict | Reason (one line) |
|---|---|---|
| 1 | CONFIRMED | FIFO head is gated only by `Pacer::may_send` (`crates/creeer_net/src/channel.rs:110-113`) while `snapshot_budget` (`channel.rs:122-126`) spends the refill on the snapshot every round (`crates/creeer_server/src/session.rs:319-368`); with budget-filling snapshots the post-refill balance settles near one round's refill (~1067 bytes, shifted up only by the encoder's per-entry slack at `crates/creeer_net/src/snapshot.rs:139-144`), so a few-KB `Spawn`/`Edits` head message starves indefinitely while the world stays saturated. The existing pacer test (`channel.rs:150-183`) sends its 100 kB message first from a full bucket. |
| 2 | CONFIRMED | The avatar is a "near" body that the budget can list in `Snapshot::stale` with its older baseline state (`crates/creeer_server/src/session.rs:354-364`; `crates/creeer_net/src/snapshot.rs:100-115`), but `Predicted::reconcile` sets `reconciled = tick` and replays only inputs after `last_input` with no avatar stale check (`crates/creeer_server/src/predicted/rewind.rs:31-48,61-85`); `History::disagreeing` likewise exempts stale bodies but not the avatar (`crates/creeer_server/src/predicted/nearby.rs:138-145`), unlike the history-seeded stale treatment for nearby bodies (`nearby.rs:372`). |
| 3 | CONFIRMED | `Session::send` sends the whole `Mech` state every round while any part exists and never charges the `Pacer` (`crates/creeer_server/src/session.rs:369-374`; built unculled at `crates/creeer_server/src/world/mech.rs:346-393`), at ~120-140 bytes/part (`crates/creeer_net/src/message/mech_codec.rs:197-218`); `Session::own` (`session.rs:297-310`, called every round at `crates/creeer_server/src/server.rs:372-373`) also bypasses the pacer. Nothing upstream throttles either (the 1 MiB/tick renet allowance at `channel.rs:54-56` is not a budget). |
| 4 | CONFIRMED | Removals from the acked baseline are always pushed into `entries` (`crates/creeer_net/src/snapshot.rs:79-84`) and the budget check at `snapshot.rs:103-115` applies only to changed states, so `encode` (`snapshot.rs:181-211`) can emit several KB of removals against a ≤1100-byte budget/one-packet limit (`channel.rs:32-33`); reachable on respawn teleport (`crates/creeer_server/src/world/people.rs:198-207,235-242`) and world reload, where `Session::restart` leaves the `Sender` (and its baseline) in place (`session.rs:122-136`). |
| 5 | CONFIRMED | `set_gas`/`set_load` only store fields (`crates/creeer_server/src/predicted.rs:203-211`); the agreeing fast path returns without touching body mass (`crates/creeer_server/src/predicted/rewind.rs:48-54`) and mass is set only in `afresh` (`rewind.rs:138-142`), while the step derives jetpack gas from the stale mass (`crates/creeer_sim/src/character/mass.rs:8-10`; `crates/creeer_sim/src/character/jetpack.rs:20`), so a load change shifts derived gas by exactly the load delta until a rewind. (The pure burn-to-empty sub-case is mostly tracked step by step by the body mass itself; the load-change case is the confirmed core. Also reported in this hunt at `body-movement.md` §5 — not in any pre-hunt audit, `future-improvements.md` or LAWS.md.) |
| 6 | CONFIRMED | The between-snapshots branch iterates only the later snapshot's states and draws a body absent from the earlier one at its later pose (`still(sb)`) for the whole span, and drops a body absent from the later one from the span's start (`crates/creeer_net/src/interp.rs:106-120`); held despawns keep the kind alive but cannot supply the missing pose (`crates/creeer_server/src/client/draw.rs:39-41`), contradicting the stated "drawn from the first snapshot that has it" rule (`crates/creeer_server/src/client/held.rs:4-6`). Only ~33 ms at the normal 2-tick span, growing with loss gaps. |
| 7 | CONFIRMED (amplification; crash conditional) | `Vec<T>` decode trusts the wire count for capacity via `collect` over `Reader::count(1)`, which is bounded only by remaining bytes (`crates/creeer_math/src/codec/impls.rs:67-72`; `crates/creeer_math/src/codec.rs:287-293`), reached pre-hello from any renet-connected peer (`crates/creeer_net/src/message/inputs.rs:112-155`; `crates/creeer_server/src/server.rs:283-293`, and the reliable decode at `server.rs:251-252`): a ~1 MB message claiming ~10⁶ `AvatarInput`s (~136 bytes each) reserves ~10² MB before decoding fails. A single packet need not crash a large host; repetition/concurrency is the crash path. |
| 8 | CONFIRMED (understated) | `Shapes::kind` overrides current `frame()` members with the told list but keeps current radii/boxes (`crates/creeer_server/src/replicate.rs:127-136,167-178`), and `Told` stores no radii/boxes (`replicate.rs:140-145`), within the 6-tick `SHAPE_EVERY` gate (`replicate.rs:196-198`); worse, the `Structure` codec writes *all* radii but reads only `members.len()` of them (`crates/creeer_net/src/entity_codec.rs:49-57,124-127`), so a length mismatch corrupts the rest of the `Spawn` and the client silently drops it (`crates/creeer_server/src/client.rs:275-279`), leaving the structure invisible (later `Plastic` is ignored without a kind, `crates/creeer_server/src/client/apply.rs:76-79`) rather than merely mis-sectioned until the next plastic update. Crossings zip-truncates (`crates/creeer_client/src/crossings.rs:101`); `member_runs` index-shifts/falls back (`crates/creeer_client/src/member_runs.rs:117-135`). |

No finding was rated UNREACHABLE, WRONG or KNOWN: none is guarded upstream
(all callers traced above), none misreads the code (two understate their
effect: #7's amplification is larger on the reliable path, #8's spawn can be
lost entirely), and none appears in the pre-hunt audits,
`docs/future-improvements.md` networking items, or LAWS.md's breach list.

Confirmed findings, ranked by what a player notices first:

1. **#1 — reliable starvation.** In a busy world or a join flood, large
   spawns/edits at the outbox head never go out behind budget-filling
   snapshots: whole structures stay invisible and terrain edits the
   prediction walks on never arrive, until the scene quiets down.
2. **#2 — avatar reconciled against stale state.** Under budget pressure the
   player's own avatar slides backwards then forwards (a smoothed
   rubber-band) while walking, the inputs between baseline and snapshot
   having been dropped from the replay.
3. **#5 — stale predicted mass after load change.** Picking up (dropping) a
   load desyncs the predicted jetpack gas by the load's mass — with a 3 kg
   tank, essentially any rock — so the client predicts no lift-off (or lift
   on an empty tank) until the disagreement grows into a correction rewind.
4. **#3 — unpaced mech replication.** Fifteen parts tax every client
   ~57 kB/s on top of the 32 kB/s budget — real bandwidth, fragmentation and
   loss for every connected player, however far from the machine they are,
   for as long as one axle exists anywhere.
5. **#4 — oversize snapshot after mass view-exit.** On respawn/world reload
   with a thousand-plus baseline entities leaving view, the snapshot
   fragments and is resent whole each round until a copy survives: a frozen
   or stale world right after respawn.
6. **#6 — interpolation at the future pose / early vanish.** Entering bodies
   freeze at their end-of-gap pose and departing bodies vanish a span early;
   subtle (one 2-tick span) normally, a visible pop-in/freeze over loss gaps.
7. **#8 — freshly spawned structure frame mismatch.** For a new viewer
   arriving within 6 ticks of a member split: wrong sections, or (via the
   codec truncation) the spawn dropped and the structure invisible until it
   leaves and re-enters view. Narrow window, glaring when it lands.
8. **#7 — crafted-packet allocation amplification.** Not reachable in honest
   play; a hostile or buggy client reserves ~100× its packet size per
   message on the server — a host/operator-facing denial-of-service rather
   than something a player sees coming.
