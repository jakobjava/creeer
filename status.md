# Status (2026-12-11)

Current truth only. Vision and roadmap: `plan.md`. Milestones: `docs/milestones/`. Decisions: `docs/adr/README.md`.

## Resume here (stopped by the user, 2026-12-11 evening)

**Playtest 2026-12-11 fixes, all merged into `g3` and pushed (`0bc5cdbf`):** fix-aim (one look ray finds the
tree; the blow carries the aimed point and cuts there; protocol 46), fix-looks (felled leaf colour, no
shared-face rings), fix-stake (stake follows the crosshair, rests on the ground), fix-carry (beams across
both hands), fix-aim-perf (one decode per solid for aiming). User: "already 10x better".

**W3-7 crowned-solid: stopped mid-way, NOT merged.** Branch `agent/w3-crowned-solid`
(worktree `C:/Users/jakmo/dev/creeer-agents/w3-crowned-solid`, 20 commits, tip is a WIP commit).
- Done: a fall severs the played solid into stump + butt born solids (notch survives, tested); a blow
  partway along a branch severs there; felled crowns keep their leaves; save v24.
- Root-caused and fixed: rigid ball locks applied no velocity constraint near zero angle, so crown
  twigs spun forever and never slept (`creeer_physics` `tgs/joints.rs`). Bench `trees_tests_bench.rs`:
  p50 13.2 → 0.7 ms, crown asleep within 2 s (base g3 never sleeps).
- Open: (1) `a_trunk_with_its_crown_is_cut_piece_by_piece_without_losing_mass` fails: its staging
  (re-standing loop, reach threshold) ping-pongs; the WIP commit holds the half-done staging. (2) Worst
  tick 29 ms when the crown lands (budget 5 ms). (3) No Ember review yet.
- After W3-7: W3-8 legacy-delete, then W3-9 rooted-tree (strict chain; plans in `docs/plans/`).

## Morning report (overnight 2026-12-10 → 11)

**`g3` is fully green:** `cargo xtask fast` exits 0 with no failing test (`8aff694` onwards; tip pushed).
The 16 known server failures are fixed with real physics (no test weakened). `g3` stays off `main` until
the G3 gameplay is built (user, 2026-12-11).

Merged overnight (each reviewed, gated, pushed): W3-13 hand-feel (ADR-0055), W3-1 matter-law (ADR-0056),
W3-0 shape-truth (ADR-0057), structure-FEA fixes (ADR-0058), terrain fixes, W3-2 bond-graph (ADR-0059),
strike follow-ups, one-tree-look, W3-4 tools-items, failing-tests; plans for W3-8/10/11/12/14
(`docs/plans/`); verified bug hunts of tonight's merges (`docs/audits/bug-hunt/{bond-graph,tree-look,tools-items}.md`).
Protocol 45, save version 23. Rust: 300 files, +20.2k / −6.1k lines since yesterday evening (tests included).

**Please playtest** (`--play-bench fell`, the lumberjack scene, survival):
1. Tree look: cut faces show growth rings around the pith (sapwood, heartwood, bark ring); a struck trunk
   keeps its bow, flare and taper; felled crowns keep their leaves and leaders.
2. Strikes on standing trees and on laid things: locked aim, the struck wood's own sound, no double sound;
   swapping to a heavier tool no longer reads as "still swinging".
3. Tools are real items: the axe in hand is an item; its head wears; dropping it mid-swing does not cut.
4. A pole nailed to a tree holds on any face; things settle on rims and in holes.

**Decisions needed:**
1. W3-4 tools-items widened one test band (steel/stone notch ratio 7.5 → 8.5; measured 7.63) with a written
   reason: accept, or have it fixed to the researched band?
2. Line count as a review blocker for wave-3 branches, and a deletion plan for the landed rows (see below)?
   (The PC restarted at 06:01; `~/.cargo/config.toml` build cap already removed.)

**Machine:** the kernel leak (Windows process objects never freed) grew to ~35 GB of committed memory by
05:30 (non-paged pool 3.2 GB), so from 05:40 no compiling agent fit; a memory guard killed build processes
to keep the PC responsive. Razer is ruled out. Next leak tests: NVIDIA overlay/app off for an evening;
check Windows Defender (admin). opencode also sometimes hangs at start when two runs start together:
the agent scripts now relaunch a run that prints nothing in 4 minutes.

**Paused, waiting for the restart** (work committed on their branches, worktrees kept):
- `agent/w3-stone-chip` (W3-5): review blockers: mass must be conserved against the struck stone (promotion
  to a solid currently makes ~1.8× mass), and production lines must go down.
- `agent/fix-mech`: save format above v23, `three_gear_loop_jams` must catch the old bug, clamp crafted twists.
- `agent/fix-physics-core`, `agent/fix-drafting`: bug fixes in progress.

**Wave 3:** done W3-0, W3-1, W3-2, W3-3, W3-4, W3-13 (and most of W3-11 via one-tree-look). Next: W3-5
(paused), W3-6 powered-contact and W3-10 beam-cut, then the spine W3-7 → W3-8 → W3-9. Free API until
2026-12-16 08:59 CET.

**Honest line count** (`docs/audits/w3-progress-2026-12-11.md`): wave 3 is meant to shrink the code, but
tonight's merges added **+5,281 net production lines** (non-test .rs). The new shared systems landed
(material law, bonds, skeleton, cut sizing); most of the deletions that pay for them are in the rows not
yet done (W3-7…W3-10, about −1,300 estimated), and W3-1 added a law system rather than migrating to one.
The audit lists every duplicate path still alive and the next five steps (W3-5, W3-6, W3-7, W3-8, W3-9).

## Branches

- `main` (`6543bd4`, 2026-12-06): F0–F7, G1, and G2 with G2.11 playability and G2P.
- `g3` (current work, pushed): a descendant of `main`; green since `8aff694`. Agent branches `agent/*` run in
  worktrees under `C:/Users/jakmo/dev/creeer-agents/`. Older branches (`f6`, `f7`, `g1`, `g2`) are historical.
- Never commit saves (e.g. `planet_world.creeer` if present in a worktree root).

## Current milestone: G3, in progress on `g3`

Loop: measure a site, draft on white paper, stake guides in 3D, power it with composable mechanical primitives, smelt and cast metal (`docs/milestones/g3-plan.md`).

- G3.0 pen-and-paper drafting, staking, measuring tape: **done** (ADR-0044).
- G3.1 composable mechanical power and unified physical solids: **core merged, still in progress** (ADR-0045, ADR-0046; `--mech` showcase, `--play-bench fell`). Marks, gear mount, transfer, compound registry (GS-6/8), powered finishes (GS-13) and peel/bind (GS-14) are merged. Open: `g3-hand-strokes` is blocked on a worst tick. The cause is that at most 8 convex hulls bridge holes and kerfs; a hole-preserving hull design is in progress (ADR-0117 and ADR-0119 on the unmerged branch `agent/hole-preserving-hulls`, see `HANDOFF.md`). Then `g3-boring`. GS-9 is merged; GS-10 to GS-12 and GS-15 are left. Hand-lumber Phase 4 is not started.
- G3.2 physical heat, smelting and casting: **steps 0–9 and S0–S7 merged, with the live hook** (chamber formation, nozzle routing, enclosure feed). **Not yet player-playable.** The hinge fastener (ADR-0120) and friction heat steps 1-2 are merged. Missing: boards and hinges that the forge scan can read, friction heat step 3, and ignition (sparks, tinder). The kit has charcoal, clay and leather as raw matter only.
- G3.3 play scenes and demo: **not started.**
- No user playtest of G3.1 or G3.2 yet.
- Save version 38, protocol 62. At most 3 building agents at once. Full handover: `HANDOFF.md` (2026-12-19).

## Known failing

- None: `cargo xtask fast` exits 0 on `g3`.
- Confirmed open bugs from tonight's hunts: `docs/audits/bug-hunt/{bond-graph,tree-look,tools-items}.md` (Verification sections).
- Awaiting the user's play (not failures): holding at `--bridge` (ADR-0036), sound (ADR-0037), moving and looking (ADR-0042), G3.0/G3.1 playtests (ADR-0044, ADR-0045).
- Open gates on record: piles (ADR-0024) and P2/P3 targets (ADR-0035, not met). All known limits: `docs/future-improvements.md`.

## Next

1. A first user playtest once the forge or the carving bench is playable (none of G3.1 or G3.2 played yet).
2. G3.1: finish `g3-hand-strokes` with the hole-preserving hull ADR, then `g3-boring`, then GS-10 to GS-12 and GS-15, then hand-lumber Phase 4.
3. G3.2: make the forge player-playable. Friction heat step 3, then boards and hinges the forge scan can read, then sparks and tinder ignition.
4. G3.3 play scenes and demo, after G3.2 is playable; then squash-merge `g3` into `main`.
5. Paused tree work after the GS spine: W3-6, W3-10, then W3-8 → W3-9 (W3-7 merged; plans in `docs/plans/`).

## Rules in brief

Full rules: `plan.md` §§1, 5, 6 and the gameplay principles. In short: realistic physics and real-time performance together, never traded; behaviour emerges from fundamental interactions (Principle 14, ADR-0046); research before building, recorded in the ADR; `cargo xtask fast` for commits, full `cargo xtask ci` before milestone merges; gate on physical invariants and frame budgets; max 400 lines per `.rs`/`.wgsl` file, zero `unsafe`, deterministic `f64`. G2P evidence: `docs/validation/g2p-validation.md`.
