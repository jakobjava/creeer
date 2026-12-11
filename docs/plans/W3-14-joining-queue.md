# W3-14 `joining-queue` — implementation plan

Row: `ARCHITECTURE.md` §5 W3-14 (merge 10), after W3-9; fastening cluster green on tip first
(ARCH §6). Laws 5, 6, 9, 12. Line refs at g3 tip `8aff694`; re-grep at start (step 0).

## 1. Goal (3 lines)

Fastening, tacking, finishing, unfastening and setting a post are one timed-work queue,
parameterised by bond kind and target entity — no held/free/to-tree workflow trio. Fastening to a
tree is fastening to a rooted solid entity. The Eurocode-5 `JointLaw` is untouched; what changes
is that a player action sees one begin, one due-date check, one completion dispatch.

## 2. Current code map

One queue already exists (`UnderWay`); the duplication is in its three begin paths, four
completion fns, and two "what does it touch" enums. All in `crates/creeer_server/src/world`:

| Symbol | Site | Role |
|---|---|---|
| `Work{Fasten,Tack,Finish,Undo,Post}` + `UnderWay{part,at,fastener,done,work}` | `building.rs:70-94` | the phase dystopia is already half-parameterised. Stored `building.under_way` (`:47`), `building.hammer` (`:53`), `building.pinned` (`:57`, held-nail stillness) |
| `begin_fastening` | `building.rs:131-190` | held-at adjustment (`:140-145`), fastener resolve (`:146-153`), `fastening_work` (`:154`), `would_nail` gate (`:162`), seconds/blows (`:164-169`), `fastener_at_hand` (`:172`), insert (`:177`) |
| `fastenings_due` → `fasten_due` | `building.rs:234-314` | dispatch (`:243-248`); `fasten_due` resolves `touching_at`, pockets the strip (`:272,307-312`), arms: held→`drive_held`, Part→`crossing`+`drive`+`hands_off`, Itself→same, **Tree→`fasten_to_tree`** (`:302-305`) |
| `Against{Part(EntityId), Tree(u64), Itself(usize,usize)}` + `touching_at`/`crossing` | `building_crossing.rs:20-28,212,239` | what it touches #1 (for fastening a part) |
| `Touched{Part(EntityId), Tree(u64)}` + `touching_any`/`part_at_trunk` | `tree_joints.rs:~30,185-210` | what it touches #2 (for aiming *at* a trunk) — same concept, second enum |
| `fastening_work` / `tack_near` / `finish_due` | `tacking.rs:15-92` | Tack-vs-Finish by `joint_withdrawal` ratio == tack's (`:38-45`); finish re-makes joint whole (`:49-92`), tree branch (`:60-66`): `sever`+`fix_to` |
| `drive_held` / `drive` / `crossing_law` | `building_held.rs:29`, `building_nails.rs:30,76` | held-nail joints only take effect as hands let go (G2.11 comment `building.rs:278-283`); free drive |
| `fasten_to_tree` / `tree_joint` / `axis_at` / `tree_holding` / `let_go_of_tree` / `trunk_at` | `tree_joints.rs:224-…` | law from `side()` thicknesses (part + stem `surface_radius(z)`), joint = node `fix_to` world on tree axis (`:237`); release on fell (`let_go_of_tree`, joints above cut let go). `Structure::fix_to` is physics (`structure/`) |
| `begin_unfastening` / `joint_near` / `unfasten_due` | `unbuilding.rs:15-76` | Undo: `joint_near` has its own to-tree arm (`:47`); due = `sever(e)` + refactor |
| `begin_post` / `post_due` / `set_post` / `bury_member` | `posts.rs:181,213,22,81` | Post: soil springs (`soil_at:150`) — different law, same queue shape |
| commands | `commands.rs:102-138`, net `message/command.rs:72-80` (tags 25/26/27) | `Fasten{target,fastener}` / `Unfasten(target)` / `SetPost(target)` — wire stays |

Precondition state at tip: the 13-test fastening cluster that was red at `7571bdc` is **green**
(`agent/failing-tests` merged, `8aff694` "every server test passes"). Step 0 re-verifies; this
branch must never carry it red meanwhile (ARCH §6).

## 3. Steps in order (each commit: `cargo xtask fast` green; cluster tests every step)

0. **Re-baseline + pin.** Run the cluster on the tip and record: `tree_joints_tests` (6),
   `build_flow` (board-nailed-while-held, heavy pole in hole, pole across two logs, stringer
   rolled on edge, two posts + beam), `build_deck`, `building_crossing_tests` (second nail
   doubles withdrawal), tacking tests. Record nail-withdrawal numbers (N) for single vs double
   nail. ADR addendum to 0046 (Prior work: ADR-0033, ADR-0036 G2.10/G2.11 held-nail rules;
   decisions D1/D2 below). Grep §2 post-W3-9 (`Against::Tree(u64)` may already be entity-keyed).
1. **One touch enum.** Merge `Against` + `Touched` into one `Touch{ Part(EntityId),
   Itself(usize,usize), Rooted(EntityId) }` (building_crossing owns it). `touching_at` and
   `touching_any` become one resolver with a `aim:` flag for the trunk-aim entry
   (`part_at_trunk`); nearest-wins rule (`tree_joints.rs:185-195`) stated once. `Rooted` carries
   the stem **entity** (W3-9); until W3-9 merges there is no branch — this step is after it.
2. **One begin.** `begin_join(by, kind: BeginKind, target: Target, fastener: &str)` where
   `BeginKind::{Join, Undo, Post}` maps 1:1 from the three commands (`commands.rs` arms become
   one-liners). Internally: held-at adjustment, fastener resolve, phase resolution
   (tack_near→Finish else Tack/Fasten by kind — `tacking.rs:15-34` folded in), `would_nail`
   gate, seconds/blows, strip check, **one** insert into `building.queue`
   (`BTreeMap<EntityId, JoinJob>`; `JoinJob = UnderWay + touch: Touch` — the resolved touch is
   stored, not re-derived at due time, killing the begin/due divergence class). `begin_fastening`,
   `begin_unfastening`, `begin_post`, `fastening_work` delete into it. Timing arithmetic
   (`building.rs:164-176`) moves verbatim — same seconds, same blow counts, asserted §5b.
3. **One due dispatch.** `joinings_due` matches `(work, touch)`: Make/Tack →
   `drive_joint(held: bool)` (held branch keeps `building_held` semantics verbatim — joints
   effective as hands let go, `pinned` stillness unchanged); Finish → sever+remake whole
   (`tacking.rs:67-92` part arm; rooted arm via step 4); Undo → sever joint at stored touch;
   Post → bury (soil law untouched). `fasten_due`/`finish_due`/`unfasten_due`/`post_due` fold
   into arms of the one fn (module files may remain as fn homes; the *dispatch* is one).
4. **Rooted-solid joining (D1).** `fasten_to_tree`/`tree_joint` → `join_rooted(part, stem_entity,
   point, fastener)`: thickness from the stem solid at the joint height (`slice_section` →
   diameter = 2·√(area/π) for the law's `side()` input — state the round-equivalent in code
   comment; fluted section: use section polygon extent along the fastener way, the same
   `reach` maths `Bar::thickness` already uses), axis point from the solid's centreline at that
   height. **Joint mechanism (D1 decision):** keep FEA `fix_to` (node held fast on the axis) —
   do not invent a joint element to a non-FEA body in this branch — but release is no longer
   `let_go_of_tree`'s tree-id+cut-height rule: the stem solid's component sever (W3-9 bond
   release / `commit_solid` split) releases every `fix_to` node anchored on the severed
   component, generalised in one hook in the commit path. Alternative rejected (record in ADR):
   a physics `Joint` to the stem body couples two solvers and breaks save round-trip of fix_to
   nodes (today: nothing kept beyond the structure — that property must survive).
5. **Close-out.** `tree_joints.rs` shrinks to the rooted resolver + hook; `joint_near` to-tree
   arm (`unbuilding.rs:47`) reads stored `Touch`, not `tree_holding` re-derivation (keep
   `tree_holding` only if the trunk-aim entry still needs it — grep decides). ADR final numbers;
   `future-improvements.md` sweep (holding-by-hand G2.10 entries).

## 4. Deletion list

| Gone | Site | Allowlist |
|---|---|---|
| `begin_fastening`, `begin_unfastening`, `begin_post` (→ `begin_join`) | `building.rs:131`, `unbuilding.rs:15`, `posts.rs:181` | — |
| `fastening_work`, `tack_near` as separate fns (folded into begin) | `tacking.rs:15,38` | — |
| `fasten_due`/`finish_due`/`unfasten_due`/`post_due` dispatch split | `building.rs:267`, `tacking.rs:49`, `unbuilding.rs:65`, `posts.rs:213` | — |
| `Touched` enum + `touching_any` second resolver | `tree_joints.rs:~30,185` | — |
| `fasten_to_tree`, `tree_joint`, `let_go_of_tree` tree-id release | `tree_joints.rs:224-…` | `tree_joints.rs:felled` (72), `tree_joints_tests.rs:fell`, `…:felling_the_tree_lets_the_pole_go_and_it_falls` (73-74) — if test renamed to the physics (stem sever), say so; do not rename to dodge |
| `Against::Tree(u64)` variant | `building_crossing.rs:23` | — |

Kept on purpose: `Work` phases, `JointLaw`/`Fastener::law` (creeer_building, untouched),
`fix_to` physics fn, soil springs, `drive_held` semantics, all three net commands/tags.

## 5. Tests (physical fact + numbers; all through player commands, LAWS 12)

a. **Cluster unchanged (the row's proof).** Every step-0 test green with identical assertions:
   pole nailed to a stem carries a load at its top (top stays ≤ stated sag under stated kg);
   second nail doubles withdrawal (crossing test: withdrawal₂ = 2.00× withdrawal₁ ± recorded
   tolerance from step 0); deck built by hand at the site; heavy pole's foot reaches its hole
   depth (recorded m); board nailed while held holds at its last blow (1 joint, not 2).
b. **Queue timing identity.** For a fixed script (lashing + nail + undo + post): completion
   ticks and blow counts equal step-0 records exactly (the moved arithmetic, `building.rs:164-176`).
c. **Rooted release by severance (new mechanism).** Pole fastened to a rooted stem; fell the stem
   by blows (not by any tree API): sever tick = the tick the stem's bond releases; pole then
   falls (its top drops > 1 m within the recorded tick bound) while a pole fastened *below* the
   cut to the stump still holds. Mass conserved: pole+stem+chips = pre-fell mass (1e-9).
d. **Undo/Post parity.** Unfasten severs exactly the aimed joint (withdrawal after = 0, others
   intact); post set: buried depth and spring stiffness equal step-0 records (soil data unchanged).

## 6. Risks and early detection

- **Cluster fragility (highest):** 13 tests pin held-nail timing/pose minutiae — run them at
  *every* step (step 1 resolver merge first, behaviour-neutral, catches ordering regressions
  before the queue rewrite). Any step that reddens one stops; never loosen (LAWS 9/12).
- **Stored-touch staleness:** parts settle mm while work runs (`UnderWay.at` comment,
  `building.rs:87-89`) — storing the resolved `Touch` must not freeze a stale point: re-resolve
  the *point* at due time from the stored target kind (as today), assert §5a deck test.
- **fix_to release hook breadth:** releasing on component sever must not drop joints anchored to
  the *kept* component (stump side) — §5c's below-cut control catches it in the same test.
- **Save:** queue is transient today (in-progress work is lost on load; `BILT` saves structures
  only) — keep transient, state in ADR; no version bump. If step 0 finds `under_way` saved
  anywhere, stop and re-plan that step.
- **Determinism:** one queue, id-ordered iteration (today's `BTreeMap` by player — keep);
  touch resolution nearest-wins with stated tie-break (entity id).

## 7. Dependencies on in-flight branches

- **W3-9 `rooted-tree` (must land first):** assumes standing trees are rooted solid entities
  with bonds, stem severance by structural tick, and a commit-path sever hook step 4 can hang
  the `fix_to` release on. If W3-9's hook differs (name/site), step 0 re-maps it — the *seam* is
  the dependency, not a symbol name.
- **W3-2 `bond-graph` (merged):** `solid/bonds.rs` + `BondEnd::{Cell,Body,Ground,Node}` exist at
  tip; step 4's stem-side thickness/axis reads use `slice_section`, not bond internals.
- **W3-10 `beam-cut` (parallel, owns `building_parts.rs`):** `Built.woods` cache readers include
  `tree_joint:273` — W3-14 reads wood via the part solid after step 4; coordinate merge order so
  the cache rebuild isn't done twice. No shared fn edits beyond that reader.
- **`agent/w3-stone-chip`:** assumed merged (g3 base). No joining surface in its diff.
- **Cluster-green premise:** `agent/failing-tests` merged at `8aff694`; if the lead's tip moved,
  step 0 re-runs the cluster and any red blocks the branch start (ARCH §6) — fix-by-test first,
  in its own commit, never folded into the queue rewrite.
