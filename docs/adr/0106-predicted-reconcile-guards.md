# ADR-0106: A snapshot that left the avatar stale is skipped whole; an agreeing snapshot applies carried mass

- **Status:** Accepted (fix-audit-save-net-m2m3, renumbered 00XX→0106 at merge). Fixes M2 and M3 of
  `docs/audits/audit-save-net.md` at merge base `964cfe10`. Prediction-local only: no save or
  protocol change (save VERSION 33 / PROTOCOL_VERSION 57 untouched; the wire already carries
  `stale`, `gas` and `load`). The remainder of that audit (M1/M4/M5/M7, m1–m15) stays held and
  is out of scope here.
- **Builds on:** ADR-0025 (predicting nearby bodies), ADR-0043 (a client's frame).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| `Snapshot::stale` (`crates/creeer_net/src/snapshot.rs`) | Bodies the byte budget leaves out are written with their baseline state and listed in `stale`; the doc says a predicting client takes its own state for them | **Taken for nearby bodies, extended to the avatar by skipping.** `History::disagreeing` already treats a stale nearby body as agreeing, and `Templates::add` seeds a stale body from the client's predicted history at `last_input`. The avatar is the one body with history that got no stale treatment — the bug. |
| Sender priority accumulation (`snapshot.rs`, `write`) | A body left out keeps its priority and is re-included next round | **Taken.** The sender is innocent and untouched. Skipping the left-out snapshot whole is safe because the next included snapshot reconciles exactly. |
| `Predicted::afresh` (`predicted/rewind.rs`) | On a rewind, the avatar body is rebuilt with mass `character::DRY + gas + load` | **Taken as the one mass formula.** The agreeing fast path now sets the same mass the same way; there is still one place that decides what the avatar weighs. |
| `character::gas` (`creeer_sim/src/character/mass.rs`) | Jetpack gas is the body mass less `DRY` and the carried load, clamped at 0 | **Taken as the symptom path.** With a ~3 kg tank, a stale body mass after a pickup makes predicted gas 0 while the server thrusts. |
| ADR-0025/0043 (module headers in `predicted.rs`/`rewind.rs`) | Set the prediction back to a snapshot; nothing where it agrees, else rebuilt and replayed, each rewind counted with why | **Taken.** Both fixes sit inside that contract: the stale skip is "nothing to set back to", the mass set is part of "nothing where it agrees" now that mass is known to have changed. |

## Root cause

**M2.** Under snapshot-budget pressure the avatar — an ordinary near body — can be left out of
a snapshot: its entry then carries the baseline state the client was last sent, and its id is
listed in `Snapshot::stale`. `Predicted::reconcile` set `reconciled = tick`, built afresh from
that baseline, and replayed only inputs after `snapshot.last_input`. Inputs the server applied
between the baseline and `last_input` fell out of the replay, so the drawn avatar jumped back
by the walk of those inputs (audit scenario: 5 m/s × 0.167 s ≈ 0.83 m) and forwards again at
the next included snapshot — a visible rubber-band (LAWS 10).

**M3.** `set_gas`/`set_load` only store the server's numbers ("set at the next correction"),
and the correcting rewind path applies them in `afresh`. But the agreeing fast path — the
common case, standing still when a load is picked up — returned without touching body mass.
Predicted jetpack thrust is derived from body mass, so every pickup/drop that otherwise
agreed mispredicted until the error grew into a corrective rewind.

## Decision

Both changes are in `Predicted::reconcile` (`crates/creeer_server/src/predicted/rewind.rs`):

1. **M2 — skip, whole snapshot, before any mutation.** After the fallen/newer-tick guard and
   the avatar-state lookup, before `self.reconciled = Some(tick)`: if `snapshot.stale` contains
   the avatar (the same `binary_search` idiom the nearby-body stale handling uses), return with
   pose, `reconciled`, history, input log and correction counts all unchanged. No other body is
   reconciled from that snapshot either; the next included snapshot carries them.
2. **M3 — apply on the agreeing fast path only.** In the fast path, before returning, set the
   avatar body's mass to `character::DRY + self.gas + self.load` with the same
   `solver.set_mass(&mut body.structure, 0, …)` call shape as `afresh`, guarded on the world
   being non-empty (the avatar is `bodies[0]` by invariant). The solver history is not reset:
   the body did not move, only its mass bookkeeping changed. The disagreeing path already sets
   mass in `afresh` and is untouched. Setters stay store-only, so "set at the next correction"
   remains true in both branches.

Invariants kept: the sender, the wire, `predicted.rs` (struct, setters, `new`), `nearby.rs`,
`smooth.rs` and all save codecs are untouched. No existing test expectation moved.

## Measured and rejected

| Experiment | Result |
|---|---|
| Red tests on base `964cfe10` (commit `8dd2aaeb`) | `reconcile_skips_a_snapshot_that_left_the_avatar_stale`: stale tick-100 snapshot reconciled — `reconciled` Some(100) vs Some(90), pose jumped **0.447 m** (30 walked inputs east at 3 m/s; stale state at input 0, `last_input` 20). `an_agreeing_snapshot_applies_new_gas_and_load`: mass **105 → 105 kg** after `set_load(20.0)` (expected +20 kg ±1 kg). Both staged through a directly built `Predicted` and hand-built `Snapshot`s; no harness edits. |
| After the fix (commit `8afa272b`) | Both tests pass: stale snapshot leaves pose/`reconciled`/counts/log exactly unchanged and the next included agreeing snapshot advances `reconciled` with the pose within 1/1024 m of its state; agreeing snapshots apply +20 kg load and −2 kg gas (3 kg → 1 kg tank) with `rewinds` unchanged, proving the fast path. Full `predicted` module: 7 passed, 3 ignored (26.74 s), including `walking_into_crates_is_predicted` on its unmoved correction bands. |
| Test leg omitted: M3 next-step velocity match (≤1e-6 m/s vs an afresh world) | **Omitted, recorded here.** The mass delta is the direct root-cause assert (mass determines the gas the step derives). A step comparison against an afresh-built world would also differ by the solver-history reset `afresh` performs on a teleported body, so it would measure history handling, not the mass term. |
| Test leg included in limited form: M2 pose error < 1/1024 m | The included snapshot's state is staged from the predicted motion quantised, so the <1-quantum distance is half by construction and half verified after reconcile: exact pose equality is also asserted, and the red run shows a wrong reconcile moves the pose 0.447 m, far over the step. No independent server-truth leg is claimed. |
| Partial reconcile (other bodies from a stale-avatar snapshot) | **Rejected** (lead decision). The audit's expected behaviour is "reconcile skipped"; the next included snapshot carries the nearby bodies, whose own stale handling already covers left-out bodies per body. |
| Applying mass inside `set_gas`/`set_load` | **Rejected** (lead decision). It would change predicted stepping between the `Own` arrival and the next snapshot, which the audit scenario and test do not ask for; agreeing correction applies it, disagreeing rebuild reads it. |
| Forcing the avatar into every snapshot budget (sender side) | **Rejected.** The sender already re-includes left-out bodies by priority growth; the defect was prediction-side, and the wire already names the stale bodies. |

## Residual / out of scope

- M1, M4, M5, M7 and m1–m15 of the save/net audit stay held for their own slices.
- A stale-avatar snapshot also carries nearby bodies' included states that this skip now also
  defers to the next included snapshot. That is the decided whole-snapshot skip; nearby bodies
  keep their own per-body stale treatment in every snapshot that is reconciled.
- Cost: M2 saves a rewind on skipped snapshots. M3 is one `set_mass` on agreeing rounds.
  No new per-tick work; the 5 ms worst server-tick budget (LAWS 11) is unchanged.

## Validation

- Red-first commit `8dd2aaeb`, fix commit `8afa272b` (numbers recorded above).
- Targeted release tests: the two new tests pass; the whole `predicted` filter passes
  (7 passed, 3 ignored) with the crate-walking correction bands unmoved.
- Full-gate result is recorded in the branch's `AGENT_REPORT.md` (gate run on the final tree).
