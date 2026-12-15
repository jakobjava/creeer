# ADR-0102: The laid-id counter survives save/load (no reissue of taken ids)

- **Status:** Proposed (fix-audit-save-net-b2 branch; renumber at merge). Fixes B2 of
  `docs/audits/audit-save-net.md` §B2 at merge base `d9a11eed`. Derivation fix only:
  no save or protocol change (save VERSION 32 / PROTOCOL_VERSION 55 re-checked on
  this base and untouched), no per-tick cost.
- **Builds on:** ADR-0029/0030 (loose and laid items taken from the ground), ADR-0008
  (damaged saves refused, never a crash — not needed here; the save was innocent).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Audit §B2 (`docs/audits/audit-save-net.md` lines 77–105, status row line 755) | Deriving `next_laid` from surviving laid items reissues the id of a laid item taken before the save; offer: derive from laid ∪ taken carrying the `LAID` bit (migration-free), or persist a counter under a version bump | **Taken:** the migration-free derivation, per lead decision. Persisting a counter is rejected below. |
| `laid.rs:42–43` (hand-out) and `loose.rs:152–153` (pickup appends to `taken` only on a fresh `taken_set` insert) | Ids are `LAID \| next_laid` (`LAID = 1 << 63`), monotonic in uninterrupted play; a pickup is told to clients exactly when the id first enters `taken` | **Taken as correct, untouched.** The bug is only that restore broke the monotonicity these two sites rely on. |
| `SavedItems` (`crates/creeer_sim/src/save/items.rs:18–22`) | Already persists `taken` (every picked-up id, in order) and `laid` | **Taken.** The format needs no new counter: everything the derivation needs is already on disk. |
| `next_machine` derivation in the same `from_save` (`max(id + 1)` over saved machines) | Restore derives a monotonic counter from saved ids in the one derivation place | **Taken as the pattern** (LAWS 12: one derivation site), generalised to the union below because machines are never hidden by pickup the way laid items are. |

## Root cause

On base `d9a11eed`, `from_save` rebuilt the counter from laid items only
(`crates/creeer_server/src/world/persist.rs:82–85`):

```rust
this.items.next_laid = (save.items.laid.iter())
    .map(|l| (l.0 & !(1 << 63)) + 1)
    .max()
    .unwrap_or(0);
```

A laid item the player picked up before saving is gone from `laid` but present in
`taken`/`taken_set` (that is what tells clients to stop drawing it). Lay items
`LAID|0`, `LAID|1`; take `LAID|1`; save; reload: derivation yields `next_laid = 1`,
so the next laid item is `LAID|1` again — already in `taken_set`. Picking it up
never appends to `taken` (`loose.rs:152–153`), no `Taken` is sent, and clients keep
drawing/aiming at a ghost until reconnect (LAWS 9/10, in ordinary tidy-up play).

Server-side, the only exit from the `laid` map is `take_lying`
(`crates/creeer_server/src/world/loose.rs:149–155`), which always records the id in
`taken`. So every laid id ever issued is in `laid ∪ taken` in every save —
the union is a complete record of issued ids, with no format change.

## Decision

In `from_save` only (`persist.rs`, the hunk at the former lines 80–85), derive:

```rust
this.items.next_laid = (save.items.laid.iter().map(|l| &l.0))
    .chain(save.items.taken.iter())
    .filter(|id| (**id & (1 << 63)) != 0)
    .map(|id| (*id & !(1 << 63)) + 1)
    .max()
    .unwrap_or(0);
```

- **Laid ∪ taken, both filtered to ids carrying the `LAID` bit.** Scatter ids in
  `taken` have no `LAID` bit (a different numbering range, 49 bits) and must not
  move the counter; the filter test covers exactly that.
- **No version bump** (VERSION 32 / PROTOCOL_VERSION 55 unchanged, re-checked on
  `d9a11eed`): the save already stores every issued id, so persisting a counter
  would grow the format to fix a derivation bug (lead decision, binding).
- Hand-out (`laid.rs`) and pickup (`loose.rs`) untouched.

## Measured and rejected

| Experiment | Result |
|---|---|
| Red test on base `d9a11eed` (commit `3a1cd308`) | `a_laid_id_taken_before_a_save_is_not_reissued_after_it` failed as predicted: third lay after round-trip was `9223372036854775809` (`LAID\|1`, already taken) instead of `9223372036854775810` (`LAID\|2`). The identity/filter leg passed on base, as it must. |
| After the fix | Both new tests pass; `loose_tests::a_*` 8 passed. Third lay is `LAID\|2`, `third ∉ taken_set`, and picking it up appends it to `taken_since(0)` (the `Taken` trigger). |
| Deriving from laid only (status quo) | **Rejected:** the bug above. |
| Deriving from laid ∪ taken without the `LAID`-bit filter | **Rejected.** Scatter taken ids (up to ~2^49) would move the counter by their whole value. Guarded by `a_laid_counter_ignores_taken_ids_without_the_laid_bit`: a decoded save with crafted taken id `1 << 48` and no laid item taken still lays `LAID\|2` next (the identity outcome, from the laid maximum alone). The crafted id stands in for a scatter stone taken before the save — exactly what real saves carry in `taken`. |
| Persisting `next_laid` in `SavedItems` under a version bump | **Rejected** (lead decision). Bumping VERSION 32 and migrating every fixture to store a value derivable from data already saved; the derivation is load-time and complete (see Root cause). |
| Clearing/rebuilding `taken_set` at load | **Rejected.** `taken_set` is correct — it is the counter that was wrong. Touching it would break the ghost-suppression it exists for. |

## Gear-seam note

The gear-mount merge carries `relink_measured_gears` into `world/persist.rs` around
the mech-restore call site (~line 151 on that branch) and after ~line 249. This
fix's hunk sits at lines 80–95, disjoint from both; no gear code was touched, moved
or adapted. On this base there is no relink code in the file (verified by grep).
At merge the lead keeps both hunks.

## Residual / out of scope

- The derivation assumes every id `laid.rs` issues stays reachable in `laid ∪ taken`.
  That holds today (the only server exit from `laid` is `take_lying`, which records
  `taken`; a partial scoop keeps the same id in `laid`). A future path that dropped a
  laid id from both would silently resurrect this bug — the red test above is the
  guard, and any new laid-removal path must go through `take_lying`.
- `loose_tests.rs` was at 386 lines against the 400-line gate. The new tests were
  written compactly (399 lines after fmt) and the knapping test's measurement
  comments were condensed with every number preserved (7655/1143 ticks, cap 20000;
  worst-tick 43/250, 6, 9, 30, 72 → bound 80). Assertions unchanged.
- Picks in the new tests call `ServerWorld::pick` (the handler `Command::Pick`
  dispatches to) rather than the full command route, solely to fit the line gate; the picked-up
  id, pocket and `taken` outcomes are the player's-action outcomes.
- Cost: one load-time pass over `laid` and `taken` (the same iterations restore
  already performs for `taken_set` and the laid map). No per-tick change; the 5 ms
  worst server tick budget (LAWS 11) is untouched.

## Validation

- Red-first commit `3a1cd308`; fix in `persist.rs` (this ADR committed with it).
- Targeted release tests: `a_laid` filter 2 passed (red: 1 failed with
  9223372036854775809 vs 9223372036854775810, 1 passed); `loose_tests::a_` 8 passed.
- `cargo xtask fast`: recorded in `AGENT_REPORT.md` (gate run on final HEAD).
