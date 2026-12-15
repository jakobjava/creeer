# ADR-00XX: Machine saves restore cannot index are refused at decode

- **Status:** Proposed (fix-audit-save-net-b1 branch; renumber at merge). Fixes B1 of
  `docs/audits/audit-save-net.md` §B1 at merge base `c6b5171a`. Decode-time validation
  only: no save or protocol change (save VERSION 32 / PROTOCOL_VERSION 55 untouched),
  no tick cost.
- **Builds on:** ADR-0008 (damaged saves refused with where, never a crash).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| ADR-0008 | Damaged or foreign saves are refused with where, never a crash | **Taken as the contract.** The B1 fix is a refusal at decode, naming the machine, field and counts. |
| Audit §B1 migration option | Pad/map the F7 fixture's 3 stocks onto today's 10 at load | **Rejected by lead decision** (recorded in the dispatch brief). The F7 writer never had the other 7 stocks; padding would invent stock numbers (LAWS 3/12). Refusal is format-free. |
| Existing save decoders (`park.rs`, `ages.rs`, `items.rs`) | Refuse impossible section contents with `SaveError::Damaged(format!(...))` naming the place | **Taken.** `machines_from` gains the same shape: `machine {index} (id {id}): {field} has {n}; this game keeps 10`. |
| ADR-0092 (terrain finite guards) | Refuse non-finite load quantities naming the field, no clamping | **Taken.** Non-finite machine numbers are refused naming `amounts[k]` / `rates[k]` etc., never clamped or zero-filled. |
| `docs/audits/bug-hunt/saving.md` fix sketch | Validate amounts/rates/trends/scale lengths and kind in `machines_from` | **Taken with one derivation change:** `scale` length is not checked (see Root cause — the probe resizes it before indexing). Its finiteness is checked. |

## Root cause

`machines_from` (`crates/creeer_sim/src/save/machines.rs`) read each machine's kind,
amounts, stretch rates/trends and measured probe with no length, kind or finiteness
checks, and restore then indexed blindly:

- `Powerhouse::set_amounts` (`powerhouse/machine.rs:70-92`, via
  `Abstract::restore`, `abstraction/snapshot.rs:80-81`) reads `amounts[0]`,
  `amounts[1]`, `amounts[2..5]`, `amounts[5..8]`, `amounts[8]` and `amounts[9]`.
  The powerhouse's stocks are **10**: 2 tank volumes + 3 species moles + 3 heat
  stores + air + reactor temperature (`stocks()` lists 10, `amounts()` builds 10).
- Stretch restore (`abstraction/probe.rs:170-184`, `start`) iterates
  `k < rates.len()` indexing `trends[k]`, `ids[k]` and `end[k]`; `ids` and the
  snapshot amounts both have the 10 stocks, so `rates.len() ≤ 10` and
  `trends.len() ≥ rates.len()`. The next probe's correction (`probe.rs:98-119`)
  indexes the old stretch's `rates[k]`/`trends[k]` for `k < 10` (the fresh measured
  rates, one per stock), so both are `≥ 10`. Together: **exactly 10 and 10**.
- The stored measured probe is indexed after restore when the next stretch's
  trends are computed (`probe.rs:237-250`): `r0[k]`, `x0[k]` for `k < 10`. The
  writer stores exactly the measured rates and the middle stocks, 10 each
  (`probe.rs:81-83, 95, 120`). So measured rates/stocks: **exactly 10 each**.
- `scale` is the exception: restore only clones it, and the probe resizes it to
  the measured rates' length (`probe.rs:85`) before any indexing (`probe.rs:104`),
  so its length cannot panic restore. It is finite-checked only.
- Kind: every writer in the tree writes `"powerhouse"` (the server's save path and
  both tools construct real powerhouse snapshots), and restore builds a
  `Powerhouse` for every machine whatever `kind` says
  (`crates/creeer_server/src/world/persist.rs`, kind-blind; that file is owned by
  the deferred B2 slice and untouched here). So an unknown kind on disk would be
  silently restored as a powerhouse: at the codec it is **Damaged** instead.

The committed v7 F7-era fixture is honest bytes with 3-stock machines:
`Save::from_bytes` accepted it and server restore panicked on `amounts[9]`. No
test had ever restored it, which is how this survived.

## Decision

Validate in `machines_from` (decode only, `crates/creeer_sim/src/save/machines.rs`),
per machine, all as `SaveError::Damaged` naming the machine index, its id and the
field:

| Shape on disk | Refusal |
|---|---|
| `amounts` length ≠ 10 (e.g. 0, the F7 fixture's 3, 9) | `machine {i} (id {id}): amounts has {n}; this game keeps 10` |
| `kind` ≠ `"powerhouse"` (e.g. `"reactor"`) | `machine {i} (id {id}): unknown kind {kind:?}; the only kind this game keeps is "powerhouse"` |
| stretch `rates` length ≠ 10 (e.g. 99) | `machine {i} (id {id}): stretch rates has {n}; this game keeps 10` |
| stretch `trends` length ≠ 10 (e.g. 1) | `machine {i} (id {id}): stretch trends has {n}; this game keeps 10` |
| measured rates or stocks length ≠ 10 | `machine {i} (id {id}): measured rates has {n}; this game keeps 10` (likewise stocks) |
| non-finite amount / rate / trend / measured / scale value, or stretch/measured time | `machine {i} (id {id}): {field}[{k}] is not finite` (likewise `time is not finite`) |
| the kept shape (10/10/10, measured 10/10, all finite, kind `"powerhouse"`) | accepted, decoding byte-identically to before — no format change |

Single-gate invariant: for any bytes `Save::from_bytes` accepts, every index
above is in range, so restore of accepted bytes cannot panic on machine shapes.
Bytes the decoder refuses never reach restore at all — which is also how the
audit's server-load scenario is covered without touching the persist slice.

The v7 fixture test now asserts the refusal (Damaged naming machine 0,
`amounts has 3`, keeps 10, plus the existing truncated-bytes loop). The fixture
bytes are untouched. `machine_scene()` in the test file still describes the F7
3-stock shape for the ignored hand-run fixture writer.

## Measured and rejected

| Experiment | Result |
|---|---|
| Red tests on base `c6b5171a` (commit `4037a28e`) | `a_machine_with_short_amounts_is_damaged_not_a_panic` and the updated v7 test both failed: short/unknown-kind/non-finite machines decoded `Ok`. The kept-shape positive control passed on base, as it should. |
| After the fix (commit `3f8cf261`) | Both tests pass; the refusal messages name machine, field and expected-vs-actual counts (e.g. `amounts has 3`, `rates has 99`, `trends has 1`, `amounts[3] is not finite`, `rates[2] is not finite`). Full save suite: 42 passed, 18 ignored. |
| Migrating/padding F7's 3 stocks to 10 | **Rejected** (lead decision). Invents 7 stocks the F7 writer never had; refusal matches ADR-0008 and needs no format change. |
| Guarding at restore in `world/persist.rs` | **Rejected for this slice** (lead decision): that file is dirty on the g3-gear-mount branch and its kind-blind restore/`next_machine` overflow are the deferred B2 slice. The decode gate makes accepted-bytes restore safe without it. |
| Checking `amounts` only (the audit's minimum) | **Rejected as incomplete.** Stretch rates/trends and measured rates/stocks are indexed during restore and the first probe after it; all are derived above and checked. |
| Requiring `scale.len() == 10` | **Rejected as unnecessary.** The probe resizes `scale` to the measured rates before indexing it (`probe.rs:85` before `:104`); a wrong length cannot panic. Finiteness is still checked. |
| Catching the restore panic (`catch_unwind`) at load | **Rejected.** A caught panic names no field or count; decode refusal says where and how much, per ADR-0008. |

## Residual / out of scope

- `save/decoded.rs` still lists `v7_f7_world` in `FIXTURES`; no active test calls
  `reads_as_before("v7_f7_world")` any more (the updated machine test was its only
  caller), but the ignored hand-run `write_decoded_references` tool would now fail
  on v7 if run. That file and `fixtures/*.bin` are forbidden on this branch; the
  lead may drop v7 there at merge. Its `.decoded.bin` reference is now unreachable
  regression bytes, kept untouched per the brief.
- In-memory `Save`s that bypass decode (the tools build real powerhouse snapshots,
  10 stocks — checked) keep their constructors' word. Restore-side hardening of
  those, the kind-blind restore and the `next_machine` overflow stay with B2.
- The machine's position (`at`) is not finite-checked: it is not indexed, and B1's
  prescription covers the snapshot numbers.
- Cost: O(1) integer compares plus one pass over at most ~40 floats per machine,
  at load only. No per-tick cost; the 5 ms worst-tick budget (LAWS 11) is untouched.

## Validation

- Red-first commit `4037a28e`, fix commit `3f8cf261` (recorded above).
- Targeted release tests: `machine_tests` 2 passed, 1 ignored; full `save::`
  suite in `creeer_sim` 42 passed, 18 ignored.
- `cargo xtask fast`: **all steps passed** (file length, banned words, fmt,
  clippy −D warnings, release workspace tests) on this branch.
