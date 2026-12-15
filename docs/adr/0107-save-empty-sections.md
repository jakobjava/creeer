# ADR-0107: A save section is empty only when every field is default

- **Status:** Accepted (fix-audit-save-net-m3, renumbered 00XX→0107 at merge). Fixes m3 of
  `docs/audits/audit-save-net.md` §m3 at merge base `651d205d`. Save-time gating only:
  no save or protocol change (save VERSION 33 and `PROTOCOL_VERSION` 57 re-verified at
  branch start in `crates/creeer_sim/src/save.rs` and `crates/creeer_net/src/lib.rs`),
  no tick cost.
- **Builds on:** ADR-0008 (damaged saves refused with where, never a crash) in spirit:
  a save must also not silently lose state it was handed.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Audit §m3 | Names the two predicates, the dropped-section scenarios, and the failing-first tests | **Taken as the defect report.** The audit's scenarios and test names drive the tests here. |
| `SavedItems::is_empty` (`save/items.rs`) | Lists all 4 fields of `SavedItems` | **Taken as the pattern.** The section is written iff the predicate is false, so the predicate must be the exact negation of "every field is default". |
| `SavedSolids::is_empty` (`save/solids.rs`) | Lists all 3 fields of `SavedSolids` | **Taken as the pattern.** `SavedTrees` and `SavedMech` were the exceptions: both carry scalar fields beside their vectors, and both predicates forgot them. |
| `trees_bytes` / `mech_bytes` (`save/trees.rs`, `save/mech.rs`) | Already encode every omitted field when the section is written | **Taken.** No encoder or decoder change is needed; only the presence gate was wrong. |

## The defect

`Save::to_bytes` (`save/io.rs`) counts and writes the optional `TREE` and `MECH`
sections iff `SavedTrees::is_empty()` / `SavedMech::is_empty()` are false. Both
predicates omitted fields that the sections encode faithfully:

- `SavedTrees::is_empty` omitted `hinged`, `cut_counters`, `node_counters` and
  `edits` (16 fields total; 12 were listed).
- `SavedMech::is_empty` was `parts.is_empty() && belts.is_empty()`, omitting
  `next_id`, `next_belt`, `revision` and `elem_state` (6 fields total; 2 were listed).

So a `SavedTrees { edits: 7, .. }` or a `SavedMech { next_id: 9, revision: 41, .. }`
with nothing else set lost its whole section on save, and came back all-default on
load.

### Reachable-loss analysis (per audit §m3)

- **Trees:** `hinged`, `cut_counters` and `node_counters` normally accompany live
  parts, so a section holding them is usually written anyway because `parts` /
  `cuts` are non-empty. The reachable loss is `edits`: dig holes, walk away until
  the tree cells are evicted, autosave on an empty server — the `TREE` section
  vanishes, and on load the first step re-processes every terrain edit ever made
  (a load hitch that grows with digging history, since `edits` is exactly the
  count of edits already seen).
- **Mech:** dismantle every part and belt — the `MECH` section vanishes, and the
  id counters (`next_id`, `next_belt`), `revision` and any `elem_state` reset to 0.
  Near-invisible in play (one forced resync), but it breaks the "save loaded again
  gives the same simulation" check (LAWS 10) for the counter state.
- The other omitted fields are still covered by the fix and pinned by tests: the
  invariant is structural ("every field feeds the predicate"), not "fields that
  happen to be reachable alone today". A field reachable only beside others today
  becomes silently droppable the day its companions are legitimately emptied.

## Decision

Both predicates now list **every** field of their struct, in struct order, with the
field list repeated in the doc comment (`crates/creeer_sim/src/save/trees.rs`,
`crates/creeer_sim/src/save/mech.rs`). `save/io.rs` is untouched: it already gates
on these predicates, and they were the bug.

**Standing rule:** adding a field to `SavedTrees` or `SavedMech` (and, by the same
pattern, to any saved struct whose section presence is gated by an `is_empty`
predicate) requires adding that field to the predicate in the same commit, plus a
round-trip test with only that field set. The doc comments on both predicates state
this rule. The per-field tests added here (`trees_tests.rs`, `mech_tests.rs`) are
the template: one `Save::to_bytes` → `Save::from_bytes` case per previously omitted
field, plus an all-default identity guard proving a genuinely empty section still
writes nothing.

### Why no VERSION or protocol bump

The wire format does not change: both sections already encode these fields when
written, and a reader at VERSION 33 already decodes them. Only section *presence*
for counter-only states changes. Populated sections (everything the fixtures
carry) serialize byte-identically, so no fixture moves; a save with no `TREE` /
`MECH` section still reads as all-default, exactly as before. Bumping the version
for a gating fix would force reference regenerations across the save suite for no
format gain.

## Measured and rejected

| Experiment | Result |
|---|---|
| Red tests on base `651d205d` (failing-test commit `c994c311`) | `cargo test -p creeer_sim --release round_trips`: 16 matched, 7 passed, 9 failed. Every failure is the dropped-section mode (loaded value all-default): trees `edits: 7`, `hinged: [42]`, `cut_counters: [(42, Cut at 0.6)]`, `node_counters: [(42, 3, 1.5e-5)]`; mech `next_id: 9` + `revision: 41`, `next_id: 9`, `revision: 41`, `next_belt: 4`, `elem_state: [Shaft(1, 4), twist 0.05, carried 180.0, Meshed(1), Forward]` (the `ElemState` literal is copied from the existing fixture construction in `save/v25_tests.rs`). Both all-default identity guards passed on base, as they must after the fix. |
| Fixing only the reachable fields (`edits`, mech counters) | **Rejected.** Leaves `hinged`/`cut_counters`/`node_counters`/`elem_state` droppable and the predicate structurally wrong; the next legitimately-emptied companion field reopens the bug. |
| Always writing `TREE`/`MECH` | **Rejected.** Changes bytes for every genuinely empty save and moves fixture/reference bytes, for no gain over the exact predicate. |
| Editing `save/io.rs` | **Rejected as unnecessary.** It already calls the predicates for both the section count and the section write; the predicates were the whole defect. |
| Bumping save VERSION / protocol | **Rejected.** No format change (see above); existing fixture bytes must not move. |

## Residual / out of scope

- Other sections' predicates were audited by eye for the same pattern:
  `SavedItems` (4/4 fields) and `SavedSolids` (3/3 fields) already list every
  field. Sections gated on plain `Vec::is_empty()` in `save/io.rs` have no scalar
  fields to omit. This slice touches none of them.
- Cost: a handful of integer compares and vector-length checks at save time only.
  The 5 ms worst-tick budget (LAWS 11) and the load path are untouched; the fix
  removes the unbounded load-time terrain-edit re-scan the audit describes.

## Validation

- Failing-test commit `c994c311`; fix in the following commit on this branch.
- After the fix, `cargo test -p creeer_sim --release round_trips`: 16 passed,
  0 failed (515 filtered out) — all 9 previously failing field cases and both
  identity guards pass.
- Full save suite after the fix, `cargo test -p creeer_sim --release save::`:
  `53 passed; 0 failed; 18 ignored` — every fixture test reads its committed
  bytes unchanged; no fixture regenerates in this slice.
- `cargo xtask fast`: file-length, banned-words, dependency-direction, fmt and
  clippy steps pass on this branch; the release-test step result is recorded in
  the branch report (`AGENT_REPORT.md`, uncommitted).
