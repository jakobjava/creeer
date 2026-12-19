# Handover: Creëer, state on 2026-12-19

For the next lead engineer (an AI model). Written by the previous one. `LAWS.md` outranks this file.
Where this file and the code disagree, trust the code and fix this file.

## 1. What this is

Creëer is a realistic-physics building sandbox with its own engine, in Rust. Everything in the game is
made by the player from matter; behaviour follows from shape, material and physics.

- Repo: `C:\Users\jakmo\dev\creëer` (note the `ë`), GitHub `jakobjava/creeer`.
- Work happens on branch `g3`. `main` holds finished milestones only.
- Read in this order: `LAWS.md`, `status.md`, `docs/milestones/g3-plan.md`, then the docs map in `README.md`.
- Decisions are in `docs/adr/`, plans in `docs/plans/`, known limits in `docs/future-improvements.md`.

## 2. How the user wants the work done

The user is a physics enthusiast who reads code only a little. You are the main engineer. Explain
in plain, short language. Say what is proven and what is not.

1. **Generic systems only.** No code for one kind of object or activity. Numbers live in data files.
2. **Realism and speed together, never traded.** Worst server tick 5 ms or less. Never loosen a budget,
   tolerance or test to get green.
3. **Research first.** Survey papers, engines and games before a design; put it in the ADR (Prior work).
   Every rejected idea goes in the ADR's "Measured and rejected" table.
4. **Nothing ready-made in play.** The player starts with clothes only and builds everything.
5. **No hidden knowledge.** No progress bars or magic HUD. Precision comes from tools in the world.
   No crafting-block workbenches: a bench view is only a close camera on any flat surface.
6. Many tests; at most 400 lines per source file; small commits.
7. Reproduce a reported bug with the user's own case before fixing it.
8. Look: `docs/art-style.md`. No Roblox or Luau technology. No colour-blind work for now.
9. Ask the user only for real design choices. Decide the rest and say what you decided.

**Never:** push or merge to `main` without the user; force-push; commit `planet_world.creeer`; edit
`LAWS.md` without the user; delete unmerged branches; spend the user's money without a clear yes;
run anything that keeps the PC awake.

## 3. State of `g3`

Save version 38, protocol 62. The collision changes on `g3` passed `cargo xtask fast`.
Next free ADR number is **0123** (0117 and 0119 are taken by the unmerged collision-shape branch).

Loose solids now check the polygons inside the eight hulls (ADR-0121). Tests cover shaft clearance,
saw slots, a moving shaft, save/load, log splitting and the server step after a slice breaks off.
Compound parts, structure rebuilds and ground contacts still use coarser shapes. Hand strokes need
their own measurement.

| Part | State |
|---|---|
| G3.0 drafting, staking, tape | Done |
| G3.1 mechanical power, woodworking | Core merged. Open: hand strokes, boring, GS-10/11/12/15, hand lumber (Phase 4) |
| G3.2 heat, smelting, casting | Simulation built and tested. **The player cannot build or light a forge yet** |
| G3.3 play scenes and demo | Not started |

The user has not played G3.1 or G3.2. Treat "works" there as "passes tests", nothing more.

Merged on 2026-12-16: GS-9, hinge fastener (ADR-0120), friction heat steps 1-2, material task T03
(ADR-0118), charcoal, clay and leather in the creative kit, tree split limits in data, tool check T09.

## 4. Unmerged work

Both branches are backed up on GitHub (2026-12-19): `origin/agent/hole-preserving-hulls` and
`origin/agent/g3-hand-strokes`. Neither is ready to merge.

### Earlier collision experiment (superseded for loose solids)

These results and blockers belong to the unmerged experiment. Keep it separate from ADR-0121.
- Local branch `worktree-agent-a58786a7e0b9e4779` (on GitHub: `agent/hole-preserving-hulls`), head `de0098ae`.
- Folder `.claude/worktrees/agent-a58786a7e0b9e4779`. Read `docs/adr/0119-hole-preserving-hulls.md` there.
- The old eight-hull approximation bridged axle holes and saw kerfs. This branch removed the cap.
- Done: holes stay open; re-deriving the hulls takes about 1.4 ms after a cut; a resting 203-hull piece
  went from 3.5 to 0.56 ms. These timings come from a busy machine: measure again.
- **Blocker 1:** `a_clean_log_cleaves_along_grain_into_two_solid_halves` fails. The 40 crack planes
  drift about 4 mm apart as the log tapers and never join. The old wrong hulls hid this by making the
  log wobble. Likely fix: a new crack seeks an existing one nearby. Needs research and a design. The
  test also places the avatar in the air, because the log now settles at another roll.
- **Blocker 2:** the tick after a piece breaks off takes 16.4 ms (budget 5). Its test is `#[ignore]`d on
  the branch. About 3,500 of 4,000 contacts are early contacts between falling slices and the stepped
  cut face. ADR-0119 lists three options.

### Hand strokes
- Branch `agent/g3-hand-strokes`, head `a22155df`, in
  `C:\Users\jakmo\dev\creeer-agents\g3-hand-strokes`.
- Blocked: worst tick 18-25 ms while carving. The slow ticks come from spinning chips, which force up to
  6 physics substeps on the whole group (ADR-0117 on the branch above). The exact source of the spin was
  not proven. Re-measure with the new collision shapes on `g3`.
- It carries protocol 63; renumber at merge. `g3-boring` comes after it.

Nothing is left to save in `.claude/worktrees/agent-a3b6399da007adf95` (merged) or
`creeer-agents/w3-shrink-plan` (no own commits).

## 5. What a playable forge still needs

Source: ADR-0065, section R-B1, checked against what has merged since.

1. **Boards the forge scan can read.** The scan (`heat_live_form.rs`) looks for a hinge joint between two
   loose solids. The new hinge fastener joins *built* parts, which are stored elsewhere. So the hinge
   alone does not make a bellows work yet. Test this link first.
2. **Lighting a fire.** There is no way to do it. Plan: `docs/research/g3-ignition-and-hinges.md`. Heat from
   friction and from sparks, no "ignite" button. The user rejected char cloth made from clothes; tinder
   comes from plants.
3. **Friction heat step 3.** Heat now lands on the surface of sliding pieces. Still missing: heat moving
   inward for pieces outside a forge, and a speed test. The ground's share is dropped, and friction in
   hard impacts is not counted.

## 6. Suggested order

1. Reproduce the hand-stroke chip spin with ADR-0121. Check initial overlap and worst tick.
2. Finish hand strokes, then boring.
3. Friction heat step 3, the forge scan link, then sparks and tinder.
4. **A first user playtest as soon as the carving bench or the forge is playable.** Earlier playtests
   changed the plan a lot, so do not build far ahead of one.
5. GS-10, 11, 12, 15 (`docs/plans/generic-solids-tasks.md`), strictly one at a time. Material tasks left:
   T01b, T04, T05b, T07, T10, T14, T15 (`docs/plans/material-data-tasks.md`).
6. Hand lumber, G3.3, then squash-merge `g3` into `main` with the user's approval.

Small items: split `world.rs` (exactly 400 lines); the forge test scene places the pump board 5-11 mm
inside its neighbours; hinge friction (2 N·m) is an estimate; a hinged board broke once in a drop and
this was never reproduced; plant data cannot describe a multi-stem bush (`docs/future-improvements.md`).

Waiting for the user: approval of the forge glow colours, and the open questions in `docs/research/`.

## 7. Working method and traps

- Check before every merge: `cargo xtask fast`. It can take 10-50 minutes. Send the output to a file and
  read only the end and the failures. It stops at the first failed step, so later errors stay hidden.
- Speed tests (`tick_budget` in the name) fail when other builds run. Rerun alone on a quiet machine. If
  the change could affect speed, compare old and new in alternation.
- At most **3** building agents at once. Five used the whole CPU and made the speed tests useless.
- Small, exactly described tasks suit cheap models. Hard physics needs a strong one. Check research claims
  in the code: one report said solids had no temperature, and they did.
- GS-9 and the solver change in the friction merge were accepted on the agents' reports and a green
  check, without a line-by-line review. Look there first if something odd appears.
- ADRs on branches use the name `00XX`; number them at merge, and add a row in `docs/adr/README.md`.
- Never hand-edit save fixtures.
- The old agent system in `C:\Users\jakmo\dev\creeer-agents\orch` is off. Its free model offer ended on
  2026-12-16. Do not start `supervisor.sh`. `ANSWERS.md` there holds older decisions.
- The PC once lost about 10 GB of memory per hour under agent load, cause unknown. It was not seen on
  2026-12-16 after that system was switched off, but that was only a few hours.
