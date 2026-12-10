# Bug hunt — items-making (`creeer_sim::items`, `creeer_sim::making`, server items/making callers)

Read-only review (no compiling, per brief). Scope: sim `items/` (Piece/Form/Bulk/Item/Store,
`assembly`, `kit`, `codec`, `contact`), sim `making` (knap excluded below, strip, bind/bind_split,
binding_share, apart), and the server callers in `world/items.rs`, `world/loose.rs`, `world/making.rs`,
`world/item_bodies.rs`, `world/laid.rs`. Traced through callers in commands, hands/carry, strikes and
saving.

Excluded as already known or deleted by wave 3 (ARCHITECTURE.md §5/§6), not repeated:

- `making::knap` and server `break_item_with_hardness` — deleted by W3-5 (generic stone Chip).
- Catalogue `Tool` / `Tool::to_item` — deleted by W3-4.
- Piece/Bulk decode validation (zero/negative dimensions reaching hull `expect()`s, the `strip()`
  NaN sub-case for very light branches) — `docs/audits/bug-hunt/physics-core.md` finding 2.
- Cross-section entity references in saves, `next_laid` reissue, deadwood not saved —
  `docs/audits/bug-hunt/saving.md` findings 3, 6, 8.
- `lay_bark_strip` clamping strip length to [0.25, 1.10] m and creating/destroying mass —
  `docs/audits/review-7571bdc-a5c339e.md` (bark systems).
- Hand-built `Bulk` literals with magic constants — ARCHITECTURE §1.4 plans one `Bulk::of`.
- Container physics inertia as a solid block — `docs/future-improvements.md` "Items, closer".
- Friction literals (0.6/0.7 in `item_bodies.rs`) — LAWS.md known breaches.
- Solid-body promotion of loose pieces — deleted by W3-0/W3-7.

8 findings, most severe first.

---

## 1. Binding can take a head out of another player's hands — desync, confidence high

- **Where:** `crates/creeer_server/src/world/making.rs:190-240` (`bind`), consumption at `:226-231`
  (`remove_item(id)` for a `Head::Body`); caller `world/commands.rs:90-95` checks only `reached`.
  Contrast `world/items.rs:201-215` (`reached_item`), used by stow/put_in/open/take_from, which
  refuses: "someone holds it".
- **Failure scenario:** B stands holding a granite cobble in their hands (a body entity gripped via
  `take_hold`). A stands next to B holding a stick haft and a bast strip, aims at the cobble in B's
  hands (it is a body on B's hands point, passes `reached` at `world/reach.rs:67-121`: distance and
  on-body only, no held check) and sends `Command::Bind`. `bind` clones the cobble, consumes A's
  strip, calls `remove_item(cobble)` and puts a Made tool in A's hands. B's stone vanishes from
  their grip into A's tool. B's stale `carrying` entry is only cleaned next tick by `carry_before`
  (`world/hands.rs:51-65`, load-gone → `let_go`), so B is left with "hands full" against a ghost
  entity for the rest of the tick and no stone at all. Should behave like every other item move:
  refuse with "someone holds it".
- **Fix sketch:** In `bind`, for `Head::Body(id)` refuse if `carrying.values().any(|c| c.load == id)`
  (or route the command arm through `reached_item` and pass the checked id).
- **Test:** `binding_a_head_held_by_another_player_is_refused` — two avatars, B holds cobble, A
  holds haft with a strip in pocket; `Command::Bind` aimed at cobble returns Err containing
  "holds it"; assert cobble still `carried(B)`, haft still held by A, strip still pocketed.

## 2. Binding a head too heavy to hold consumes the strip, head and haft, then fails — wrong state, confidence high

- **Where:** `crates/creeer_server/src/world/making.rs:219-237` (bind_split, then strip taken
  `:220-225`, head removed `:226-231`, only then `swap_held` `:237`); `swap_held` `:275-280`;
  `put_in_hands` `world/items.rs:340-352` adds the Made body (`:343`) and only then calls
  `take_hold`, whose mass check `world/carry.rs:124-126` (`mass * g > 2 * STRENGTH`) can refuse.
  The module promises each move is "done whole or not at all" (`world/making.rs:1-4`).
- **Failure scenario:** Creative/play scene (shipped kit): player holds the kit stick (0.45 m rod),
  a bast strip in a pocket, and aims `Command::Bind` at the kit "test weight" (1.0 × 0.6 × 0.63 m
  granite block, ≈1000 kg, `data/kit.ron`). `bind` succeeds through `bind_split` (hold is huge and
  finite), takes the strip, removes the test-weight body, removes the haft body, creates the Made
  tool as a body at the hands point — then `take_hold` refuses (≈9800 N against two hands' 1150 N)
  and `bind` returns that error. The player is told it failed, but the strip, haft and test weight
  are gone into a Made body lying at their hands that nobody can lift (`take_hold` mass check again
  on Grab). Mass is conserved (the tool exists), but the transaction is a lie: inputs consumed on a
  reported failure. Should: refuse before consuming anything.
- **Fix sketch:** Validate the would-be Made mass against the hands' limit (and hands-free/fallen)
  before taking the strip or the head; or make `bind` restore strip/head/haft when `swap_held`
  fails.
- **Test:** `binding_a_head_too_heavy_for_the_hands_consumes_nothing` — kit stick in hands, strip
  pocketed, test-weight body in reach; `Command::Bind` is Err; assert strip still in pocket, test
  weight still a body, stick still in hands, no Made item exists.

## 3. `swinging()` miscounts mass that is not a part: bindings in mass but not inertia, container contents nowhere — wrong physics, confidence high

- **Where:** `crates/creeer_sim/src/items/assembly.rs:81-84` (`mass()` includes bindings),
  `:102-129` (`swinging()` sums inertia and moment over `parts` only, then divides by the
  bindings-included mass); `crates/creeer_sim/src/items.rs:135-141` (`Item::swinging` for a Piece
  builds `Assembly::held(p.clone())`, discarding the `inside` contents the struct carries).
  Callers: strike energy/timing (`strike::swing_of` in server strikes and `item_view` in
  `world/items.rs:78-80`), `binding_share` (`making.rs:213-232`).
- **Failure scenario:** (a) Any bound tool: a bast strip from one peel of a 0.9 m, 40 mm branch
  masses ≈0.051 kg on a ≈0.44 kg stone axe (13% of the tool). `swinging()` counts it in `mass`
  but gives it no moment of inertia about the grip and no first moment at the joint, so `carry`
  is pulled ≈68 mm toward the grip and `gyration` understated ≈8% against the parts' own physics;
  swing energy (∝ I^0.46 via `strike.rs:89-104`) comes out ≈8% low, and the inventory swing figure
  and raise time are wrong by the same token. (b) A container swung in the hands: fill the kit
  crate with three granite blocks (≈84 kg all-in, grabbable), take it in hand and strike. The
  physics body mass is correct (`body_of` uses `Item::mass`, `world/item_bodies.rs:27`), but
  `swinging()` returns the empty crate's 7.8 kg boards only, so blow energy, effective mass and
  raise time are those of the empty boards. Should: one mass accounting everywhere — binding mass
  at the joint and container contents at the container's centre belong in both inertia and moment.
- **Fix sketch:** In `Assembly::swinging`, add each binding as a point mass at the head part's
  `at` (the joint); in `Item::swinging` for a Piece, add contents mass at the piece centre.
- **Test:** `a_bound_tools_swing_counts_its_binding` — bind known haft/head/strip; compute expected
  inertia/moment from the parts plus the binding point mass at the joint; assert `gyration` and
  `carry` match to 1e-9 (today off by ~8% and ~68 mm on the example above). Companion:
  `a_filled_container_swings_with_its_contents` — assert `swinging().mass == item.mass()` for a
  filled crate (today 7.8 kg against 84 kg).

## 4. Bark stripping can be repeated on the same branch, transmuting wood into bast layer after layer — wrong physics, confidence high

- **Where:** `crates/creeer_sim/src/making.rs:112-133` (`strip`: the only guards are Rod form and
  `radius < PEELS_FROM` 6 mm at `:116-118`); `Piece` has no stripped/bark state
  (`crates/creeer_sim/src/items.rs:58-72`); server `world/making.rs:149-186` (`strip` command).
  ADR-0030 decision 4 describes one bast layer (1.5 mm) peeling from a fresh branch.
- **Failure scenario:** Hold a fresh 40 mm branch and press Strip repeatedly. Each peel removes a
  half-circumference, full-length strip of `spruce_bast` and shrinks the radius by
  `(600/420)·r·1.5 mm / (2r)`… in area terms `lost = (bast_density/branch_density)·r·BARK`
  (`making.rs:127-129`), i.e. ≈1.1 mm of radial thickness per peel at the start. The first peel
  takes the bast; every later peel takes sapwood and names it bast, until the branch reaches 6 mm.
  One 20 mm × 0.9 m branch yields ≈8 bast strips (≈0.43 kg of "bast") against the ≈0.05 kg its
  bark layer holds. Mass is conserved per peel, but the species is not: wood `species()` mass is
  converted to bast species mass, and the resulting strips bind at bast properties. Should: bark
  comes off once — after that the surface is wood, and peeling it (if modeled at all) must yield
  wood.
- **Fix sketch:** Track the bark layer on the piece (or stop when the cumulative radial loss
  reaches BARK), so a second Strip on the same branch is refused; a fresh branch is the only source.
- **Test:** `bark_peels_once_from_a_branch` — strip a 20 mm branch twice; assert the second
  `strip()` returns None and the branch radius/form after the first peel is unchanged by the
  second call (today: second strip succeeds, radius shrinks again).

## 5. Item decode recurses without a depth limit — a crafted save overflows the stack — crash, confidence high

- **Where:** `crates/creeer_sim/src/items/codec.rs:162-201` (`Item` decode; Piece arm at `:165`
  decodes `Vec<Item>` inside), `crates/creeer_math/src/codec/impls.rs:67-72` (`Vec<T>` decode
  bounded only by remaining bytes via `Reader::count`, `codec.rs:287-293`). Reached from save load
  (`save/items.rs` ITEM section) for every pocket/body/laid item. Contrast ADR-0008's contract
  (corrupt files are refused, never a crash), relied on in `docs/audits/bug-hunt/saving.md`.
- **Failure scenario:** A hand-edited or damaged save whose ITEM section nests
  `Piece(Block, [Piece(Block, […])])` tens of thousands deep (each level ≈30 bytes: tag, empty
  material, density, form, wall, wear, flags, inner count) decodes by unbounded recursion and
  aborts with a stack overflow instead of returning `Damaged`. At ≈400 bytes of stack per level,
  a ≈150 KB crafted section suffices on a 2 MB thread. Legitimate nesting is shallow (a container
  must fit inside its parent's inside, so shipped content nests a handful deep), so a depth cap
  costs nothing. The same recursion serves `Item::mass`/`species` on any value that survives.
- **Fix sketch:** Thread a depth budget through `Item`/`Store` decode (refuse beyond, say, 64 —
  far above any container chain pack data can nest) and return `DecodeError`.
- **Test:** `deeply_nested_items_are_refused_not_a_crash` — encode-by-hand bytes nesting a Piece
  inside itself 100_000 deep; assert decode returns `Err` (today the process aborts).

## 6. A strip is whatever thin block is first to hand — stiff sheets bind with absurd hold — wrong physics, confidence medium

- **Where:** `crates/creeer_server/src/world/making.rs:290-292` (`is_strip`: `Block` with
  `min*10 < max` — compares the thinnest edge to the *longest*, despite the comment "ten times
  wider than it is thin"); strip search `:244-264` (pockets, then laid); hold formula
  `crates/creeer_sim/src/making.rs:170-176` (`tension = strength * strip.y * strip.z`,
  `hold = 2 * wraps * tension * FRICTION`). `Piece::coiled` (`items.rs:114-126`) already encodes
  the flexibility idea (thin ≤ 3 mm) that `is_strip` ignores.
- **Failure scenario:** Any pocketable or laid thin-but-stiff sheet qualifies as a "strip": e.g. a
  pack-defined spruce sheet 0.17 × 0.10 × 0.01 m fits a thigh pocket, passes `is_strip`
  (0.01·10 < 0.17), and with a light haft/head (wrap ≈0.08 m, 2 wraps) `bind_split` credits it
  `tension = 24 MPa · 0.10 · 0.01 = 24 kN` of cord tension, `hold ≈ 48 kN` — against ≈2.7 kN for a
  real bast strip. The "binding" is a 10 mm board credited as if it could be wound twice around a
  12 mm haft at full plank tensile strength; the resulting tool effectively cannot come apart, and
  the whole sheet's mass is swallowed as binding. (Shipped kit boards are not reachable this way:
  at ≥0.45 m they stay bodies, and `find_strip` only searches pockets and laid items — this needs
  a pack-defined pocketable sheet, which `Densities::make` accepts.) Should: a binding strip is a
  flexible strip — thin (the coiled threshold), with cross-section width×thin from sorted dims.
- **Fix sketch:** Make `is_strip` require the coiled/flexible shape (thin ≤ 3 mm, width from sorted
  extents) and compute tension from sorted `width·thin` in `bind_split`, not raw y·z.
- **Test:** `a_stiff_sheet_is_not_a_binding_strip` — pocket the 0.17 × 0.10 × 0.01 spruce sheet,
  haft in hands, stone head in reach; `Command::Bind`/`bind` refuses for want of a strip (today:
  succeeds with hold ≈48 kN).

## 7. Held-piece and bound-head orientation ignore forms whose longest axis is z — wrong physics, confidence medium

- **Where:** `crates/creeer_sim/src/items/assembly.rs:155-173` (`Assembly::held`: rotates only
  y→x when `size.y > size.x` at `:159-163`, but offsets the centre by half the *max* extent along
  +x at `:167` regardless); `crates/creeer_sim/src/making.rs:183-188` (`bind_split` head turn:
  IDENTITY if `size.y > size.x`, else RotZ 90° — neither brings a z-longest head across the haft).
  The codebase's own `piece_profile` (`world/building_parts.rs:326-340`) handles all three axes.
- **Failure scenario:** A pack-defined kit block 0.02 × 0.05 × 0.30 m (accepted by
  `Densities::make`, `items/kit.rs:151-168`: positivity only) picked up and swung: `held()` leaves
  its long axis along z and puts the centre at x = 0.15 (outside the piece's x extent), so `strike`
  comes out ≈0.16 m instead of 0.30 m and the effective mass at the striking point is off ≈2.4×
  (`swing_of`, `strike.rs:89-104`). Bound as a head, the same stone stands along ±z out of the
  tool's swing plane: drawn sideways through the haft and its reach contribution in xy is ignored
  by `swinging()` (`assembly.rs:116`, truncate). Shipped creators are canonical (scatter stones
  x≥y≥z, `scatter.rs:126-130`; kit blocks x-longest by convention), so this bites only
  pack-defined items — but packs are supported input and `make()` accepts the form.
- **Fix sketch:** Rotate the actual longest axis onto +x in `held()` (RotZ for y, RotY for z) and
  onto +y in `bind_split` (RotX for z), with deterministic tie-breaks.
- **Test:** `a_z_longest_piece_is_held_by_its_long_end` — Block(0.02, 0.05, 0.30) swinging:
  assert `strike ≈ 0.30` and `carry ≈ 0.15` (today strike ≈0.16).

## 8. A piece carrying both an edge and a working end loses its edge in the codec — minor, confidence high (code) / low (reachability)

- **Where:** `crates/creeer_sim/src/items/codec.rs:40-62` (encode match: `(Some(edge),
  Some(working))` falls into the working arms and the edge is never written), decode `:83-113`
  (working tags decode `edge: None`).
- **Failure scenario:** `Piece` (pub fields, `items.rs:58-72`) with both `edge` and `working` set —
  as `Tool::to_item` produces for a tool whose pack row has both `edge` and `teeth`
  (`tools.rs:110-124`) — encode/decode round-trips physics (`profile_of` at `items/contact.rs:45-66`
  prefers working anyway) but silently drops the edge: after a save/load the piece no longer
  describes its edge in inventory text. No shipped creator sets both (grep: only `to_item` sets
  `working`, and it has no production callers; W3-4 deletes it), so today this is a latent codec
  asymmetry rather than player-visible.
- **Fix sketch:** Encode the two options independently (two tags), or assert/document mutual
  exclusion at construction.
- **Test:** `a_piece_with_edge_and_working_end_round_trips` — build such a piece, encode/decode,
  assert equality (today `edge` comes back None).

---

## Checked and found sound (no findings)

- **Store fit and transfer conservation:** sorted-extents refusal (`items.rs:315-328`) matches
  axis-permuted box fitting; `Bulk` merges add volumes exactly (`items.rs:170-195`, positive
  densities), `split` keeps the remainder exact (`:159-166`), and the random-move proptest in
  `items/tests.rs:121-160` pins mass/species conservation through pockets. Server stow/put_in
  pre-check `refuses` on the same state they then mutate, and `give_back` preserves the item on
  refusal (`world/items.rs:219-277,370-374`); `pick`/`scoop` pocket branches pre-check identically
  (`world/loose.rs:34-52,170-199`) — no reachable refusal-after-consumption path found there.
- **Containers:** `put_in` refuses self-nesting (`held == container`, `world/items.rs:259-261`)
  and held-by-other (`reached_item`); `change_container` updates the body mass and notifies
  lookers (`:318-337`); contents mass is included in `Item::mass`/`species` (`items.rs:208-266`).
- **Bind consumption order (strip vs head identity):** a lying strip and a lying head cannot be
  the same id (a strip-shaped stone is refused as a head, `world/making.rs:208-211`); pocket
  strip index is captured after validation with no mutation before the take (`:212-225`).
- **Kit/pockets data handling:** `Densities::make` validates form and wall (`items/kit.rs:151-168`),
  `pockets()` validates sizes (`:185-205`); shipped outfit pockets are pinned by test.
- **Density precedence:** `Densities::of` is materials-first while `hardness`/`colour` are
  rock-first (`items/kit.rs:86-140`); the one shipped name collision ("granite", engineering
  2650 kg/m³ vs rock granite) is numerically coherent, and each method documents its order — no
  player-visible mixing found.
- **Determinism:** no HashMap iteration in the items/making paths read (BTreeMap/BTreeSet and Vec
  order throughout; `find_strip` iterates laid ids in BTreeMap order); all sim floats are `f64`.
- **Apart/bind_split mass:** `apart` returns exactly parts+bindings (`making.rs:235-241`);
  `bind_split` refuses <2 wraps (`:171-174`) and carries the whole strip mass into the assembly.

## Verification

Independent re-trace of every finding above (callers, guards upstream, existing tests, and
`docs/future-improvements.md` / LAWS.md known breaches / sibling audits). Verdicts: **CONFIRMED** =
reachable from game state (pack-defined data counts where a shipped code path accepts it);
**UNREACHABLE** = wrong in isolation but guarded upstream or never constructed by any game path;
**WRONG** = misreads the code; **KNOWN** = already tracked.

| # | Verdict | Reason (one line) |
|---|---|---|
| 1. Bind steals a held head | CONFIRMED | `reached` checks distance/on-body only (`world/reach.rs:67-121`); `bind` never checks `carrying` before `remove_item` (`world/making.rs:226-231`), bypassing both `reached_item`'s held check (`world/items.rs:207-213`) and `take_hold`'s (`world/carry.rs:114`); victim's stale entry self-heals next tick (`world/hands.rs:55-57`) but the stone is already in A's tool. |
| 2. Heavy head partial transaction | CONFIRMED (creative/play content) | Consumption (`world/making.rs:220-231`) precedes `swap_held` (`:237`); `put_in_hands` adds the body then `take_hold` refuses on mass (`world/items.rs:343-351`, `world/carry.rs:124-126`); shipped trigger is the 1000 kg kit test weight (`data/kit.ron`). Mass is stranded in a loose Made body, not destroyed — severity is the false failure after consumption. |
| 3. Swinging mass accounting | CONFIRMED | `mass()` includes bindings (`items/assembly.rs:81-84`) but `swinging()` inertia/moment sum parts only (`:109-121`); `Item::swinging` clones the Piece without its `inside` (`items.rs:138`). Both reachable with shipped content (every bound tool; a filled crate in hand). Distinct from the known container-inertia simplification (`future-improvements.md` "Items, closer"), which is about the physics body's tensor, not the strike law. |
| 4. Repeated bark stripping | CONFIRMED | `strip()` guard is radius-only (`making.rs:116-118`); `Piece` has no bark state (`items.rs:58-72`); server Strip is repeatable on the same held branch (`world/making.rs:162-164`). Mass conserved per peel; species transmuted after the first 1.5 mm bast layer (ADR-0030 decision 4). |
| 5. Codec recursion depth | CONFIRMED (crafted/damaged save) | `Item` decode recurses via `Vec<Item>` (`items/codec.rs:165`, `creeer_math/codec/impls.rs:67-72`); `Reader::count` bounds by remaining bytes only (`creeer_math/codec.rs:287-293`), no depth anywhere in the chain; breach of ADR-0008's refused-never-crash contract. No shipped writer produces deep nesting. |
| 6. Stiff sheet as binding strip | CONFIRMED (pack-defined sheet only) | Predicate (`world/making.rs:291`) + selection (pockets/laid, `:244-264`) + tension (`making.rs:175-176`) all trace as stated, and a pocketable sheet passes `make`/stow/bind end-to-end; but shipped boards (≥0.45 m) stay bodies and are never laid (`world/laid.rs:69` gate) or pocketed, so shipped content alone cannot trigger it. |
| 7. Z-longest held/bound orientation | CONFIRMED (pack-defined forms only) | Turn logic at `assembly.rs:159-167` and `making.rs:185-188` indeed never maps z→x/+y; `Densities::make` accepts such forms (`kit.rs:151-168`). All shipped creators are canonical x-longest (scatter `scatter.rs:126-130`, kit.ron, `strip()`/`lay_bark_strip` x=length), so shipped play is unaffected. |
| 8. Edge+working codec loss | UNREACHABLE | Encode loss is real (`items/codec.rs:40-62`), but no production path constructs both fields: the only `working` setter is `Tool::to_item` (`tools.rs:118`, zero production callers, deleted by W3-4); bind/knap/strip set `edge` only. Latent API asymmetry, not a reachable game bug. |

Not KNOWN: none of findings 1–7 appears in `docs/future-improvements.md`, the LAWS.md known
breaches, or the sibling audits (`physics-core.md` finding 2 covers decode *validation* of
dimensions, not recursion depth (5); `saving.md` covers entity references in saves, not held-state
checks in bind (1)). Finding 8's only construction path sits in code W3-4 deletes, hence
UNREACHABLE rather than CONFIRMED.

### CONFIRMED, ranked by what a player notices first

1. **#1 — binding steals a held stone.** Two players standing together: one player's held cobble
   is consumed into the other's tool; the victim's hands are locked on a ghost entity until the
   next tick's `carry_before`.
2. **#2 — heavy-head bind lies about failing.** Creative/bridge play: strip, haft and a 1 t test
   weight vanish into an unliftable Made body at the player's hands while the reply says refusal.
3. **#4 — repeated bark stripping.** Pressing Strip on one branch farms bast strips from its
   wood interior until it is 12 mm across.
4. **#3 — swinging mass accounting.** Silent: every bound tool's swing energy/carry is off by the
   binding's share, and a filled crate strikes as if empty. Ranked below the loud failures despite
   being the most common.
5. **#5 — crafted-save stack overflow.** Catastrophic when triggered, but requires a damaged or
   hand-edited save file.
6. **#6 — sheet-as-strip hold.** Pack-defined pocketable sheet binds at ~48 kN where bast gives
   ~2.7 kN; shipped kit cannot reach it.
7. **#7 — z-longest orientation.** Pack-defined forms only; shipped kit and scatter are canonical.
