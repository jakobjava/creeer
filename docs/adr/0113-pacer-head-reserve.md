# ADR-0113: A large reliable head reserves its cost in the pacer bucket

- **Status:** Addendum to ADR-0008's budget paragraph (number assigned at merge by the lead).
- **Context:** `docs/audits/audit-save-net.md` M1.

## Root cause

`Pacer` (`crates/creeer_net/src/channel.rs`) is a token bucket filling at
`BYTES_PER_SECOND = 32_000` B/s, holding at most `BURST = 6_400` B. A send round (every
`SEND_EVERY = 2` ticks at 60 Hz) refills 1066 2/3 B. `may_send` approves a reliable head
only if the bucket pays for the (capped) message, its packet overheads and a snapshot
floor: for a 2000-byte head that is `min(2000, 1100) + 6 + 326 = 1432` tokens.
`snapshot_budget` then spent essentially all remaining tokens on the snapshot, so in
steady state the bucket settled near one refill (about 1067 B) and any head costing more
than that to approve — in practice any message over about 735 B: a structure `Spawn` of a
few KB, an `Edits` chunk, `Inventory`, `Trees` — waited for ever while the scene stayed
busy, with everything queued behind it in FIFO order. The player sees whole structures
invisible and terrain edits never arriving (LAWS 10 neighbour consistency).

## Prior work

- ADR-0008 establishes the token bucket itself: a rate (32 kB/s per client, packet
  headers counted), not a per-round allowance, so a head message is entitled to be sent
  within a bounded time by borrowing against future refill — the audit's first-principles
  expectation.
- The audit's fix sketch (`docs/audits/audit-save-net.md` M1, and
  `docs/audits/bug-hunt/network.md`) is to make the snapshot reserve the head's cost.
  Reserving a waiting head's share before giving the rest to lower-priority traffic is
  the standard priority variant of a token bucket; no new mechanism was invented, only
  adapted to this bucket's floor/cap accounting.
- Alternatives considered: (a) thread the head length explicitly into
  `snapshot_budget(head_len)` — rejected because recording the claim in `may_send` keeps
  `snapshot_budget()`'s signature and leaves the session's rounds untouched apart from
  the guard below; (b) let a large head go into bounded debt whenever the bucket is
  non-negative — rejected because approval would stop protecting the snapshot floor for
  every size, changing the joining-flood behaviour the existing pacer test pins down;
  (c) reserve for every pending head, and (d) reserve but keep the floor — both measured
  and rejected below.

## Decision

`Pacer` gains a `pending` field: this round's refused head, capped exactly as
`may_send` already capped it (`len.min(SNAPSHOT_MOST) + MESSAGE_OVERHEAD`), so the
capped accounting and every public name are unchanged. The one signature change is
`may_send(&self)` becoming `may_send(&mut self)`.

**Clearing rule.** A refusal sets `pending`; an approval clears it, because the approved
head is charged this round by `send` and the snapshot must not reserve for it twice.
`send` never touches `pending`, so the 5-byte `Round` marker `Session::send` sends
through `send` ahead of an approved head cannot clear a claim or send the head twice:
the claim is discharged by the approval itself, and the next blocked head registers its
own claim at its own `may_send` check, before that round's `snapshot_budget` call.
`flush` also clears it: the claim is on this round's snapshot budget only, each round's
checks re-register a still-blocked head, and a head that left the outbox between rounds
(say via `Session::update_view`'s retain) cannot reserve against snapshots for ever.

**Reserve and floor yield.** `snapshot_budget` computes what approving the pending head
will demand next round, when `flush` has reset `round` to 0 (`head_cost`, at most
1106 + 192 + 64 + 70 = 1432 tokens because of the cap). If `head_cost` exceeds one send
round's refill — `BYTES_PER_SECOND * SEND_EVERY / TICK_RATE` = 1066 2/3 B, exactly what
`Session::send` refills per round (`server.rs` passes `SEND_EVERY * DT`, `DT = 1/60`) —
the snapshot may take only the tokens above `head_cost`, down to a minimum of 1 byte
instead of `SNAPSHOT_FLOOR`. The bucket then climbs by about a refill a round until the
head is approved: from a drained bucket the 2000-byte case passes on the second round,
and even from the debt one capped head can leave behind, the climb is linear, so the
yield is bounded (the failing-first test asserts 60 rounds in its drained scenario).
A head costing no more than a refill cannot starve — once any debt is climbed out of at
(refill − floor snapshot) per round, one refill pays for it — so smaller heads keep the
plain budget, clamped to [`SNAPSHOT_FLOOR`, `SNAPSHOT_MOST`] exactly as before.

**Session call site.** `Session::send` needed no change for the signature (it already
holds `&mut self`, so its `may_send` call reborrows the field), and one guard:
`snapshot_budget() - 1` became `snapshot_budget().saturating_sub(1)`, so a yielding
budget of 1 leaves 0 bytes for snapshot entries that round instead of underflowing.
`Sender::write` handles a 0 entry budget (read in `snapshot.rs`): the header and
removals are still emitted, changed bodies over budget are skipped and near ones
stale-listed; the snapshot message still goes out every round and is charged its true
encoded length by `pacer.snapshot`, so the reserve target can be undershot only by a
header's worth of bytes, which the next refill covers.

**Why the existing pacer test still holds, unmodified.**
`the_pacer_spends_no_more_than_the_budget_and_lets_everything_through` sends a 100 kB
head from a full bucket (approved at once, no claim) followed by 2000 messages of
40 bytes (capped head cost 372 tokens, under one refill), so every round takes the plain
budget and the arithmetic is identical to before the fix: same spent total, same round
the outbox empties, same full-snapshot rounds. The rate assertion is the bucket identity
and is untouched by pacing order.

## Measured and rejected

Failing-first test `pacer_sends_a_large_reliable_message_after_the_bucket_drains`
(drain 100 rounds of full snapshots, 2000-byte head, snapshots keep filling the budget;
assert sent within 60 rounds and total spent ≤ 32,000 B/s × elapsed + burst):

| Variant | 2000 B head after drain | Existing pacer test |
|---|---|---|
| Base (`651d205d`) | never sent in 200 rounds (test cap; red commit) | passes (full snapshots 176 rounds in simulation) |
| (c) Yield to 1 B for *any* pending head | sent round 2 | full-snapshot rounds fall to 101 — the assertion is `> 100`, a margin of one round |
| (d) Reserve the head cost but keep the 192 B floor | sent round 2 | full-snapshot rounds fall to 52 — fails the existing assertion |
| Chosen: reserve/yield only when head cost > one refill | sent round 2 in simulation; Rust test green within the 60-round bound | dynamics unchanged (all its heads cost ≤ one refill); Rust test green |

Variants (c) and (d) were measured with an arithmetic simulation of the pacer's own
equations (same constants, refill and charges as `channel.rs`); the base and chosen
rows are also Rust test outcomes.

## Consequences

- No wire-format change: the same messages go out in the same reliable FIFO order; only
  their round timing changes. Honest wire bytes are identical, so no save or protocol
  version bump (base at merge: save 37 / protocol 62, unchanged by this branch).
- Snapshot bytes dip in the rounds a large head is waiting (bounded above), which is the
  rate the budget always allowed; the long-run rate stays within 32 kB/s plus the
  existing burst allowance, as the failing-first test asserts over the whole run.
- Pacer arithmetic stays O(1) per call with no allocation, so the worst server tick is
  unchanged (LAWS 11); no measurement was needed beyond the gate.
