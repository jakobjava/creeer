# Bug hunt — server people (players, people/ragdoll, inventory commands, sessions, hands/grip)

Scope read fully: `crates/creeer_server/src/server.rs`, `session.rs`, `server/reach.rs`,
`client.rs` and `client/{receive,apply,held,hold,place,draw,steered}.rs`,
`world/{people,hands,hands_plan,carry,commands,items,loose,looks,grip_told,twist,persist,spawn,survival,step}.rs`,
plus callers in `world.rs`. Read-only hunt: no code was compiled or run; every test named below is
proposed, not executed. Already-known items (`hurt` not saved, looks not saved, the snapshot
`Sender` baseline surviving a restart, catalogue `wields`) are not repeated.

## Findings, most severe first

### 1. `TakeFrom` on a non-container item panics the server — crash, confidence high
- **Where:** `crates/creeer_server/src/world/items.rs:280-292` (`take_from`, the only container
  caller that never checks the target is a container), reaching `items.rs:318-324`
  (`change_container`: `unreachable!("a container is a piece")` / `.expect("a container")`).
  Caller chain: `server.rs:258-273` → `server/reach.rs:31-34` → `world/commands.rs:76-78`.
- **Failure scenario:** a client sends `TakeFrom { container, item: 0 }` where `container` targets
  any reached item body that is not a hollow container — a made tool (`Item::Made`), a bulk heap
  body, or a solid stone piece. `reached_item` (`items.rs:201-215`) only checks "is an item body,
  reached, not held by another", all true, then `change_container` panics. The stock inventory UI
  only sends `TakeFrom` for the opened container, but the server is the validation boundary
  (`world.rs` doc: it checks what it is asked); a buggy or modified client, or the UI racing an
  item that stops being a container, kills the server (and the in-process game) outright. What
  should happen: `Err("not a container")`, exactly as `open` already refuses at `items.rs:298-300`.
- **Fix sketch:** in `take_from`, return `Err` when
  `self.items.bodies.get(&container).and_then(Item::store)` is `None`; make `change_container`
  return `Result` instead of `unreachable!`/`expect` so no caller can panic it.
- **Test:** `take_from_a_non_container_is_refused_not_a_panic` — `apply(TakeFrom)` on a stone and
  on a made tool in reach; assert it is `Err` mentioning "container" and the world still steps.

### 2. A downed (or dead) player can still pocket things and stow items — wrong physics, confidence high
- **Where:** `crates/creeer_server/src/world/loose.rs:39-46` (`pick` with `pocket: true` skips
  `hands_free`; the bulk path `loose.rs:170-196` likewise) and `items.rs:219-238` (`stow` of a
  reached target). Contrast the guarded paths: `hands_free` rejects fallen at `items.rs:306-314`,
  grab at `world/carry.rs:107-109`, strikes at `world/strikes.rs:129-130`.
- **Failure scenario:** Ada is knocked down and lies still (the 120-tick window before she rises,
  or the 300-tick dead window before respawn). A loose branch within reach of her pelvis, or an
  item body beside her: `Pick { loose, pocket: true }` puts it in her pocket, and
  `Stow(Some(target))` pockets the item — all while her body cannot grab, strike or take out of a
  pocket ("down"). Even a corpse can loot into its pockets for five seconds. What should happen:
  every hands/pocket action refused with "down" while fallen, as the guarded ones are.
- **Fix sketch:** add a fallen-only check (not `hands_free`, which would also refuse a full-handed
  pocket pick) at the top of `pick` and `stow`, returning `Err("down")`.
- **Test:** `a_fallen_player_cannot_pocket_what_lies_near` — fell Ada, place a loose item in
  reach, `apply(Pick{.., pocket:true})` and `apply(Stow(Some(..)))`; assert both `Err("down")`,
  the item still lies there and her pockets stay empty.

### 3. Disconnecting while carrying leaves a ghost grip holding the load forever — leak, confidence medium-high
- **Where:** `crates/creeer_server/src/server.rs:237-243` (`ClientDisconnected` drops the session
  and nothing else; the avatar staying is intended), then `server.rs:152-158` steers the orphan
  avatar with a default input every tick and `world/hands.rs:51-64` keeps gripping its load
  (unsteered `planned` hold at her side). No `let_go` runs on disconnect — unlike the save/load
  path, which drops carries on purpose (`world/carry.rs:248-275`, `let_go_after_load`).
- **Failure scenario:** Ada grabs an axe and closes her client. Her avatar stands there holding
  the axe at her side indefinitely; nobody else can take it (`take_hold` refuses "not to be
  carried", `world/carry.rs:114-116`; `reached_item` refuses "someone holds it",
  `items.rs:207-213`). The item is gone from play until Ada rejoins or the ghost avatar happens
  to fall. What should happen: the hands let go on disconnect (avatar and pockets persist, as
  they do today; the load simply lies where the hands were).
- **Fix sketch:** in `connections()` on disconnect, call a new `ServerWorld::let_go_avatar(avatar)`
  (the existing `let_go`) before removing the session.
- **Test:** `disconnecting_drops_what_the_hands_hold` — a client grabs a box, its memory end is
  closed and ticks pass; assert `world.carried(ada) == None` and a second player can grab the box.

### 4. Getting up places the body on the terrain under any structure it fell on — wrong physics, confidence medium-high
- **Where:** `crates/creeer_server/src/world/people.rs:235-241` (`rise` uses
  `ground_under(lying)`) and `world/spawn.rs:42-54` (`ground_under` walks the terrain density
  only; no bodies are consulted).
- **Failure scenario:** Ada is knocked down on a plank bridge or deck a few metres over the
  ground. She lies still two seconds and rises: the standing body is placed at the *terrain*
  surface under the deck, 0.05 m up, and `lift_clear` finds nothing touching there — she is now
  under the bridge she fell on, possibly trapped inside the structure's rooms. What should happen
  (the doc at `people.rs:233-234` says "stands up where it lies"): feet on the surface her pelvis
  lies on, deck included.
- **Fix sketch:** place the feet by a downward ray from the pelvis against bodies and terrain
  (the world ray the legs already use), falling back to `ground_under` when nothing is hit.
- **Test:** `rising_on_a_deck_stands_on_the_deck` — drop Ada onto a crate/platform, run until she
  has risen, assert her centre is one standing-height above the platform top, not above terrain.

### 5. An opened container stays "open" and live-viewable from anywhere — minor (LAWS 8), confidence medium-high
- **Where:** `crates/creeer_server/src/world/items.rs:296-304` (`open` records the container and
  nothing ever removes the entry), `items.rs:111-113` (`inventory()` serves its current contents
  with no distance or reach check), `items.rs:332-335` (`change_container` notifies *every*
  recorded looker on any change).
- **Failure scenario:** Ada opens Bob's bag, Bob picks it up and carries it 100 m away (or it is
  put on a vehicle). Ada's inventory window keeps showing the bag's live contents, and every item
  Bob adds or removes is pushed to Ada. That is information no player could see (LAWS 8). What
  should happen: the look ends when the container leaves reach, as taking from it already
  requires reach (`reached_item`).
- **Fix sketch:** drop `open` entries whose container is out of hands-reach in `inventory()` (and
  clear on `remove_item`/Clear), and only notify lookers still within reach in `change_container`.
- **Test:** `an_open_container_carried_away_is_forgotten` — open a bag, move it out of reach,
  change its contents; assert Ada's `inventory().open` is `None` and she is not in `changed`.

### 6. A refused client that then joins successfully is still disconnected on the old deadline — minor/desync, confidence high (rare path)
- **Where:** `crates/creeer_server/src/server.rs:322-327` (refusal pushes `(id, world.tick)` onto
  `closing`), `server.rs:319-321` (a successful hello never clears that client's `closing`
  entries), `server.rs:176-184` (disconnects purely on the deadline, player or not). The deadline
  is in world ticks, which rewind when a save is loaded (the reason `net_tick` exists,
  `server.rs:56-59`); `restart_sessions` (`server.rs:211-229`) does not clear `closing` either.
- **Failure scenario:** a client whose first hello is refused (wrong data) resends a good hello
  within 30 ticks and joins properly — then is disconnected anyway half a second into play,
  leaving a ghost avatar. Separately, a refusal recorded before a save load disconnects (or
  fails to) against the rewound tick. What should happen: joining cancels the client's closing
  entries, and the deadline is measured in net ticks.
- **Fix sketch:** retain-out the id's `closing` entries on successful hello and in
  `restart_sessions`; store the deadline against `net_tick`.
- **Test:** `a_refused_client_that_then_joins_is_not_disconnected` — refused hello, good hello on
  the same connection, tick past the deadline; assert the session is still present and welcomed.

### 7. View updates scan every joint for every newly-seen entity — perf, confidence medium
- **Where:** `crates/creeer_server/src/session.rs:197-224`: for each entity coming into view,
  `world.world.joints().iter().any(...)` runs the full joint list. Cost per send round is
  O(entities newly in view × joints), worst on a first view into a dense built scene where both
  are in the thousands.
- **Failure scenario:** a client joins facing a large built structure/forest in the 600 m view:
  thousands of spawns, each scanning thousands of joints, inside one send round — a multi-ms
  spike past the tick budget, once per joining client.
- **Fix sketch:** build the joined-body set once per `update_view` call (one pass over joints)
  and look up membership per entity.
- **Test:** `view_join_cost_grows_linearly_with_joints` — a bench-style test with a few thousand
  joints and entities asserting the old quadratic count is gone (count `joints()` scans via a
  counter hook, or simply time `update_view` on the fixture against a generous bound).

### 8. The client keeps every blow report for the whole session — leak, confidence high (small)
- **Where:** `crates/creeer_server/src/client/receive.rs:62-74` pushes every `BlowReport` onto
  `Connection::blow_reports` (`client.rs:74`); nothing in `creeer_server` ever removes any. The
  only consumer (`crates/creeer_client/src/sounds_blows.rs:82-83`) reads by index
  (`blow_reports[seen..]`, then `seen = len()`), so the whole history must apparently stay.
- **Failure scenario:** a client that stays connected indefinitely (a dedicated-server player, a
  long play session with automated swinging) grows this vector without bound, ~one report per
  swing by anyone in view.
- **Fix sketch:** give `Connection` a drain (`take_blow_reports` returning the unconsumed tail)
  and have the sound consumer use it, dropping the index bookkeeping.
- **Test:** `blow_reports_are_dropped_once_consumed` — feed N reports through `handle`, drain,
  assert the stored vec is empty and a second drain returns nothing.

### 9. `Clear` removes bodies but not their item records — leak, confidence medium
- **Where:** `crates/creeer_server/src/world/commands.rs:213-224`: `Clear` retains only player
  bodies/ids/players. `items.bodies` (and `deadwood`) keep entries for bodies that no longer
  exist; `age` entries likewise. `to_save` then persists the ghost records
  (`world/persist.rs:140-142`).
- **Failure scenario:** on a creative server, drop kit items, `Clear`, save and reload: the save
  carries item records for entities that are not in the world, and a stale `open` entry still
  reads contents through the ghost (compounding finding 5). Harmless to reachability checks
  (they require a body), but state that should be gone is saved and served.
- **Fix sketch:** prune `items.bodies`, `deadwood` and `ages.by_entity` in `Clear` to the
  retained ids, using the same `kept`-style filtering as bodies.
- **Test:** `clearing_forgets_the_items_it_removes` — drop a kit item, `Clear`, assert the item
  id is absent from the item registry and from a save→load round trip.

### 10. A session's mech revision is not reset when the world is replaced — desync, confidence medium
- **Where:** `crates/creeer_server/src/session.rs:122-136` (`restart` resets outbox, told
  counters and inputs, but not `mech_rev`, field at `session.rs:70`), consumed at
  `session.rs:369-374`: the mech view is sent only while any part exists *or* the revision
  changed since this session last saw one. (The snapshot `Sender` surviving restart is the
  already-reported network finding and is not repeated here.)
- **Failure scenario:** the host loads a different save whose mech revision happens to equal the
  session's remembered one (revisions are small counts of mech edits, `world/mech.rs:335-337`)
  while the new world has no parts: the client is never told, and keeps drawing the previous
  world's machines indefinitely. What should happen: `restart` resets `mech_rev` to a
  never-matching value so the new world's view is sent once.
- **Fix sketch:** set `self.mech_rev = u64::MAX` (or an `Option`) in `Session::restart`.
- **Test:** `a_restarted_session_is_told_the_new_worlds_mech_state` — session with `mech_rev`
  equal to the new world's, parts removed; after a send round assert a `Mech` message was queued.

## Checked and found sound

- **Input validation:** walk/thrust/hold arrive quantised to integers
  (`creeer_net::quant::Quantised`, re-quantised server-side in `InputQueue::receive`), so no
  NaN/huge floats reach `steer`; the character clamps walk speed (`legs::most`) and `hands::meant`
  clamps steered targets to the placing reach from the eye (`world/hands.rs:299-304`).
- **Command validation (other than finding 1):** points finite-checked before any length maths
  (`world/commands.rs:46-54`), sandbox commands creative-gated and reach-limited, kit indices
  bounds-checked (`items.rs:186-192`), pocket/item indices validated with `get` before the
  indexing closures (`items.rs:243-251`), `Throw` rejects non-finite/zero directions
  (`world/carry.rs:209-212`), single-edit rule for `Edit` (`commands.rs:200-212`).
- **Duplicate login:** processed strictly in order per tick, name-claim check under the same
  lockstep (`server.rs:297-341`); a second hello on a joined session is ignored.
- **Determinism of people/hands iteration:** `people` and `carrying` are `BTreeMap`s; injury
  strikes are keyed by part-of-person, not by body index (`character/injury.rs:163-196`), so
  body reindexing cannot misattribute harm. Session `spawned` iteration order only affects the
  order of independent despawns within a round.
- **Hands/grip bookkeeping:** grip told-rate limiting and hand-over-hand clamping to the load's
  extent (`world/hands.rs:200-228`, `grip_told.rs:51-68`); torn-drop reach logic
  (`hands.rs:344-356`); `let_go` restores collision and clears the pinned state
  (`world/carry.rs:196-206`).
- **Pocket mass bookkeeping:** every pocket/container mutation goes through `change_pockets` /
  `change_container`, which move the body's mass by the measured before/after difference
  (`items.rs:142-155`, `318-337`), including for a fallen avatar's pelvis.
- **Client steered prediction:** the follows/pending queues are pruned by the applied-input
  watermark each update (`client/steered.rs:347-356`); no unbounded growth found there (finding
  8 is the separate blow-report log).

## Verification

Independent re-trace of every finding above (callers, upstream guards, existing tests and known
lists) by reading code only — nothing compiled, per brief. `KNOWN` means the same fault, at the
same lines, is already recorded in `docs/audits/*`, `docs/future-improvements.md` or `LAWS.md`
(including this batch's sibling reports in `docs/audits/bug-hunt/`).

| Finding | Verdict | Reason (file:line) |
|---|---|---|
| 1. `TakeFrom` non-container panic | CONFIRMED | No guard anywhere upstream: `world/items.rs:280-292` goes straight from `reached_item` (`:201-215`, item-body + reach only) to `change_container` (`:318-324`), which panics on both branches (non-`Piece` hits `unreachable!`, a solid `Piece` hits `expect("a container")` since `Item::store` needs `Piece::inside`, `creeer_sim/src/items.rs:237-246,103-110`); no `catch_unwind` in `server.rs`/`host.rs`. Caveat: the stock UI sends `TakeFrom` only for the opened container (`creeer_client/src/inventory_ui.rs:114-119`), so triggering needs a non-stock/buggy client or the item ceasing to be a container — the server command surface is nonetheless the validation boundary. |
| 2. Downed pocket pick/stow | CONFIRMED | No fallen check in `world/loose.rs:39-46` (pocket branch), `scoop` (`:170-196`) or `world/items.rs:219-238` (`stow`), and none in the dispatch (`world/commands.rs:71-82`); contrast `hands_free` (`items.rs:306-314`). The stock client can send it: `Action::Pocket` calls `stow` unconditionally (`creeer_client/src/app/planet_act.rs:20-23`), and its aim uses the same pelvis-based hands point the server checks (`planet_aim.rs:40-43,56-69` vs `loose.rs:135-141`). |
| 3. Disconnect ghost grip | CONFIRMED | `server.rs:237-243` removes only the session; orphan avatars are steered with a default input every tick (`server.rs:152-158`), `world/hands.rs:51-64` keeps the unsteered grip, and others are refused (`world/carry.rs:114-116`, `world/items.rs:207-213`). No `let_go` exists on this path, unlike save/load (`world/carry.rs:248-275`). Caveat: the avatar itself persisting is deliberate (`server.rs:239`); the grip persisting is the fault. |
| 4. Rise onto terrain under structures | KNOWN | Mechanism re-confirmed (`world/people.rs:239-241` → `world/spawn.rs:43-54` terrain-only march), but the identical fault is already reported as finding 2 of `docs/audits/bug-hunt/body-movement.md` (verified there, with the bridge-deck numbers). Not ranked below. |
| 5. Open container live from anywhere | CONFIRMED | `items.open` is only ever inserted (`world/items.rs:274,290,301`), never removed (no `remove` anywhere in `world/`); `inventory()` (`:111-113`) and the looker notification (`:332-335`) have no distance/reach condition. |
| 6. Refused-then-joined client disconnected | CONFIRMED | Refusal pushes the deadline (`server.rs:322-327`), a successful hello never clears it (`:329-340`), the sweep disconnects regardless of session state (`:176-184`), the deadline is in rewinding world ticks, and `restart_sessions` (`:211-229`) does not clear `closing`. Rare: needs a retry within 30 ticks on one connection, or a save load in between. |
| 7. Per-entity joint scan in view updates | CONFIRMED (minor) | `session.rs:199-202` runs `joints().iter().any(...)` once per newly-seen entity with no precomputed set; cost is entities-newly-in-view × joints on join/boundary re-entry rounds. Bounded by scene size; a hitch risk, not a correctness fault. |
| 8. `blow_reports` never drained | CONFIRMED | Push-only at `client/receive.rs:62-74`; the sole consumer indexes by absolute count (`creeer_client/src/sounds_blows.rs:81-83`), so nothing can be dropped without an API change. Small per report, unbounded over a long-lived connection. |
| 9. `Clear` leaves item records behind | CONFIRMED (minor) | `world/commands.rs:213-224` prunes bodies only; `items.bodies`/`deadwood`/ages entries for removed bodies persist and are re-saved (`world/persist.rs:140-142`). Harm is bounded (reach checks and `lay_resting`'s index check at `world/laid.rs:70` neutralise the ghosts); distinct trigger from the load-side ghosts in `bug-hunt/saving.md` §6. |
| 10. `mech_rev` survives a world restart | CONFIRMED (minor) | `Session::restart` (`session.rs:122-136`) resets outbox/counters/inputs but not `mech_rev`; the send gate (`session.rs:369-374`) then skips the new world's empty mech view when the revisions coincide and the new world has no parts. Same symptom family as finding 13 of `bug-hunt/mech.md` (lost unreliable packet) but a distinct trigger. |

### CONFIRMED findings, ranked by what a player would notice first

1. **1 — server crash on a crafted `TakeFrom`.** One packet aimed at a stone or a made tool
   panics the server (and the in-process game with it). Needs a non-stock client today.
2. **3 — the disconnected player's held tool is un-grabbable forever.** A frozen avatar stands
   holding the axe at its side; other players' grab attempts are refused indefinitely.
3. **2 — pocketing things while knocked down or dead.** Pressing Pocket while lying still works;
   the items land in pockets the (possibly dead) body should not be able to use.
4. **5 — watching a container's live contents from across the map** after its owner carries it
   away, until another container is opened.
5. **7 — a hitch on joining a dense scene**, from the quadratic joint scan in the first view
   update.
6. **6 — a client that retries after a refusal joins, then is dropped half a second later**
   (or a refused client lingers past a save load).
7. **10 — ghost machines from the previous world** stay drawn after a save load when the new
   world's mech revision coincides and it has no parts.
8. **8 and 9 — slow leaks** (blow-report history per connection; item records surviving `Clear`
   into saves). Invisible in play; they only grow.
