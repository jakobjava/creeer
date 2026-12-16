# ADR-0111: Snapshot removals are spread to fit the byte budget

- **Status:** Accepted (fix-audit-save-net-m5 branch; renumbered at merge). Fixes M5 of
  `docs/audits/audit-save-net.md` §M5 at merge base `651d205d`. Sender-internal queue
  only: no save or protocol change (save `VERSION` 33 / `PROTOCOL_VERSION` 57 at branch
  base; at merge g3 stood at save 37 / protocol 62, and this change takes neither).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Audit §M5 | Names the root cause (removals always emitted, only estimated at 6 bytes each), the scenario (2000 departed entities, 256 B budget) and the failing-first test | **Taken.** Same scenario and test name; measured red number below. |
| Existing delta snapshots (`snapshot.rs`) | Each snapshot is written against the newest acknowledged one; changed bodies fill the budget by waiting priority, near bodies left out are listed stale | **Taken as the frame.** Removals become a queued part of the same budget spend; changed-entry filling and stale listing are unchanged. |
| `Receiver::read` (`snapshot.rs`) | Rebuilds a snapshot from its baseline copy, applying each entry; a `REMOVED` entry deletes the id | **Taken, unchanged.** A snapshot that removes only a subset is an ordinary snapshot: the receiver's result is the baseline minus that subset, exactly the sender's retained `has`. No receiver change was needed (verified below). |
| `Writer::varint` (LEB128, `creeer_math/src/codec.rs`) | Writes an unsigned number in as few bytes as its seven-bit groups need | **Taken** for exact removal accounting: a removal costs the delta varint plus one flag byte in the encoding. |
| Fixed removals-per-round cap | Emit at most N removals per round regardless of budget | **Rejected.** N cheap sequential removals (2 bytes each) would waste most of a round's budget, while N sparse-id removals (delta varints up to 5 bytes, plus flag) could still exceed it. The budget itself is the true constraint. |
| Cap/fragment at the pacer instead | Let the snapshot be emitted whole and bound the packet size downstream | **Rejected.** That is the audit's defect: the oversize unreliable packet fragments, losing any fragment loses all of it, and the same oversize removals are re-sent whole each round. |
| Receiver tombstones / expiry for departed bodies | New wire behaviour so the receiver drops bodies on its own | **Rejected as unnecessary.** The existing `REMOVED` entry, spread over rounds, reaches the same state with no protocol change. |

## Root cause

At base `651d205d`, `Sender::write` emitted every removal from the acknowledged
baseline in the round it was first seen (`for id in base_states.keys()…` pushing
`(id, None)` entries), and the initial size estimate charged a flat 6 bytes per
removal (`16 + entries.len() * 6 + 3 * listed`). The budget check applied only to
changed states, never to removals. Whenever removals alone exceeded the budget —
a respawn teleport, fast crossing of the 660 m view edge, or a world reload
emptying the view at once — the encoded snapshot exceeded its budget and the
one-packet size, fragmented on the unreliable channel, and was resent whole next
round (the baseline had not advanced) until a copy got through.

Measured on base (failing-first test, commit `3af46941`): an acknowledged
baseline of 2000 sequential entities, then an empty view at a 256-byte budget,
produced a first snapshot of **4006 bytes** (2000 × (1-byte delta + 1 flag byte),
plus header).

## Decision

`Sender` gains a pending-removal queue: a `BTreeSet<EntityId>`, so emission order
is deterministic ascending id. The wire format, `Sender::write`'s signature, and
the `Snapshot`/`Receiver` types are unchanged.

Per `write` round:

1. **Queue sync.** Drop queued ids that are back in view (`seen`) or no longer in
   the acknowledged baseline; add every baseline id not in view. Set semantics
   mean recomputation against the same baseline never duplicates a queue entry.
2. **Removals first.** Emit queued removals in ascending id order while the
   accounted size stays within `budget`: the same 16-byte header allowance as
   before, plus stale-id room (3 bytes per near changed body, as before), plus
   each removal's true encoded cost — the delta varint from the previously
   emitted removal plus the 1-byte `REMOVED` flag. Stop at the first removal
   that does not fit. This accounting is conservative in the merged encoding:
   entries are finally sorted by id, and a changed entry interleaved between two
   removals can only shrink the delta between them, never grow it.
3. **Changed states fill what remains**, exactly as before (`entry_size`
   accounting, waiting priority, never-sent first, near bodies left out listed
   stale).

### `has` / `ever_sent` bookkeeping follows emission, not discovery

- A body leaves `has` (the would-be receiver state recorded in the retained
  snapshot) and `ever_sent` only in the round its removal is emitted. Until
  then it stays in both, because the receiver still has it and retained
  snapshots must keep saying so.
- A queued body that re-enters view before its removal drains drops out of the
  queue: from the receiver's side it never left. If its state still matches the
  baseline it costs no entry that round; if it changed, it is handled as an
  ordinary changed body.
- If the acknowledgement has not advanced, the baseline still contains departed
  bodies, so an already-emitted-but-unacked removal is re-queued by the sync and
  the same first batch can be re-sent. That is necessary, not duplication: a
  snapshot is rebuilt by the receiver from the acknowledged baseline, so a
  snapshot standing on that baseline must carry the removals the receiver may
  not have seen. It is bounded by the budget each round (as the old code was
  unbounded), and once the ack advances past a batch the baseline excludes it
  and the queue moves on.

### Receiver unchanged — verification

`Receiver::read` starts from the baseline snapshot's states and applies entries,
with `REMOVED` deleting the id. A spread snapshot therefore decodes to exactly
the sender's retained `has` for that round (baseline minus the removals emitted
that round, plus the changed states that fit). The failing-first test drives
`Receiver` every round and asserts it reaches empty; a second new test
(`a_body_back_in_view_before_its_removal_drains_is_never_removed`) drives
`Receiver` through a re-entry mid-drain and asserts the intermediate retained
states. No receiver code was touched.

### `Session::restart` sequel

`Session::restart` (`crates/creeer_server/src/session.rs`, owned this wave by the
parallel M1 slice and fenced out here) does not reset the `Sender`, so a world
reload's previous-world baseline is still the delta base. With this fix its
removals now drain within budget instead of bursting, but the stale history,
acknowledgement, priorities and `ever_sent` still carry over. `Sender::reset()`
is added here (clears sent history, acknowledgement, waiting priorities,
`ever_sent` and the pending queue; the next write is whole states against no
baseline) so the sequel is a one-line call-site change for the session owner:
call `self.sender.reset()` in `Session::restart`. Not wired in this slice, by
the fence.

### No version bump

Same wire messages and the same `REMOVED` entries — only spread over more
rounds. A peer with today's receiver applies them identically (that is the
verification above). Save `VERSION` 33 and `PROTOCOL_VERSION` 57 are untouched.

### Cost

The queue is bounded by the departed-entity count. The per-round sync touches
the baseline/queue sets, the same order as the baseline clone the sender already
makes every round; emission selection stops at the budget. No new measurement
was taken: this adds no work beyond the existing per-round baseline handling,
so the worst-tick budget (LAWS 11, 5 ms) is unaffected.

## Measured and rejected

| Experiment | Result |
|---|---|
| Red on base `651d205d` (commit `3af46941`) | `removals_are_spread_to_fit_the_budget` failed round 1: **4006 bytes** over a 256-byte budget. |
| After the fix (commit `6c722f34`) | All 8 snapshot tests pass: the 6 pre-existing tests unmodified (small-count removals at generous budgets encode byte-identically — the same entries in the same sorted order) plus the 2 new tests. In the audit scenario each removal costs 2 bytes (sequential ids), so 120 fit per 256-byte round after the 16-byte allowance and 2000 drain in 17 rounds, within the asserted 60; every round's real `write().len()` is asserted ≤ 256. |
| Removing from `has` at discovery instead of emission | **Rejected.** Retained snapshots would claim the receiver lacks bodies it still has, and a body re-entering view mid-drain would wrongly need a whole-state re-send. The re-entry test guards the emission-time rule. |
| Fixed removals-per-round count | **Rejected** (see Prior work): not budget-true in either direction. |
| Send whole, cap/fragment downstream | **Rejected** (see Prior work): fragment loss loses the whole snapshot and the resend repeats the burst. |
| Receiver-side tombstones/expiry | **Rejected** (see Prior work): protocol change for a state the existing entry already reaches. |
| Wiring `Session::restart` here | **Fenced out, not rejected on merit:** `session.rs` belongs to the parallel M1 slice. `reset()` is provided; the call site is the recorded sequel above. |

## Residual / out of scope

- Departed bodies linger a few extra rounds while their removals drain — the
  honest price of a bounded packet, bounded by the test (17 rounds for 2000
  bodies at 256 B).
- The 16-byte header allowance and the changed-entry `entry_size` accounting are
  kept exactly as today (lead decision); removal accounting is the part made
  exact/conservative here. Degenerate budgets below the header allowance emit no
  removals that round, as they already emitted no changed states; production
  snapshot budgets are far above that floor.
- `Session::restart` still does not reset the `Sender`: sequel recorded above.

## Validation

- Red-first commit `3af46941`, fix commit `6c722f34` (recorded above).
- Targeted: `cargo test -p creeer_net --release snapshot::` — 8 passed
  (6 pre-existing unmodified, 2 new). `cargo clippy -p creeer_net --release
  --all-targets -- -D warnings` clean; `cargo fmt -p creeer_net -- --check`
  clean.
- Full gate: `cargo xtask fast` run once on the final tree (result recorded in
  the branch report).
