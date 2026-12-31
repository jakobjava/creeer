# Status (2026-12-23)

**RESUME HERE (2026-12-24): [one-board-plan.md](docs/milestones/one-board-plan.md).** The woodworking feel was rejected; all else is frozen until the user enjoys making one board. The saw (ADR-0129) is approved: do not change its feel unasked. The knife (ADR-0130) is built and played: "the hands and the arm block the view sometimes a bit too much", mended (ADR-0132) (`creeer_client --board`); the user on all three, 2026-12-24: "feels pretty good but the knife needs some work": the wood's grain vanished where it cut and little seemed to come off, mended (ADR-0137: true depth, grain, curling shavings). They tried it: "the way the hand is holding the knife looks really bad", mended (ADR-0138): "pretty good, but there remains the rest yankness to the entire movement of the player". Putting things down: rebuilt (ADR-0139), approved 2026-12-25 ("wow, 10x better"). Picking up, the left hand coming low from the side, walking, both jumps, the wrist at the knife and where they stand to work (ADR-0140 to 0142): approved 2026-12-25 ("nailed it!"). With G held the wheel turns what is put down (ADR-0143): "i cant seem to rotate it at all (it says i have to move)", saw floating up from the ground, view moving by itself, G dropping it at the feet: all four mended (ADR-0144), not yet played by them. Next: reaching for boards and stones by hand; then what is left of G3 is listed at the end of [one-board-plan.md](docs/milestones/one-board-plan.md), the cog from the player's own drawing among it. A bench struck with the scribe tore apart (the user, 2026-12-24): mended (ADR-0133), to be tried again by them. A saw laid down broke a sound slab: mended (ADR-0136). What lies on a bench is solved with it now, within 5 ms while sawing and paring (ADR-0131), and now also as a blow lands on it or a cut-off end falls against its leg (ADR-0135: 22 and 16 ms, now about 4).

## Newest (2026-12-31): a world that can be read (ADR-0169)

The user played pouring at the forge: "random blobs without any labels", "the entire game needs better
graphics". Every substance has its own surface now, heaps are drawn as their grains and hold a pot,
everything is named, embers, coals and hot metal glow, the forge scene has a sheet of steps; a pot
stood on top of the coals is heated (it was not). The look's rules:
`docs/art-style.md` §6a. **Next** (the user, same day): one playthrough from spawning with nothing to
metal: write out the whole chain, what works and what is missing, and finish G3 by it.

## Before it (2026-12-31): pouring by hand (ADR-0168)

A vessel is hollow; what is molten in it runs out by itself when it is tipped. `Y` held tips the pot
in the hands over the crosshair (`tipping.rs`, `world/pour.rs`). Before it on the same day: the cog
goes on its shaft by hand (ADR-0166). The user has played neither yet.

## 2026-12-23: the holding redesign is built (ADR-0128)

What is held goes with the body, hands grip the true surface, the free hand holds what is struck,
and every drawn joint is tested against a person's range of motion (`animate/anatomy_tests.rs`).
Putting things down is tested too, and
the drawn jacket itself (ribs dented under a raised arm, a hump at the shoulder: the user's
pictures of 2026-12-23; the engineer's model was rebuilt).
**The user has not played it yet.** Missed gates (board and pole hide 16 to 20 % looking steeply
down; a clay lump shifts 27 mm when struck) are in ADR-0128 and `docs/future-improvements.md`.

- **Saw blade merged (ADR-0126):** one player saws a cant through alone in the tests, laid
  exactly; played in the client (`--build-play saw <dir>`) it swung round after 30 s and jammed.
- **Put down flat on what is aimed at:** a long thing not leant on purpose (Q, R) is laid along the
  surface, slopes to 72° too (`client/spot.rs`); before, a 60° bed was a "wall" and it went to the
  ground. The mill's bed faces whoever feeds it now.
- **Next:** a carriage for the sawmill; `agent/forge-play` (e7259572, ADR-0127) is handed back, to be
  reviewed and merged: a tin bar by a player's commands; 11 ms ticks while hands work on the pad.

Current truth only. Vision and roadmap: `plan.md`. Milestones: `docs/milestones/`. Decisions: `docs/adr/README.md`. Full orchestrator handover: `HANDOFF.md`.

## Current milestone: G3, late stage on `g3` (pushed to `origin/g3`)

Loop: measure a site, draft on white paper, stake guides in 3D, power it with composable mechanical primitives, smelt and cast metal (`docs/milestones/g3-plan.md`).

**What is next, in order: [`docs/milestones/g3-from-nothing.md`](docs/milestones/g3-from-nothing.md)** (stage A: from nothing to split boards).

- **Save version:** `42` (plus additive `HTID` and `BDRA`; all 20 golden save fixtures intact).
- **Network protocol:** `86`.
- **Next free ADR number:** `0170` (`0117`/`0119` reserved on unmerged `hole-preserving-hulls`).
- **Static gates:** 1,554 `.rs`/`.wgsl` files, 0 over 400 lines, 0 `unsafe`, 0 `TODO/FIXME`, `cargo fmt --check`, `xtask banned-words` (53 wave-3 allowlisted), `xtask deps`, and `cargo clippy --workspace --all-targets -- -D warnings` all green.

| Area | State |
|---|---|
| **G3.0** Pen & paper 2D drafting, staking, tape | **Done** (ADR-0044). Workbench starter folio in `draft_ui` in progress (`bench-draft-starter`). |
| **G3.1** Woodworking, mechanical power & generic solids | **Mostly done.** Streamed hand strokes, rotary auger boring, Phase 4 rip-sawing & wedge chamfering (ADR-0124), 1-tick severance sync fix, stable wood grain & pickup steering, GS-10 structural tick + wind drag (`BDRA`), GS-12 generic trunk fastening & solid placement refusal, GS-13 powered saw/cam on non-wood & anchored built members, cut built-member FEA mass conservation (`0.000e0`) + overload-break `PartSolid` partitioning. **In progress:** GS-11 (`gs11-legacy-cut-delete`), GS-14 (`gs14-peel-contact`). **Open:** GS-15 allowlist/breach cleanup. |
| **G3.2** Physical heat, forge, smelting & casting | **End-to-end physical chain proven in tests (`forge_e2e_tests`), awaiting human playtest.** Friction heat step 3 (`heat_inward`), data-driven `spark_yield` + visible blackbody sparks & audio (protocol 66), 3-strike real flint-and-steel `char_cloth` smouldering (`ignition_ember.rs`), player-hinged built-board bellows + face-patch strip detection (`building_hinge.rs`), live vessel/pad retention (`laid.rs`), `[X]` overnight sleep fast-forward + note-synced sun clock (ADR-0123), `[Y]` player molten pouring (`Command::Pour`, protocol 67) → `hot_site_cast` → `Cu-Sn-10` cast `SolidBody` with real `MatterLaw`. **In progress:** `bellows-load-and-cut`, `metal-heat-glow-view`. |
| **G3.3** Playable preview scenes | **Built & automated-verified, awaiting human playtest:** `--woodworking-preview` (playtested once; severance flash now fixed), `--sawmill-preview` (6:1 hand-crank → gears/belt → powered circular saw), `--forge-preview` (complete raw-matter forge clearing). |
| **Physics perf & robustness** | TGS SoA split + dry-body diagonal fast path (ADR-0124), narrowphase scratch reuse + deterministic `ShapeBvh` multi-shape culling (`99.98%` pair checks eliminated, `-81%` 100-piece compound p50 tick, `0.979 ms` slab+fragments worst tick, saw-drag worst tick `~3.46 ms <= 5 ms`, ADR-0125), robust manifold hull construction fixing `hull_build.rs:358` panic (`286/286` `creeer_physics` tests). |

## Known open items

- **5 active free Prime Intellect-4 Docker tracks** (`g3wave2`/`g3wave3`): `bench-draft-starter`, `bellows-load-and-cut`, `gs11-legacy-cut-delete`, `metal-heat-glow-view`, `gs14-peel-contact`.
- **GS-15:** prune dead entries from `xtask/banned-words-allowlist.txt` and refresh `LAWS.md`'s known-breaches table (with user approval) after GS-11 and GS-14 merge.
- **4 legacy `#[ignore = "broken: ..."]` server tests:** `bridge_demo_tests.rs:82`, `rest_tests.rs:51`, `stepping_gates.rs:60`, `raising_tests.rs:199`.
- **Human playtesting:** G3.1 (`--sawmill-preview`, updated `--woodworking-preview`) and G3.2 (`--forge-preview`) have not yet been playtested by the user.
- All known physics/realism deferrals live in `docs/future-improvements.md`.

## Branches

- `main`: F0–F7, G1, and G2 with G2.11 and G2P. Never merge/push to `main` without user approval.
- `g3`: current active branch, synced with `origin/g3`.
- Never commit `planet_world.creeer` or `.claude/`.
