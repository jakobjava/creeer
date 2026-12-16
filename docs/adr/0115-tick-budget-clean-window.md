# ADR-0115 — Clean-window estimator for the two worst-tick perf tests

Status: accepted pattern, applied 2026-12-16 (`fix-tick-budget-estimator`).

## Context

Two tests gate LAWS 11 (worst tick ≤ 5 ms) with a single maximum over
the whole run:

- `pricking_through_a_sheet_stays_in_the_tick_budget_with_marks_toward_the_cap`
  (`world/transfer_tests3.rs`): worst tick over 3 timed presses.
- `grooved_blank_cut_ticks_stay_in_tick_budget`
  (`world/tick_budget_tests.rs`): worst tick over 3 windows × 10 cut ticks.

On this shared Windows machine the single-sample worst measures
scheduler preemption (parallel agents at 100 % CPU), not compute:
gate logs show medians ≈ 0.5 ms beside worsts of tens of ms, and the
gate burned five runs before passing. The budget itself is sound; the
estimator — one max over everything — cannot tell a preempted tick
from a genuinely expensive one.

## Decision

Both tests adopt the house clean-window estimator (already ratified
on the heat track). Samples are grouped into windows; the score is
the **smallest per-window worst**; the assert is unchanged at
**score ≤ 5.0 ms**. The raw overall worst and the per-window worsts
always print beside the budget, so inflation stays visible, never
hidden. No mean/median substitution, no budget loosening. Fewer
samples than one window never passes vacuously.

Window definitions are adapted so each window contains the expensive
operation — a genuine >5 ms operation then fails *every* window:

- Prick-through: one timed press is one window (its swing contains
  the landing tick over the ≥2000-mark slab plus the scan over a
  dozen solids). 16 presses cycling the original three contour
  points (homogeneous windows — other contour points sit off the
  slab or at different reach and would bias the minimum); the
  unmeasured warmup press is kept.
- Grooved blank: one window is the existing pinned 10-tick scenario
  (all per-tick cell/mass/body pins inside `scenario` unchanged).
  8 windows restage the identical deterministic scenario.

## Prior work

- `world/hot_perf_tests.rs`: 16 batches × 25 hot blows, best =
  min of batch worsts, asserted < 5 ms, first-batch worst printed.
- `solid/tests_hulls.rs`: 5 windows × 8 strokes, clean-window worst
  asserted ≤ 5 ms, overall worst and p50 printed.
- `world/heat_scene.rs::tick_gates_pass`: sliding-window form for
  long scene runs (600 consecutive ticks); the batch form above is
  the same estimator for repeated identical workloads.
- `enclosure_state_tests.rs` (parked perf), `wall_tests.rs`
  (60-node island), `casting_tests2.rs` (freeze step): same
  min-of-window-worsts form at their own budgets.

## Measured and rejected

| Alternative | Why rejected |
|---|---|
| Assert median/mean ≤ 5 ms | Passes sustained genuine cost; LAWS 11 budgets the worst case. Medians stay as printed diagnostics only. |
| Raise the 5 ms budget for load | Weakens the gate (brief forbids); the budget was never the problem. |
| Fixed-size tick windows inside one press swing (prick-through) | Windows missing the landing tick would measure idle stepping — a vacuous pass even if the landing tick genuinely cost 50 ms. |
| Wider contour-point cycling (16 distinct points, measured once) | Per-press worsts varied 0.6–25 ms by point (reach/off-slab geometry), so the minimum would pick the cheapest point type, not a clean run of the original workload. Measured with a temporary per-press mark-count probe (no press changed slab/paper marks: points sit on the printed contour), then restricted to the original three points. |
| Retry the whole test on failure | Hides inflation, identical cost to sampling more windows, worse diagnostics. |

## Sabotage sensitivity proof (run 2026-12-16)

Two layers, both recorded in the agent report for this change:

1. Shipped deterministic sensitivity tests (instant, always on):
   `clean_window_worst_us_rejects_genuine_over_budget_presses` and
   `clean_window_worst_ms_rejects_a_spike_in_every_window` prove the
   estimator arithmetic: over-budget sample in every window ⇒ score
   > 5 ms (assert fails); spike in one window only ⇒ score ≤ 5 ms
   with the raw worst still reported.
2. Recorded busy-work sabotage runs (temporary edit, reverted
   before commit): an 8 ms spin injected inside the timed section
   of every tick/press. Both tests FAILED deterministically:
   grooved blank clean-window worst 11.125 ms (raw 15.192 ms;
   window worsts 11.1–15.2 ms — spin plus genuine ≈3 ms apply);
   prick-through clean-window worst 8140 µs (raw 104223 µs; every
   press median exactly 8000 µs, the spin floor). Exit code 101
   both runs; sabotage edits removed, final diff contains none.

## Consequences

- False-fail is still possible under extreme sustained load (every
  window preempted), but the failure direction is conservative and
  the printed raw worst shows why.
- Test wall time grows (3→16 presses; 3→8 scenario windows); the
  staged workloads and every neighbouring assert are unchanged.
  Measured isolated/serial on the loaded machine, 2026-12-16:
  grooved windows worst 3.797–9.021 ms, clean-window worst
  3.797 ms vs raw 9.021 ms (old single-max assert fails this run);
  prick-through press worsts 2397–11080 µs, clean-window worst
  2397 µs vs raw 11080 µs, median tick 378 µs.
