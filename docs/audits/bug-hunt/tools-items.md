# Bug hunt — tools-items (held head piece as `WorkTool`, `LockedHead`, `apply_contact`: server `strikes.rs`/`locked_head.rs`/`contact_work.rs`, sim `solid/work.rs` + `work/*`, `items/*`, `tools.rs` recipes)

Scope per brief. Not repeated (known/deferred or deleted by wave 3): full
swing energy on standing trees vs reduced-mass energy on free bodies
(`docs/future-improvements.md:64`), swing reach as the assembly corner
(`future-improvements.md:74`), the bow-saw frame inertia (`:73`), threaded
through `contact_standing_tree`, `try_limb_or_buck_crowned` and `cut_member`
(W3-7/9/10 delete them), and the `Bulk` literal fallbacks (the `Bulk::of`
deferral, ARCHITECTURE §1.4). The locking semantics themselves (head and
swing numbers fixed at swing start; empty hands at the blow miss) are
implemented as intended and covered by `tools_items_tests*`.

## 1. Peeled bark strips are spawned at a clamped length, so their mass is created or destroyed — leak, confidence high

- **Where:** `crates/creeer_server/src/world/contact_work.rs:203-232`
  (`lay_bark_strip`: `length = (vol / (width * thick)).clamp(0.25, 1.10)`,
  then a `Piece` of exactly `length × 0.07 × BARK` at spruce-bast density
  600 kg/m³ — strip mass = 0.063·length kg regardless of the peeled mass
  outside [0.01575, 0.0693] kg); the sibling gate at `:165`
  (`removed_mass > 1e-4` before laying chips, with no dust fallback).
- **Failure:** peel a glancing 2 g of bark off a spruce: a 15.75 g bast
  strip appears (mass created from nothing, ~8×). Peel a long deep strip
  of 80 g+: a 69.3 g strip appears and the rest vanishes. Sub-0.1 g chip
  removals likewise vanish instead of becoming dust. LAW 3 (nothing from
  nothing) is checked by conservation tests for every interaction; these
  two spawn sites are the exceptions. Should: strip length follows from
  the peeled mass unclamped (or the piece is laid as `Bulk` when a
  physical strip of that mass is below/above strip sizes), and
  sub-threshold removals lay dust.
- **Fix sketch:** drop the `.clamp(0.25, 1.10)` (keep a sanity cap far
  outside playable peels that falls back to `Bulk` for the excess), and
  lay chip dust for `removed_mass <= 1e-4` instead of skipping.
- **Test:** `peeled_bark_mass_is_conserved_at_both_ends` — lay strips for
  0.002 kg and 0.20 kg peels in a test world; assert the laid items' total
  mass equals the peeled mass to 1e-9 (today: 0.01575 kg and 0.0693 kg).

## 2. A held item of non-positive mass poisons the struck body with NaN impulse — crash, confidence medium

- **Where:** `crates/creeer_sim/src/strike.rs:148-163` (`swing_of` divides
  by `inertia = mass·gyration²` and by `centre`; mass 0 → spin/energy/mass
  NaN or ∞); the unguarded consumers `crates/creeer_server/src/world/strikes.rs:291-293`
  (`effective_mass`/`strike::impulse` then `apply_impulse(index, node, way * j, at)`
  with a NaN `j`, before any contact check) and `:295-297` (NaN energy into
  `contact_body`/`broken_by`); the admission path
  `crates/creeer_sim/src/items/codec.rs:70-86` (density and form sizes are
  only `finite()`-checked — zero/negative density or radius decodes fine)
  and `strikes.rs:121-124` (`ready_to_swing` accepts any `swinging()`
  result, mass unchecked).
- **Failure:** a save (crafted, corrupted, or written by a future bug)
  carries a piece with density 0. Pick it up and strike a log: the swing
  begins (swinging() is `Some`), the blow delivers a NaN impulse to the
  log's physics body — its velocity becomes NaN and the corruption spreads
  through contacts from there. Should: a non-positive-mass held thing
  refuses the swing (or swings as bare hands), and `Piece` decode rejects
  non-positive density / invalid forms the way `Densities::make` already
  does (`kit.rs:164`).
- **Fix sketch:** validate `density > 0 && form.valid()` in `Piece` decode;
  guard `swing_of`/`ready_to_swing` with `mass > 0.0 && inertia > 0.0`
  (refuse "nothing in hand to strike with" otherwise).
- **Test:** `a_zero_mass_piece_cannot_swing` — decode a piece with
  density 0 (assert decode now errors), and unit-test
  `swing_of(0.0, ..)`/`swing_of(-1.0, ..)` returning finite values;
  integration: strike with such an item held and assert the target body's
  velocity stays finite.

## 3. `Assembly::held` does not put a z-longest piece along its longest axis — swing inertia/energy wrong for those pieces — wrong physics, confidence medium

- **Where:** `crates/creeer_sim/src/items/assembly.rs:153-173` (the turn
  only handles `size.y > size.x` via a Z-rotation; a block/lump whose
  longest axis is z keeps identity), against its own contract at
  `:132-135` ("a single piece about its end (held by it along its longest
  axis…)", `at = X * 0.5 * long`); consumers: `Item::swinging()` for every
  single-piece strike (`strikes.rs:159-168` timing/energy,
  `locked_head` via `head()`).
- **Failure:** hold an elongated stone/lump whose longest axis is z
  (e.g. sizes 0.05 × 0.04 × 0.12 m): the dynamics view places it across
  the grip axis instead of along it. Its own inertia about the swing axis
  is computed for the wrong orientation (for that example the own term is
  ~4× too small, ~25% of total inertia with the parallel-axis term), so
  spin, swing energy and effective mass all read off a tool the player is
  not holding. Should: rotate the longest axis onto +X for every case
  (Y via rotZ, Z via rotY), as the docstring promises.
- **Fix sketch:** in `held()`, pick the turn by which axis is longest:
  x → identity, y → rotZ(π/2), z → rotY(−π/2) (sign to keep it a proper
  rotation with the piece extending +X from the grip).
- **Test:** `a_held_z_long_piece_swings_like_its_x_long_twin` — build the
  same block permuted (z-long vs x-long), assert `swinging()` mass,
  gyration, carry and strike agree (today gyration differs by ~10%+).

## 4. `Piece` codec drops the edge whenever a working end is present — minor, confidence high (mechanism) / medium (reachability)

- **Where:** `crates/creeer_sim/src/items/codec.rs:40-66` (encode match:
  `(Some(edge), None) → tag 1`, then `(_, Some(Toothed/Auger/Point)) →
  tags 2/3/4` — a piece with both loses its edge; decode `:87-118` always
  yields exactly one of them).
- **Failure:** a piece carrying both an `Edge` and a `WorkingEnd` —
  reachable today through a data-pack tool recipe with both `edge` and
  `teeth` set (`Recipe::item`, `tools.rs:122-136`, sets both
  independently) — silently loses its edge on the first save/network
  round-trip: edge wear/blunting (`digging.rs:286-289`) and the described
  keenness stop applying after reload, even though the profile (working
  end wins in `profile_of`) is unchanged. No shipped recipe sets both,
  hence minor. Should: the codec round-trips the piece it was given
  (encode edge and working as independent fields, or refuse both-set
  pieces at construction).
- **Fix sketch:** write edge presence+data and working presence+data as
  two independent trailing fields in a new tag, keeping tags 0–4 readable
  as migration for one release.
- **Test:** `a_piece_with_edge_and_teeth_round_trips` — encode/decode a
  piece with both set; assert both survive (today `edge == None`).

## 5. Recipe-built tools silently clamp their balance/length, so out-of-band recipes build a different tool than their row states — minor, confidence medium

- **Where:** `crates/creeer_sim/src/tools.rs:90` (`haft_len = length.max(0.2)`
  — a shorter recipe builds a longer haft), `:147-149` (head centre
  `solved.clamp(0.0, haft_len)` — outside the haft the recipe's `carry`
  datum is abandoned silently); the validator `problems()` at `:183-242`
  checks neither (it checks the *row's* carry/grip ranges, not the built
  item's).
- **Failure:** a modded/shipped recipe with, say, carry close to the haft
  end and a heavy head solves the head past the haft tip: the built tool's
  actual balance differs from the row's `carry` by more than the 3 cm the
  equivalence test bands (`tools.rs:288-341`), while `problems()` stays
  clean — the validator's datum and the built item disagree, and nothing
  fails. Shipped tools are inside the bands today. Should: `Recipe::item`
  errors when the solved head position or haft length had to be clamped,
  so the validator (which calls `item()`) catches the row.
- **Fix sketch:** return `Err` when `solved` is outside `[0, haft_len]` or
  `length < 0.2` had to be floored, with the same message style as the
  haft-radius refusal at `:92-97`.
- **Test:** `a_recipe_whose_balance_solves_off_the_haft_is_refused` —
  clone the axe recipe, move `carry` toward the tip with the head mass
  raised; assert `item()` errors and `problems()` reports it (today both
  pass with a clamped, mis-balanced tool).

## 6. The bark-peel test reads the raw aim, not the resolved drive direction — minor, confidence medium

- **Where:** `crates/creeer_sim/src/solid/work/sizing.rs:33-48` (`into` is
  aim-or-fallback-to-−normal, and everything else — glance, cleave, notch
  — keys off `into`/`normal_cos`), versus `:166`
  (`aim.dot(hit.normal).abs() < 0.42` for the peel branch, using the raw
  normalized aim).
- **Failure:** a contact with a zero aim vector (the documented fallback
  exists precisely for callers that cannot supply one) on a bark face:
  `into` correctly becomes head-on (−normal), the glance test passes it,
  but the peel test sees `aim·normal = 0 < 0.42` and peels bark off a
  head-on blow. Today's two server callers always pass a unit aim
  (`contact_work.rs:114` falls back to NEG_Z, `contact_standing.rs:40`
  is unit), so this is latent for the powered-contact caller W3-6 will
  add. Should: the peel branch tests `into.dot(hit.normal)` like every
  other branch in the function.
- **Fix sketch:** replace `aim` with `into` in the peel condition (and
  drop the now-unused raw-aim reads that remain only for the end-grain
  strike test at `:160-162`, which should likewise use `into`).
- **Test:** `a_head_on_blow_with_no_aim_notches_not_peels` — wedge contact
  with `aim_dir: DVec3::ZERO` on a bark face; assert `WorkKind::Notch`
  (today: `Peel`).

## Checked and sound

- Locking chain: `lock_head` (`strikes.rs:94-108`) and `swing_for`
  (`:159-168`) read the same held item in the same tick-batch with no
  mutation between; hardness refusal for unknown head materials is in
  `ready_to_swing` (`:127-136`); wear/binding are charged to the locked
  entity, and `wear_head`'s recomputed head index agrees with the locked
  profile because wear never changes form or edge presence
  (`digging.rs:155-173,280-290` — edge radius only ever grows via
  `worn_tip`, capped wear share at 1.0).
- Sizing maths: glance threshold `cos < 1/√(1+μ_eff²)` is the correct
  inversion of `tanθ > μ + bite/m_r`; `energy_useful = E·cos²θ` on fresh
  faces only; chip depth dimensionally consistent (`E/σ` in m³, cbrt to
  m) with the flake-length cap; saw/cleave patch extents are bounded by
  construction and centred on the hit (the end-grain cleave offset in
  `patch.rs:40-65` keeps the hit's grain coordinate, verified against the
  review-2 blocker it cites); every profile's sizes are clamped before
  use, and zero-size patches degrade to no-change through
  `plane_slab`/`wedge_planes` validation.
- Recipe equivalence: shipped tools build at exact recipe mass with carry
  and gyration inside the recorded bands (`tools.rs:300-341` test);
  blunt heads carry their tip as a `Point` working end *and* as geometry
  (thinnest dimension = 2·tip), so the drawn face and the striking profile
  agree (LAWS 4).
- The duplicated 0.25 hardness ratio (`contact_work.rs:20` vs the literal
  in `sizing.rs:87`) currently agree; noted here only so a future tuning
  change is made in one place (recommend the sim sizing read the shared
  constant, or the server pass it in the `Contact`).
