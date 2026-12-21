# Handover: Creëer, state on 2026-12-21

For the next lead engineer (an AI model). `LAWS.md` outranks this file.
Where this file and the code disagree, trust the code and fix this file.

## 1. What this is

Creëer is a realistic-physics building sandbox with its own engine, in Rust. Everything in the game is
made by the player from matter; behaviour follows from shape, material and physics.

- Repo: `C:\Users\jakmo\dev\creëer` (note the `ë`), GitHub `jakobjava/creeer`.
- Work happens on branch `g3` (pushed to `origin/g3`). `main` holds finished milestones only.
- Read in this order: `LAWS.md`, `status.md`, `docs/milestones/g3-plan.md`, then `README.md`.
- Decisions are in `docs/adr/` (`docs/adr/README.md`), plans in `docs/plans/`, known limits in
  `docs/future-improvements.md`.

## 2. How the user wants the work done

The user is a physics enthusiast who reads code only a little. Explain results concisely in terms of
what they can actually do in the game. Always be honest about what is proven vs untested by hand.

1. **Generic systems only.** No code for one kind of object or activity. Numbers live in data files.
2. **Realism and speed together, never traded.** Worst server tick ≤ 5 ms. Never loosen a budget,
   tolerance (`VEL_EPS = 1e-5`), or test to get green.
3. **Research first.** Survey papers, engines and games before a design; put it in the ADR (Prior work)
   and record rejected ideas in the ADR's "Measured and rejected" table.
4. **Nothing ready-made in play.** The player starts with clothes only and builds everything.
5. **No hidden knowledge.** No progress bars or magic HUD. Precision comes from tools and staked
   drawings in the world.
6. At most **400 lines** per `.rs`/`.wgsl` file; zero `unsafe`; deterministic `f64`; clear descriptive
   commit messages (never bare `Merge commit '<hash>' into g3` titles).
7. Passing automated tests alone does not establish playability — human playtesting is required.

**Never:** push or merge to `main` without the user; force-push; commit `planet_world.creeer` or
`.claude/`; edit `LAWS.md` without the user; delete unmerged branches; spend money without a clear yes;
leak personal info/paths to non-ZDR models; run anything that prevents PC sleep.

## 3. Current state of `g3` (2026-12-21)

- **Save version:** `39` (plus additive backward-compatible `HTID` and `BDRA` sections; all 20 golden
  fixtures preserved and passing).
- **Network protocol:** `67` (`Command::Sleep` at 65, `ServerMessage::Sparks` at 66, `Command::Pour`
  at 67).
- **Next free ADR number:** **`0126`** (`0124` = hand strokes/rotary boring/TGS SoA, `0125` =
  narrowphase scratch reuse & compound BVH/AABB cull; note `0117` and `0119` remain reserved by the
  unmerged `worktree-agent-a58786a7e0b9e4779` collision-shape branch).
- **Code health:** 1,554 `.rs`/`.wgsl` files, **0 over 400 lines**, **0 `unsafe`**, **0 `TODO/FIXME`**,
  **0 stray `println!`/`dbg!`**, workspace `clippy --all-targets -D warnings` clean. Note that ~133
  files sit at 390–400 lines (`world.rs` was split to 334 lines; watch tight files before adding lines).

| Sub-milestone | State on `g3` |
|---|---|
| **G3.0** 2D drafting, staking, tape | **Done** (`N` white paper, `L` site guides, `M` tape). Workbench starter folio in `draft_ui` is in progress in Docker (`bench-draft-starter`). |
| **G3.1** Woodworking, mechanical power & generic solids | **Mostly done.** Hand sawing/wedging/boring (`Command::DragAim`, rotary auger boring, Phase 4 longitudinal rip-sawing into `measure_board` planks & convex-ridge wedge chamfering), 1-tick severance flash fixed (`held.rs`), stable wood grain & pickup steering, GS-10 structural tick + wind drag (`BDRA`), GS-12 generic trunk fastening (deleted `clear_of_trunks`, `tree_joint`, `fix_to`, `let_go_of_tree`), GS-13 powered saw/cam on non-wood & anchored built members, cut built-member FEA mass conservation (`0.000e0` error) + overload-break `PartSolid` partitioning. **In progress in Docker:** GS-11 (`gs11-legacy-cut-delete`), GS-14 (`gs14-peel-contact`). **Remaining:** GS-15 allowlist shrink & `LAWS.md` cleanup. |
| **G3.2** Physical heat, forge, smelting & casting | **The physical chain runs in `forge_e2e_tests`, partly staged by the tests (they place the crucible, charge and bellows); lighting the tinder is proven as a player does it in `forge_e2e_tests3.rs`. No human playtest yet.** Friction heat step 3 (`heat_inward` + `HTID`), data-driven `spark_yield` + visible ballistic blackbody spark streaks & audio (`ServerMessage::Sparks`), 3-strike real flint-and-steel `char_cloth` smouldering (`ignition_ember.rs`), player-hinged built-board bellows (`heat_live_form` + `heat_live_board` + face-patch strip detection in `building_hinge.rs`), live hollow-vessel & pad-item retention (`laid.rs`), `[X]` overnight sleep fast-forward (`0.112 s` for 8 h burn, note-synced sun clock), and `[Y]` player vessel-to-vessel molten pouring (`Command::Pour` → `pour::drain` → `hot_site_cast` → `Cu-Sn-10` alloy `SolidBody` with real `MatterLaw`). **In progress in Docker:** `bellows-load-and-cut` (arbitrary built weights + severed-board e2e), `metal-heat-glow-view` (blackbody glow on heated solids & glowing charcoal beds). |
| **G3.3** Playable preview scenes & demo | **Previews for the human playtest (guide: `docs/milestones/g3-playtest.md`; one player cannot saw at the sawmill yet, `docs/future-improvements.md`):** `--woodworking-preview`, `--sawmill-preview` (6:1 hand-crank → 24T→8T wooden gears → leather belt → spinning steel circular saw beside spruce & granite stock), and `--forge-preview` (raw-matter hearth, charcoal, `char_cloth`, striker + chert, bellows parts, crucible, moulds, ore — all within reach, zero magic boxes). |
| **Physics performance & robustness** | TGS `TgsContacts` SoA split + dry-body diagonal fast path + O(1) pass lookup, zero-alloc narrowphase scratch reuse, deterministic `ShapeBvh` + `BoxBounds` multi-shape culling (`99.98%` pair checks eliminated, `-81%` 100-piece compound p50 tick, `0.979 ms` slab+fragments worst tick, saw-drag worst tick `~3.46 ms <= 5 ms`), and robust manifold hull construction fixing the `hull_build.rs:358` non-manifold panic (286/286 `creeer_physics` tests passing). |

## 4. Active free Prime Intellect-4 Docker fleet (check before starting new builds!)

Two hardened overnight/daytime supervisors exist in `C:\Users\jakmo\dev\creeer-agents\orch\prime\`
(strictly free `PrimeIntellect/INTELLECT-4-free` verified `$0` via `pack.free`, PII-screened,
`--memory=4g` per container, max 4 total concurrent containers, `drop_caches=3` WSL2 memory guard,
15-minute stall watchdog, and automatic `VERDICT: MERGE` review):

- **Wave 1 (`g3night`):** **4/4 APPROVED (`VERDICT: MERGE`)** and ALL 4 merged onto `g3` (`forge-ignition`,
  `rotary-boring`, `gs10-wind-drag`, `forge-bellows`), all containers removed.
- **Wave 2 (`g3wave2`, `control.py`):** **3/4 APPROVED** and merged (`spark-hardening`,
  `physics-detect-perf`, `gs12-trunk-fasten`); **1 active:** `bench-draft-starter` (`codex/prime-bench-draft-starter`).
- **Wave 3 (`g3wave3`, `control.py`):** **4 active tracks:**
  - `bellows-load-and-cut` (`codex/prime-bellows-load-and-cut`)
  - `gs11-legacy-cut-delete` (`codex/prime-gs11-legacy-cut-delete`)
  - `metal-heat-glow-view` (`codex/prime-metal-heat-glow-view`)
  - `gs14-peel-contact` (`codex/prime-gs14-peel-contact`)

Useful commands:
- Check status: `python -B C:\Users\jakmo\dev\creeer-agents\orch\prime\g3wave2\check.py` and
  `python -B C:\Users\jakmo\dev\creeer-agents\orch\prime\g3wave3\check.py`
- Graceful stop (preserves commits & sessions): create `state\STOP` in `g3wave2` or `g3wave3`.

## 5. Preserved unmerged branches & known debt

- **Preserved unmerged branches (do NOT delete without user approval):**
  - `worktree-agent-a58786a7e0b9e4779` (`origin/agent/hole-preserving-hulls`, `.claude/worktrees/agent-a58786a7e0b9e4779`, superseded for loose solids by ADR-0121).
  - `agent/g3-hand-strokes` (`C:\Users\jakmo\dev\creeer-agents\g3-hand-strokes`, superseded by merged ADR-0124).
  - `codex/prime-cut-reload` and `codex/prime-drafting-bench` (their audited work has been integrated into `g3`, branches/containers kept untouched until user approves deletion).
- **4 legacy `#[ignore = "broken: ..."]` tests** remain documented in `crates/creeer_server/src/`:
  `play/bridge_demo_tests.rs:82`, `play/rest_tests.rs:51`, `play/stepping_gates.rs:60`, `world/raising_tests.rs:199`.
- **Banned-words allowlist:** 53 pre-existing wave-3 entries in `xtask/banned-words-allowlist.txt`
  (0 stale today; shrink in GS-15 after GS-11 and GS-14 merge).

## 6. Recommended next steps

1. **Merge the 5 active Docker tracks** as they hit `VERDICT: MERGE` (`bench-draft-starter`,
   `bellows-load-and-cut`, `gs11-legacy-cut-delete`, `metal-heat-glow-view`, `gs14-peel-contact`).
2. **Run GS-15 final cleanup & `cargo xtask ci`:** prune dead `xtask/banned-words-allowlist.txt`
   entries, propose updates to `LAWS.md`'s known-breaches table for user approval, and verify
   idle-machine perf budgets.
3. **Human playtests with the user:** `--forge-preview`, `--sawmill-preview`, and
   `--woodworking-preview` — iterate on any feel/aiming friction discovered before asking the user to
   approve merging `g3` into `main`.

## 7. Practical tips & traps

- Pass `-j 2` on Windows `cargo` commands whenever Docker workers are active (keeps RAM safe).
- If `data/` tests ever appear to read stale paths after cross-worktree builds, run
  `cargo clean -p creeer_data --release` (`Data::base()` embeds `CARGO_MANIFEST_DIR`).
- Check `creeer_tools validate` after any `data/*.ron` edit.
- Remember `.claude/` and `planet_world.creeer` are excluded via local `.git/info/exclude` (never commit them).
