# Playtest 2026-12-11 — aim-and-hit (symptom 5 and notch placement)

Read-only audit at `677f3c4` (the playtest commit). No code was changed and nothing was
compiled (brief `00-readonly.md`). Scope: why the crosshair does not always see a tree it is
squarely on, and why blows on a tree do not always land or notch where aimed. Checked first:
LAWS.md (laws 1, 4, 5, 9, 10 and the known-breaches table), `docs/audits/g3-interaction-audit.md`
(F9, F11), `docs/audits/bug-hunt/tree-look.md`, `docs/audits/w3-progress-2026-12-11.md`,
`docs/future-improvements.md:93`, `docs/plans/W3-12-one-aim.md`, `ARCHITECTURE.md:148`.

## TL;DR — one root cause, two faces

The tree aim pipeline has **three different shapes for the same trunk and throws the crosshair
point away halfway through**:

1. The client only tests for a tree *after* a body-or-terrain ray (`meant`) has already hit
   something within a reach-sized length — so a horizontal crosshair on a trunk with ground/sky
   behind it beyond that length returns **nothing at all** (no ring, no prompt, dead click).
2. What the client did find is reduced to `(tree id, height)`; the exact hit point is dropped
   from the command. The server re-derives the blow from the **striker's body position**,
   casting along the body-to-tree direction through the **straight** stem axis — while the
   drawn trunk and the server's own solid both follow the **bowed** centreline.

Face 1 explains the screenshot (crosshair on a birch ~1 m away, nothing aimed). Face 2 explains
blows that miss a trunk the crosshair was on, and notches that appear on the wrong face. Both
are LAWS 4/9/10 breaches ("what you see is what is simulated"; "the same action gives the same
result"), and both are instances of a known, recorded breach — LAWS.md:167 lists the separate
standing-tree strike path as a breach of laws 1 and 7, to be removed by the W3-9/W3-12 work —
but the specific mechanisms below are not recorded anywhere.

## Trace (client → server → draw)

| Stage | Code | What it uses |
|---|---|---|
| Crosshair kind | `planet_aim::target` `crates/creeer_client/src/planet_aim.rs:39-119` | camera ray for loose/tree; eye ray only in the fallback body/ground branch |
| Near hit | `Connection::aim_skipping` `crates/creeer_server/src/client/aim.rs:127-247` | replicated bodies (poses) + terrain `ground_ray`; **standing trees are not in it** (no entity exists for one) |
| Tree test | `TreeView::aim` `crates/creeer_client/src/tree_view.rs:219-276` + `tree_aim.rs:26-64` | tapered-segment cylinders on the skeleton centreline rings (`aim_points`, grown tree) or a straight `stem_only` fallback |
| HUD ring/prompt | `hud.rs:78-83` → `hud_seen.rs:139-158` → `prompts.rs:178-185` → `hud_crosshair.rs:40-47` | ring+name+Strike prompt only if `target()` returned `Some` and (for Strike) axe `armed` and not swinging |
| Click | `PlanetView::use_tool` `crates/creeer_client/src/planet_view.rs:327-348` | `target` filtered by `in_reach`; tree → `Connection::strike_tree(tree, z, Some(aimed))` |
| Command | `Command::StrikeTree{tree,height,started}` `crates/creeer_net/src/message/command.rs:67-71`, built at `crates/creeer_server/src/client/aim_strike.rs:59-74` | **only id+height+tick leave the client; `aimed.point` is kept only for the local swing drawing/sound lock** |
| Accept | `ServerWorld::strike_tree` `crates/creeer_server/src/world/felling.rs:23-48` | swing gate + height range + reach to a straight-axis point; locks `Aim::Tree(tree, z)` (`strikes.rs:27`) |
| Blow falls | `strikes.rs:233-244` → `contact_standing_tree` `crates/creeer_server/src/world/contact_standing.rs:16-189` | body-direction ray through straight axis (0,0,z) against the bowed `CurvedStem` solid (`spawn.rs:144-194`, rings on `centreline_at`) |
| Sound/member | server `StruckMember` a/b = straight leaned axis ±0.8 m (`contact_standing.rs:56-61`); client-drawn swing aims at the locked camera point (`aim_strike.rs:112-119`) | the ear and eye are told two different contact points for the same blow |

Drawn trunk for reference: whole standing trees are GPU instances from the variant skeleton
(`tree_view.rs:316-362`, turn = `spine::mesh_turn`); after the first hit the lower stem is drawn
from the encoded solid (`tree_view.rs:159-165`). The lean algebra (`mesh_turn` vs
`leaned_stem_turn`, `crates/creeer_sim/src/trees/spine.rs:46-54`) is the same rotation — that
part checks out (also `review-7571bdc-a5c339e.md:837`). What differs is not the lean **rotation**
but the **centreline**: drawn and solid follow `centreline_at(z)` (bow+wiggle,
`crates/creeer_sim/src/trees/stem_profile.rs:12-25`); two of the three reach checks and the
server's blow ray use the straight point `(0,0,z)`.

## RC1 — The tree test is gated on unrelated background (screenshot) — confidence high

`planet_aim.rs:49`: `let meant = connection.aim_skipping(...length...)?;` — the `?` returns
`None` for the whole target if the camera ray meets **no body and no terrain** within
`length = |camera−hands| + REACH(2.5) + NAMED(2.0)` (`planet_aim.rs:16,45`;
`crates/creeer_sim/src/reach.rs:11`). Only afterwards are loose things (`:55-56`) and trees
(`:76-81`) tested, and only against `t < meant.distance`.

Numbers: first person puts the camera at the eyes, ≈0.85 m above the hanging hands
(`reach.rs:102-104` test: hands 0.65–0.9 m, eyes 1.5–1.75 m), so `length ≈ 5.3 m`. A ray from
1.6 m eye height hits flat ground within 5.3 m only if pitched down more than
atan(1.6/5.3) ≈ **17°**. Aiming at a trunk at chest height 1 m away is pitched a few degrees —
the ray continues past the (entity-less) trunk and either hits ground metres behind or nothing
within 5.3 m. In the nothing case `target()` is `None`: `hud_seen.rs:139-141` then produces no
name, `prompts.rs` no prompt, `hud_crosshair.rs:40-46` a plain crosshair — exactly the
screenshot. In the far-ground case the tree test runs but the fallback branch's own gate
(`from_hands ≤ REACH+NAMED = 4.5 m`, `planet_aim.rs:108`) also yields `None` for the ground
point, so any tree-test miss is invisible rather than shown as "ground". Third person is the
same bug with a longer leash (`length ≈ 9 m` from the 4.5 m boom, `planet_camera.rs:29-30,152`).

This is also why it is intermittent: pitch the crosshair down at the foot (ground behind within
length) and the tree suddenly exists; raise it to mid-trunk against distance/sky and it vanishes.

Checked and *not* sufficient to explain the screenshot:

- The tree raycast itself (`tree_view.rs:219-276`, `tree_aim.rs:26-64`) is sound for a grown
  tree: segment chords between skeleton rings (`skeleton_grow.rs:153-160`, ≤~1.5 m spacing)
  deviate from the centreline curve by millimetres (sagitta of the sine bow over one segment),
  and a centre-on-trunk ray hits regardless of fluting.
- The `stem_only` straight fallback (`tree_view.rs:235-241`; straight rings at
  `grow.rs:193-205`) would miss on a bowed trunk, but it only fires for trees **not** in the
  grown cache, which holds every tree within `GROW_NEAR = 16 m` of the camera
  (`tree_view.rs:32,107-118`). A tree within hand reach of a walking avatar is always within
  16 m of that avatar's camera (≤4.5 m boom + 2.5 m reach). Latent, not this bug — but it must
  still go (see Fix), because `member_at` uses `stem_only` unconditionally
  (`tree_view_member.rs:20-32`, sound member only).
- Fluting: aim/solid use the mean fluted radius (`surface_radius`/`stem_rings[].radius`),
  the drawn bark peaks ±24% of radius outside it for birch (`trees.ron:120`,
  `mean_flute_radius`). That shrinks the hittable band near the *edge* of the trunk by ~3 cm at
  dbh 0.25 m; it cannot miss a crosshair "squarely" on the trunk.
- Drawn ⇒ cells loaded: the same `cells` map feeds both `draw` and `aim`
  (`tree_view.rs:146,227`), so a visible-but-unaimable tree is not a streaming gap.

## RC2 — The blow is re-aimed from the body, along a straight axis (misses + misplaced notches) — confidence high (mechanism), medium-high (frequency)

The client discards the hit point (`aim_strike.rs:59-74` sends only `tree, height, started`;
`command.rs:67-71`). The server rebuilds four things from the striker's **centre position**:

- azimuth: `from_dir` = horizontal direction from tree base to avatar centre, in the leaned
  frame (`contact_standing.rs:38-40`); `aim_local = −from_dir` (`:40`);
- ray line: from `(0,0,z) + from_dir·(r_z+0.6)` along `−from_dir` (`:53-54`) — through the
  **straight axis point**, at the client-supplied height `z`;
- radius: `r_z = grown.radius(z)`, the analytic taper (`grow.rs:229-235`), not the surface
  radius the solid is built from (`surface_radius(z)`, `stem_profile.rs:29-39`); the code itself
  notes the mismatch at `:76-81`;
- swing way: the generic body path computes the head's way from shoulders→point at blow time
  (`strikes.rs:268-277`); the tree path never does — the wedge is driven horizontally along
  `aim_local` with an edge tangent from `from_dir` (`contact_standing.rs:42-44,70-71`).

Consequences, in order of how often a player will meet them:

1. **Wrong face.** The avatar's centre-to-base azimuth is unrelated to the look ray. The body
   never yaws (`reach.rs:5`); a player strafing or standing obliquely (or in third person,
   camera 4.5 m behind the centre, `planet_camera.rs:152`) aims the axe at one face and the
   notch is cut on the centre-facing face. The drawn swing aims at the client's locked camera
   point (`aim_strike.rs:112-119`) while the server cuts elsewhere — the player *sees* the axe
   land on face A and a notch grow on face B. Azimuth error is unbounded within reach (~90°
   is trivial: stand north of the trunk, look east at its east face).
2. **Bow miss → silent miss.** The solid's rings sit on `centreline_at(z)`
   (`spawn.rs:156-157`), bowed aside of `(0,0,z)`. Birch: `trunk_curve 0.030`
   (`data/flora/trees.ron:121`), `bow_amp = (0.030·height·[0.65,1.35]).min(0.65)`
   (`skeleton_grow.rs:44`) ≈ 0.3–0.65 m for a 15–20 m birch, `sin(πu)` shaped (`:55`), plus a
   gnarl wiggle (`:56`, up to ~4 cm at dbh 0.25). At z = 1.3 m (u ≈ 0.07) the centreline is
   ~0.07–0.14 m aside; a small birch's surface radius there is ~0.07–0.13 m. The body ray
   passes at perpendicular distance `bow·sin(Δazimuth)` from the centreline; whenever that
   exceeds the surface radius, `solid.raycast(...)?` returns `None` (`contact_standing.rs:54`)
   and the blow falls as a **Miss** (`strikes_fall.rs:94-104`) on a trunk filling the crosshair.
   The miss chance grows with height (bow ∝ sin(πz/H)) and shrinks with girth — exactly the
   "sometimes detects, sometimes not" pattern, species by species (birch/oak curve 0.030/0.026
   vs spruce 0.008, `trees.ron:59,90,121,155`). Symmetric case: if bow+flare toward the striker
   puts the ray origin *inside* the solid, every convex cell reports no hit from an interior
   origin (`crates/creeer_sim/src/solid/clip.rs:127-130`) — same `?`, same silent miss.
3. **Glance instead of cut.** `apply_contact` errs on a glance/blunt contact
   (`crates/creeer_sim/src/solid/work.rs:97-105`); the tree path catches the error, notes it to
   the striker and still reports a landed blow at the hit point (`contact_standing.rs:85-88`) —
   sound and member on wood, no wood removed, no notch. A bow-shifted hit on a side face makes
   the surface normal oblique to the body-aligned `aim_local`, manufacturing glances a
   crosshair-aligned blow would not take. (A Peel outcome likewise returns after bark only,
   `:151-155` — correct physics, but indistinguishable to the player from "nothing happened".)

### The three reach checks disagree with each other

Same blow, three different points, three different radii:

| Check | Point | Radius | Where |
|---|---|---|---|
| Client offers target | camera-ray surface point | — (point itself) | `planet_aim.rs:83-94` |
| Server accepts swing | straight axis `base + turn·(0,0,z)` | analytic `radius(z)` subtracted | `felling.rs:38-45` |
| Server lands blow | leaned axis `base + leaned·(0,0,z)` | analytic `radius(z)` subtracted | `contact_standing.rs:29-35` |

The accept and land points differ by the lean (`mesh_lean` up to ~0.08 rad combined for
birch, `spine.rs:38-43` → ~10 cm at z = 1.3 m, more higher up), and both ignore the bow
(§RC2.2). A swing accepted at click can therefore fail at the blow — after the client has drawn
it — and cases near the 2.5 m boundary flip depending on which side of the trunk the player
stands. The miss-position helper repeats the straight point a third time
(`strikes_fall.rs:55-57`).

## RC3 — Secondary false offers and silent paths — confidence high

Bugs that each produce "the prompt lied" or "the blow went nowhere" on their own:

- **Stump prompt.** After felling, `TreeView::aim` still targets the standing stump
  (`top = cut.z`, `tree_view.rs:243-244,262`), so the HUD offers Strike on a stump; the server
  refuses (`standing()` is `None` for felled trees, `trees.rs:68-75`). Dead click with a
  refusal note the player must go looking for.
- **Foot rejection.** Aim allows `z ∈ [0, top)` (`tree_view.rs:262`, rings start below ground
  at z = −0.45, `skeleton_grow.rs:153`); the server rejects `height < 0.05`
  ("not on its stem", `felling.rs:32-34`). Crosshair on the flared foot — a natural felling
  aim — is refused after being offered.
- **No eye occlusion for trees/loose.** The tree and loose branches return before the eye-ray
  test that the body/ground branch runs (`planet_aim.rs:57-106`), and `strike_tree` has no
  eye/ground occlusion check at all (contrast `reached()` for bodies,
  `crates/creeer_server/src/world/reach.rs:111-119`). A tree seen *over* a crate gets struck
  *through* it. Already recorded as F11 in the interaction audit — still live, and it cuts the
  other way from RC1: too-eager here, blind there.
- **Every silent exit on the blow path.** Client: `use_tool` returns without any feedback when
  target is `None`, out of reach, or bare-handed-on-tree (`planet_view.rs:333-344`); held-LMB
  repeat (`app/planet.rs:130-135`) simply re-runs that and re-fires nothing. Server accept:
  swing gate errors (`strikes.rs:112-153`: busy, no swinging item, unknown head material,
  fallen) and `strike_tree` errors (`felling.rs:30-45`) become a `Refusal` note — but the
  client already drew the swing optimistically (`aim_strike.rs:83-129`), and a refusal inside
  the swing span is even classified `StillSwinging` (`server/reach.rs:76-80`). Blow: fallen
  striker, tool dropped mid-raise, no locked head, tree felled meanwhile, reach re-check, and
  the raycast `?` above (`strikes.rs:218-235`, `contact_standing.rs:23-35,54`) all become a
  Miss report — heard as a miss at best, and indistinguishable from "the game didn't detect my
  hit" when the crosshair was on wood.

## What is already recorded (not re-reported as new)

- Separate standing-tree strike path / promotion on first hit: LAWS.md:167 (laws 1, 7 breach);
  `ARCHITECTURE.md:148,229` and `docs/plans/W3-9-rooted-tree.md` already plan its deletion.
- Loose/tree eye occlusion: interaction audit F11 (`g3-interaction-audit.md:399-415`), proposal P9.
- Rendered-vs-physics bow for the *load* law: `future-improvements.md:93`. Note the load bow is
  the one place the bow is already priced in (`load_at`, `contact_standing.rs:165`); RC2 is
  about the *hit geometry*, which that entry does not cover.
- Dead clicks eating input: quality-map (`docs/audits/quality-map.md:163`, F2.4 in the
  interaction audit). RC1 is a specific, deterministic trigger for it on trees.

## The fix a senior engineer would land

One generic interaction (Principle 14, LAWS 5/12): the crosshair ray finds the nearest drawn
thing; the blow is applied at that point, along the swing's way, on the solid that is drawn.
Concretely, in dependency order:

1. **Client: one ray, no background precondition.** In `planet_aim::target`
   (`planet_aim.rs:39-119`): cast the camera ray once over *all* candidates — bodies/terrain
   (existing `aim_skipping`), loose things, standing trees — each with distance `INF` when
   absent; pick the nearest; then apply the existing eye-ray occlusion test to whichever won
   (generalising `:100-106`, fixing F11 in the same move). Delete the `meant?` gate (`:49`) and
   the strict `t < meant.distance` filters (`:56,81`). `TreeView::aim` keeps its centreline
   segment maths for now, but (a) only `grown` trees are used — candidates passing a cheap
   broadphase (base within reach of the ray) are grown via the forest cache; delete the
   `stem_only` fallback from the aim path (`tree_view.rs:235-241`); (b) felled trees are
   skipped (kills the stump prompt); (c) `member_at` switches from `stem_only`+analytic radius
   to the grown `centreline_at`/`surface_radius` (`tree_view_member.rs:13-46`).
2. **Protocol: carry the point.** Add the aimed point to `Command::StrikeTree`
   (`command.rs:67-71` — a `Target`-shaped `at`/`seen`, mirroring `Command::Strike`), pass
   `aimed.point` in `strike_tree_command` (`aim_strike.rs:66-74`, today dropped), and lock it
   in `Aim::Tree(tree, local_point)` exactly as `Aim::Body` locks a body-local point
   (`strikes.rs:78-85`). The server validates it the way `reached()` validates bodies
   (`world/reach.rs:67-121`: finite, on the stem solid within a tolerance derived from the
   flute/aim tolerance, within the one reach law) — and, better, *re-casts* from the point
   (step 3), so a point inside the tolerance band needs no magic constant of its own.
3. **Server: cut where the point is, along the swing's way.** In `contact_standing_tree`
   (`contact_standing.rs:37-54`): delete the striker-centre `from_dir` reconstruction. Get the
   hit by casting the promoted solid from `point_local − way·0.6` along the swing's `way`
   (computed at the blow from shoulders→point, as the generic path already does at
   `strikes.rs:268-277`, with `point` the locked crosshair point transformed into the solid
   frame). The notch then lands on the aimed face by construction, at the aimed height, on the
   bowed surface — and a miss is a real miss. Replace every straight `(0,0,z)` +
   `grown.radius(z)` with `grown.centreline_at(z)` + `grown.surface_radius(z)` in this
   function, in `strike_tree`'s reach point (`felling.rs:38-45`), in `aim_point`
   (`strikes_fall.rs:55-57`) and in the returned member a/b (`contact_standing.rs:58-59`).
   Delete the `0.05..height` pre-check (`felling.rs:32-34`): the solid raycast is the arbiter
   of "on its stem". One shared reach predicate (surface point vs hands, `creeer_sim::reach`)
   used by client offer, server accept and server land — delete the other two formulations.
4. **End state (same branch if W3-9 lands, else the next):** standing trees spawn as solid
   bodies (`Kind::Solid`) from the start; client aim goes through the existing solid raycast
   (`client/aim.rs:184-196` — note `shape()` currently returns `None` for solids at `:110`
   because standing solids are not entities yet); `Command::StrikeTree`, `Aim::Tree` and
   `contact_standing_tree` are deleted and the generic `strikes::blow → contact_body` path
   handles trees like any other matter (LAWS 1/7/12, `ARCHITECTURE.md:148`). Steps 1–3 are
   deliberately the subset of that end state that fixes the playtest without waiting for it;
   nothing in 1–3 needs to be thrown away when 4 lands except the carried-point plumbing,
   which 4 absorbs.

What gets deleted outright: the `meant?` precondition and its two distance filters; the
`stem_only` aim fallback; the from-striker azimuth reconstruction; the straight-axis reach
points (×3) and the analytic-radius reach/origin in the tree path; the height-range
pre-check. Net code shrinks, per LAWS 12.

### Tests that fail today (write these first, LAWS 9)

- `crosshair_on_a_trunk_with_no_ground_behind_it_still_names_the_tree` (client,
  `planet_aim`): walking `PlanetView`, camera at eye height pitched ~2° at a known birch 1 m
  ahead, flat ground behind (ground hit >6 m), axe in hand. Assert
  `target().tree.is_some()` and a Strike prompt follows in `prompts`. **Today: `None`**
  (RC1 `?` at `planet_aim.rs:49`).
- `a_blow_cuts_the_face_the_crosshair_pointed_at_not_the_strikers_face` (server,
  `world/strike_*_tests.rs` style): standing tree, avatar placed north of it, aimed point on
  the east face at z ≈ 1.0 (transmitted per step 2), step the swing to its blow. Assert the
  standing solid's removed volume / `Cut` notch azimuth is within ~20° of the aimed azimuth.
  **Today: notch azimuth = striker azimuth (~90° off), or no notch at all** (point dropped).
- `a_blow_on_a_bowed_birch_lands_on_the_bowed_surface` (server): pick a birch species/seed/dbh
  and height where the test itself asserts the precondition
  `|centreline_at(z) − (0,0,z)|·sin(Δ) > surface_radius(z)` for the striker placement; blow at
  the crosshair point on the bowed surface. Assert a landed blow with removed volume > 0.
  **Today: Miss** (straight-axis ray passes beside the bowed solid).
- `a_blow_at_the_flared_foot_notches` (server): z = 0.02 m on the flare. Assert accepted and
  removes wood. **Today: Err "not on its stem"** (`felling.rs:32-34`).
- `a_felled_stump_offers_no_tree_strike` (client+server): fell a tree, aim at the stump.
  Assert the client target is not a strikeable tree (or the stump is generically strikeable —
  pick one behaviour and pin it). **Today: prompt offered, server refuses.**
- `client_offer_and_server_accept_agree_on_reach_at_the_boundary` (table test over
  azimuth/height/distance samples around 2.5 m on a leaning, bowed species): assert
  `target.in_reach` ⇔ `strike_tree` Ok ⇔ blow lands. **Today: the three predicates use three
  points (table above) and disagree near the boundary.**
- Regression: existing `strike_height_tests.rs` / `trees_tests.rs` blow sequences must keep
  their *counts* honest — re-derive expected blow counts from the aimed-point geometry, not
  from the old body-direction behaviour (LAWS: never weaken a test; justify any number change
  from first principles — here the change is "the blow now lands where aimed").

### Risks

- Protocol bump for `StrikeTree` (codec tag 24, `command.rs:227,314`): transient command, no
  save impact; both endpoints ship together. If step 4 lands in the same branch this churn is
  avoided — coordinate with the W3-9 owner.
- Point validation tolerance: the aim cylinder (mean fluted radius) and the solid (round,
  `surface_radius`) agree by construction, but the *drawn* fluted bark does not — a crosshair
  on a flute peak names a point up to ~0.25·r outside the solid. Re-casting from the point
  (step 3) absorbs this; a naive distance-to-surface check would need a tolerance that must
  come from the stated LAWS-4 tolerance for this shape, not a new magic number.
- Cheating/buggy clients naming points off the tree: the re-cast bounds the damage to "a blow
  somewhere on the stem within reach along the swing's way" — same trust level as today's
  height parameter, strictly better.
- Perf: growing candidate trees per frame in aim. Broadphase by ray distance first and grow
  only the winner (forest `grow_keyed` cache already exists); aim currently runs several
  times a frame (HUD, `use_tool`, sounds — `hud.rs:78`, `planet_view.rs:331`, `sounds.rs:165`),
  which is symptom 4's territory; do not regress it. (Not measured here — no-compile brief.)

## Verification

Read-only, no compiling (per brief). Every line above was traced end-to-end in the sources at
`677f3c4`: client aim → HUD → `use_tool` → command → server accept → swing lock → blow →
contact → replication of the cut (`trees.rs:207-243`) → client draw. Quantitative claims
(lengths, pitch threshold, bow magnitudes) are computed from the constants cited, not measured
in game. Screenshot-specific attribution (RC1 vs a stem_only/flute miss) is by elimination:
the drawn tree proves cells loaded; reach geometry proves the grown cache holds it; a
centre-on-trunk ray cannot miss the centreline cylinders — leaving the `meant?` gate as the
only path that yields *no target at all* for a squarely-aimed trunk.
