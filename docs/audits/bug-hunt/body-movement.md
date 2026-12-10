# Bug hunt — body-movement

Scope: character controller (`creeer_sim::character` + `legs`/`feet`/`footprint`/`mass`/`jetpack`/`swim`/`injury`),
ragdoll (`ragdoll.rs`, `bones.rs`), server people (`world/people.rs`, steering in `world.rs`/`server.rs`),
client prediction of the avatar (`predicted.rs`, `predicted/rewind.rs`, `predicted/nearby.rs`),
client look/walk input (`fly_camera.rs`, `planet_view.rs::walk/thrust`, `planet_camera.rs`) and the drawn
body's ground (`people_ground.rs`, `animate/facing.rs`, `animate/gait.rs`, `animate/stand.rs` skimmed).
Supporting code read where the trace required it: `surroundings.rs`, physics `world/strut.rs` and
`world/sleep.rs`, net quantisation/prediction (`predict.rs`, `quant.rs`).

Read-only hunt: no code was compiled or run (per brief). Every finding below was traced in code and is at
least medium-confidence after following callers across crates.

Already-known issues were excluded after checking `docs/audits/*`, `docs/future-improvements.md` and
`LAWS.md`'s known breaches: `hurt` not saved (`people.rs:31-33`, ARCHITECTURE §4/W3-0), the broken
30 cm-log stepping-over gate (`docs/audits/ignored-tests.md`, "One leg" in future-improvements),
legs pushing straight up however the body leans (future-improvements), the body never yawing and other
players' look direction not being replicated (future-improvements, "Where another player looks"),
the disagreeing hard-coded friction constants (LAWS breach 2), ragdoll joint cones / pass-within pairs
(ADR-0023, future-improvements), and instant (undriven) getting-up as a *position* feature
(future-improvements — finding 2 is about *where* it gets up, which that entry does not cover).
`sim::avatar` (the F5 ball) is test-only and deleted by wave 3 (ARCHITECTURE §5, W3-3), so it is not
reported. The run-speed cap (client asks 6.5 m/s, sim caps at `MOST_SPEED` 4.0) is documented
intentional behaviour (`play/walking_tests.rs:102-116`), not a bug.

Checked and found sound (no finding): the leg strut is one-sided and capped
(`world/strut.rs:95-103`, pushes never pull); network walk/thrust values are quantised on receipt and
capped by direction (`legs::most`, `clamp_length_max`), so no huge/NaN walk reaches `steer`;
`reach::eye` uses reach's own local `heights()` (head-centre offset, `reach.rs:18-27,82-84`), not
`character::heights().1` — the eye height is correct; sleeping characters keep their load bit-for-bit
by design (`character.rs:245-256`, `world/sleep.rs:68-80`) and wake via `wake_strutted` when their
support wakes; held-Jump bunny-hopping is tested behaviour (`fall_tests.rs:104-143`); feet/clip/patch
geometry in `feet.rs` is covered by `feet_tests.rs`; prediction agreement thresholds and template
handling in `predicted/nearby.rs` are deterministic (BTreeMaps throughout the tick path).

---

## 1. Avatars are spared from air and sea, so a player cannot swim or float — severity: wrong physics, confidence: high

- **Where:** `crates/creeer_server/src/world.rs:241-242` (`add_unlifted_as` calls `surroundings.spare(idx)`
  for every player avatar, reached from `avatar_of` at `world.rs:270`);
  `crates/creeer_sim/src/surroundings.rs:83-87` (`meet()` skips spared bodies entirely — no `Airframe`
  *and no `Floater`* is ever created) and `:114-116` (`renew()` also early-returns for spared bodies);
  the same spare is applied to the predicted avatar at
  `crates/creeer_server/src/predicted/rewind.rs:127-129`.
- **Failure scenario:** walk off a beach into the home planet's ocean. The swim stroke is the only
  vertical force available (`character/swim.rs:19-21` clamps total stroke to 80 N against a
  105 kg · 9.81 ≈ 1030 N weight), because the sea's buoyancy/drag floater is never created for an
  avatar body. The player sinks through the water (no drag either) to the seabed, takes the landing
  as a fall, and can only walk along the bottom; pressing Jump ("swim up") adds at most +80 N and
  cannot rise. What should happen is the behaviour the sim-level test already asserts
  (`character/swim_tests.rs:62-78`: centre floats within 0.6 m of the surface, swims, rises when
  asked) — that test never goes through `ServerWorld::add_unlifted_as`, so it does not spare the body
  and passes while production cannot swim. The client prediction spares its avatar the same way, so
  client and server agree on the wrong physics (no rubber-band, just sinking). Second manifestation:
  when a character falls in water, `ragdoll::fall` adds 14 segments via `World::add` (they *do* get
  floaters at the next `meet()`), but the pelvis stays at the spared avatar index and `renew()`
  (`world/people.rs:218`) is a no-op for it — the pelvis alone gets no buoyancy while every other
  segment floats.
- **Fix sketch:** delete both `spare` calls (server `world.rs:242`, predicted `rewind.rs:128`) so
  avatars get air frames and sea floaters like every other body — predicted and server both run
  `Surroundings::push`, so they stay consistent; if the old wind-drift concern must be kept, split
  `spare` in `meet()` so spared bodies still get floaters and only skip air frames.
  Test: `an_avatar_floats_in_the_sea` — a `ServerWorld` avatar (`avatar_of`) over deep water, 300
  ticks of default intent, assert `sea.depth(centre).abs() < 0.6` and speed < 0.05 m/s (mirroring
  `swim_tests::it_floats_swims_and_rises` but through the server path).

## 2. Getting up places the feet on the terrain under the pelvis, not on what the ragdoll lies on — severity: wrong physics, confidence: high

- **Where:** `crates/creeer_server/src/world/people.rs:235-241` (`rise()` uses
  `self.ground_under(lying)`); `ground_under` is terrain-only
  (`crates/creeer_server/src/world.rs:197-199` → `crates/creeer_server/src/world/spawn.rs:43-54`,
  a density march on the terrain SDF that knows nothing of bodies/structures).
- **Failure scenario:** be knocked down on the bridge deck over the gully (1.8 m deep,
  `people_ground_tests.rs:59-63` describes exactly this site), lie still for `RISES_AFTER`, and rise:
  the new standing body is created with its feet at the gully floor under the deck, more than a
  metre below the deck and below the fallen pelvis (`world/people.rs:233-234` promises "where its
  pelvis lies"). The ragdoll vanishes from the deck and the character appears standing in the gully
  under the bridge (or, for supports >~1.1 m above the terrain under the pelvis, simply never
  recovers the height — the legs ray from the risen hips cannot reach the deck above). Low supports
  (a crate on flat ground, a 0.2 m deck) accidentally self-correct because the legs find the support
  top from the hip ray and push the body up; anything over roughly a metre of air under the support
  does not. The same path is used on respawn only via the `Some(feet)` spawn argument, which is
  correct — the bug is the `None` ("where it lies") path.
- **Fix sketch:** find the support the pelvis actually lies on: raycast the physics world along
  `-plumb` from just above the pelvis (excluding the person's own segment bodies), and use that hit
  point as the feet, falling back to `ground_under` only when nothing is hit.
  Test: `a_fallen_character_rises_on_the_deck_it_lies_on` — knock a character down on a deck/crate
  2 m over flat terrain, run until risen, assert the standing centre is at
  `deck_top + CENTRE ± 0.1 m` over the terrain height, not at `terrain + CENTRE` in the gap below.

## 3. The ragdoll handover breaks momentum conservation whenever segments are lifted out of the ground or other bodies — severity: wrong physics, confidence: high

- **Where:** `crates/creeer_sim/src/character/ragdoll.rs:188-209` — segment centres are placed so
  their centre of mass is exactly on the body's centre `x` (`:190-193`), *then* each segment is
  individually moved by the ground lift (`:194-208`) and by `clear_of_bodies` (`:209`,
  `:302-333`). The spin is then solved from the inertia about the original `x`
  (`:212-218`) and segment velocities set to `v + spin × (p − x)` (`:224`) using the lifted
  positions, for which `Σ mᵢ(pᵢ − x) = M·δ ≠ 0` (δ = post-lift centre-of-mass offset).
- **Failure scenario:** a character knocked down while its box is dug into the ground or 13 cm into
  the crate that struck it (the case `ragdoll_tests.rs:139-169` was written for) falls with lifts of
  centimetres to ~0.15 m on the heavy segments. The handover then creates linear momentum
  `Δp = spin × M·δ` and angular momentum about the centre `ΔL = M·δ × v` out of nothing — for
  δ ≈ 0.1 m, v ≈ 3 m/s, spin ≈ 3 rad/s these are ~10% of the body's momentum and comparable to its
  angular momentum, exactly in the messy falls where the claim in the module doc ("keeps momentum
  and angular momentum", `ragdoll.rs:6-8`) matters. The existing exact test
  (`falling_keeps_momentum_and_angular_momentum`, `ragdoll_tests.rs:54-79`) places the body in empty
  air with no ground and no other bodies, so both lifts are no-ops and it cannot catch this.
  Secondary effect: joint world points are computed from the pre-lift standing pose
  (`ragdoll.rs:240`) while segment centres were lifted, so pivots sit off the segment ends by the
  lift differentials (`Joint::new` back-computes locals from current poses,
  `world/joint.rs:170-177`, so there is no solver jerk — the limbs are simply attached offset).
- **Fix sketch:** after the lifts, recompute the centre of mass and re-centre all segment positions
  onto `x` (iterating lift → re-centre twice so re-penetration stays millimetric), apply the same
  total displacement to the joint points, and only then compute inertia/spin/velocities.
  Test: `a_fall_into_the_ground_keeps_momentum` — the crate-overlap setup of
  `a_ragdoll_is_laid_out_clear_of_what_struck_it` plus v=(3,−1,0.5), ω=(0.5,0.2,−2); assert linear
  and angular momentum match the standing body to 1e-6 relative, and every joint point lies within
  its two segment boxes (+2 cm).

## 4. Jump speed is judged against the air, not against the ground it pushes off — severity: wrong physics, confidence: medium

- **Where:** `crates/creeer_sim/src/character/legs.rs:61-75` (`jump()`): the "landed" test correctly
  uses the velocity relative to the ground (`(v − ground_v)·up`, `:67`), but the gate
  (`v·up < 0.5·JUMP_SPEED`, `:68`) and the impulse size (`MASS·(JUMP_SPEED − v·up)`, `:69`) use the
  absolute velocity.
- **Failure scenario:** stand on a body rising at 2 m/s (a lift, a machine platform, a crate being
  hoisted, the person under you jumping) and press Jump while "landed" (relative velocity ≈ 0):
  the gate `2.0 < 1.4` fails and nothing happens — you cannot jump at all. Rising at 1.0 m/s the
  jump fires but leaves at only 1.8 m/s relative to the platform instead of 2.8 m/s. Descending
  platforms happen to come out right (separation speed is preserved), which is why this only shows
  upward. What the legs deliver is a push against the ground they stand on; the 2.8 m/s in
  `JUMP_SPEED` (`character.rs:75-76`, "how fast it leaves the ground") is a separation speed.
- **Fix sketch:** use `rel = (v − ground_v)·up` in both the gate and the impulse
  (`MASS·(JUMP_SPEED − rel.max(0))`), keeping the existing `landed` test unchanged.
  Test: `jumping_from_a_rising_body_leaves_at_jump_speed_over_it` — character standing on a heavy
  body held rising at 2 m/s, jump intent; assert `(v_char − v_ground)·up ≈ JUMP_SPEED ± 0.2 m/s`
  just after the impulse (currently: no jump at all).

## 5. Predicted body mass and jetpack gas go stale whenever a snapshot merely agrees — severity: desync, confidence: medium

- **Where:** `crates/creeer_server/src/predicted.rs:204-211` (`set_gas`/`set_load` only store the
  fields), `:191-198` (prediction steps with `Intent.load = self.load`, while `character::gas`
  derives gas from the *body's current mass*, `character/mass.rs:8-10`);
  `crates/creeer_server/src/predicted/rewind.rs:48-53` (the agree path returns without touching the
  body) — the only place the predicted mass is set to `DRY + gas + load` is `afresh` on a rewind
  (`rewind.rs:138-142`).
- **Failure scenario:** pocket a 5 kg rock while standing still. The server's body mass grows at
  once (equilibrium hip sink 5·9.81/30000 ≈ 1.6 mm, under the 2 mm agreement threshold at
  `predicted/nearby.rs:45`), the snapshot agrees, and no rewind ever applies the new mass on the
  client. Predicted gas is now underestimated by the full 5 kg (the whole tank is 3 kg), so
  `jetpack()` returns `None` (`gas ≤ 0`) and the predicted avatar does not lift off while the
  server's does — a visible correction slide on the next disagreement. Dropping weight mirrors it:
  predicted gas stays too high and the avatar "flies" on an empty tank until a rewind.
- **Fix sketch:** in `set_gas`/`set_load`, when the value changed and a body exists, call
  `solver.set_mass(DRY + gas + load)` on body 0 (`set_mass` only rescales mass/inertia and does not
  reset solver history, `physics/src/structure/mass.rs:14-25`), exactly as `afresh` does.
  Test: `predicted_mass_follows_the_servers_load_without_a_rewind` — reconcile a standing snapshot,
  `set_load(5.0)`, assert `masses()[0] == DRY + gas + 5.0` with no rewind counted, and that a
  thrust step then burns from the server's gas.

## 6. Drawn feet fall through hull logs and solid bodies the simulation stands on — severity: minor (Law 4 visual), confidence: medium

- **Where:** `crates/creeer_client/src/people_ground.rs:221-225` — `PlanetGround::new` collects
  walkable surfaces from the snapshot but explicitly skips `Kind::Body(NetShape::Hull(_))`,
  `Kind::Solid(_)`, `Kind::Segment` and carried loads; `under()` (`:255-286`) then falls back to the
  terrain below.
- **Failure scenario:** stand on a 0.5 m felled trunk (a Hull body) or on a notched solid log. The
  simulation's legs stand on the trunk top (footprint stepping-over only applies up to ~0.3 m over
  the fixed ground, `footprint.rs:54-57`), but the drawn feet are planted on the terrain half a
  metre below — shins through the log, knees folding to reach a floor that "isn't there" for the
  physics body at that height. What you see is not what is simulated (LAWS 4). Box bodies and
  structure members (bridge decks, planks) are collected, which is why only logs/solids show it.
- **Fix sketch:** add a `Walkable::Hull` arm (physics `Shape::ray` against the hull from
  `NetShape::Hull` corners, as `body()` in `predicted/nearby.rs:155-170` already builds them), and
  for `Kind::Solid` use its spec's physics hulls/boxes as walkable surfaces.
  Test: `feet_find_a_hull_log` — `PlanetGround::new` over a connection whose pose set contains a
  hull log; assert `under(log_top + up·0.5, up)` returns a point within 2 cm of the log top with an
  upward normal, not the terrain point below.

## 7. Walk and balance forces act for a few ticks after the feet leave the ground — severity: minor, confidence: medium

- **Where:** `crates/creeer_sim/src/character.rs:206-207` — "standing" is any footprint ray hit with
  `normal·up > 0`, and the ray reaches `LEG_REACH = 1.1` m below the hip (`character.rs:49`,
  `footprint.rs:67,105`) while the legs' unloaded length is `LEG_LENGTH ≈ 0.954` m
  (`character.rs:47`). Between those distances the strut force is zero (one-sided spring past its
  rest length, `world/strut.rs:95-97`), yet the walk stride (up to 420 N), the full 600 N·m balance
  torque (`character.rs:260-306`) and `held` stepping (`:345`) are all applied. Only the jump itself
  is guarded by the legs actually bearing weight (`legs > 0.0`, `:318`). This contradicts the
  module doc: "In the air there is neither [walking force nor balance]" (`character.rs:14-16`).
- **Failure scenario:** jump (or be launched) upward: for the ~0.15 m of rise while the hip is
  between 0.954 m and 1.1 m over the ground — longer when launched fast from a deep crouch, since
  the damping term also zeroes the legs' push while extending — WASD still steers the body and the
  balance torque still rights a tilted body that has already left the ground. Small (a few ticks),
  but it is air control the design says does not exist, and it is also active in the last 0.15 m of
  a fall before the legs can bear anything.
- **Fix sketch:** gate stride/balance/`held` on the legs bearing (`legs > 0` after the
  `rest()`/clamp computation, or `hit.distance ≤ LEG_LENGTH`), while still setting the strut so a
  step-down is caught as the body falls into it.
  Test: `no_walk_force_while_the_legs_bear_nothing` — body tilted and rising at 3 m/s with the
  ground 1.0 m below the hip, walk intent held; assert the character load/torque applied by `steer`
  that tick are zero (no stride force, no balance torque).

## 8. A reaction from someone standing on you is overwritten if they are steered before you — severity: minor, confidence: medium

- **Where:** `crates/creeer_sim/src/character.rs:337-338` — `steer` *assigns* `load[0]`/`torque[0]`
  for its own character; `:346-352` — a character standing on another body *adds* its reaction
  (`+=`) onto that body. Server steering order is sessions in `BTreeMap<ClientId>` order, then
  left players (`crates/creeer_server/src/server.rs:49,145-157`), so the outcome depends on join
  order.
- **Failure scenario:** player B stands on player A's torso and leans. B's balance torque is carried
  to A as a reaction torque (`feet::carried`, `character.rs:306-317`). If B's client id sorts
  before A's, B is steered first, the reaction torque is added to A's body — and then A's own
  `steer` overwrites it with A's own torque assignment. B receives the full uprighting torque for
  free and A feels nothing: an angular-momentum leak that appears or vanishes with join order (and
  always vanishes when the person stood on has left, since left players are steered last at
  `server.rs:153-157`). Steered the other way round the reaction survives the step and is released
  correctly.
- **Fix sketch:** stop applying reactions inside `steer` onto bodies that may still be steered this
  tick — collect them and apply after every character has been steered (server tick / predicted
  step), or make `steer` add its own load/torque onto a zeroed base it resets at tick start.
  Test: `standing_on_another_character_pushes_them_whatever_the_order` — sim-level: two stacked
  characters, call `steer` in both orders; assert the lower character's load/torque include the
  reaction in both cases and the torque pair about the contact sums to zero.

---

## Checked areas with no finding

- **Stepping/footprint** (`footprint.rs`, `legs.rs`): spanned-gap and stepped-over selection, the
  `near()` early-out and the capped step-up force were traced against `footprint_tests.rs`; the one
  known failure here (30 cm log climbed at 0.23 m/s vs the 0.15 m/s gate) is already recorded as
  broken/ignored and excluded above.
- **Feet on bodies** (`feet.rs`): friction-cone sliding, the walk damper's uphill/downhill limits
  and the patch-carried balance torque check out against `feet_tests.rs`, including the
  structure-node shape selection (`:61-70`).
- **Sleep/parking of characters:** idle sleep, wake-on-walk and wake-on-support-motion behave as
  documented; `people.rs` rise/respawn bookkeeping (still/dead counters, hurt rescaling in
  `healed()`) is consistent apart from finding 2's placement.
- **Look/turn:** camera yaw/pitch (`fly_camera.rs:86-90`, `render/camera.rs:39-63`) and the walk
  heading built from it (`planet_view.rs:242-250`) are consistent; the drawn-body facing springs
  (`animate/facing.rs:75-166`) are correctly critically damped, including the exact 180° tie-break.
  The body's simulated orientation never yawing toward the walk/look direction is the already-known
  limitation listed in future-improvements, excluded above.
- **Prediction agreement/nearby selection** (`predicted/nearby.rs`): thresholds, template cloning
  and stale-body handling are deterministic; the only mass-related hole found is finding 5.
- **Save/restore of people** (`people.rs:272-309`, `save/people.rs`): health, parts, still and
  dead counters round-trip (covered by `people_tests.rs:114-139`); `hurt` being reset to torso-only
  on load is documented known behaviour (excluded above).

---

## Verification

Independent re-trace of every finding (callers, upstream guards, existing tests) by reading code
only — nothing compiled, per brief. `KNOWN` below means already in tracked `docs/audits/*`,
`docs/future-improvements.md` or `LAWS.md` before this hunt batch; same-batch duplicates are noted
in the reason but not demoted for that alone.

| Finding | Verdict | Reason (file:line) |
|---|---|---|
| 1. Avatars spared from air/sea | CONFIRMED | `world.rs:242` spares every avatar (`predicted/rewind.rs:128` likewise); `surroundings.rs:85-87` (`meet`) and `:115` (`renew`) then create no `Floater` at all, leaving only the 80 N stroke (`character/swim.rs:19-21`) against ~1030 N weight; the passing sea test bypasses `ServerWorld` (`character/swim_tests.rs:26,48`). Contradicts the decision in `docs/adr/0023-character.md:27` — not KNOWN (no such entry remains in `docs/future-improvements.md`). Caveat: loaded/unparked avatars lose the spare (`world/persist.rs:34`, `world/regions.rs:75-81`, cf. saving.md §2), so after a load the server alone floats — the normal fresh-spawn path is the confirmed one. |
| 2. Rise on terrain, not support | CONFIRMED | `world/people.rs:239` falls back to `ground_under` (`world/spawn.rs:43-54`), a terrain-SDF march that knows nothing of bodies; the new box (`world/people.rs:241`) is placed feet-at-terrain even when the pelvis lies on a deck ~1.8–2 m over that terrain (bridge gully `world/site.rs:33`, deck level `people_ground_tests.rs:74`), where its top (feet + 0.05 + 1.85 m) stays below the deck and the downward hip ray (`character/footprint.rs:67`) cannot find it. Existing rise test is flat ground only (`world/people_tests.rs:86-87`). |
| 3. Ragdoll handover momentum | CONFIRMED | Centres are put on the body's COM (`character/ragdoll.rs:190-193`), then moved non-uniformly by the ground lift (`:197-208`) and `clear_of_bodies` (`:209`); spin is then solved about the original centre from the lifted positions (`:212-218`) and velocities set from it (`:224`), giving Δp = spin × M·δ and ΔL = M·δ × v for post-lift COM offset δ. The exact test is in empty air with both lifts no-ops (`character/ragdoll_tests.rs:54-79`); the crate-overlap case (`:143-169`) asserts no momentum. The leg fold is before the re-centring, so it does not count. |
| 4. Jump judged on absolute velocity | CONFIRMED | `character/legs.rs:67` judges "landed" on `(v − ground_v)·up`, but the gate and impulse at `:68-69` use absolute `v·up`, unlike the walk's relative velocity (`character.rs:265`); rising ground at 2 m/s therefore blocks the jump and at 1 m/s leaves only 1.8 m/s over it. Moving ground ("a raft, a crate, a lift") is an anticipated case (`character.rs:208`), and `JUMP_SPEED` is documented as a leaving/separation speed (`character.rs:75-76`). |
| 5. Predicted mass/gas stale on agree | CONFIRMED | `predicted.rs:204-211` only stores gas/load; the agree fast path returns at `predicted/rewind.rs:48-53` and mass is set only in `afresh` (`:138-142`), while the step derives gas from body mass (`character/mass.rs:8-10`, `character/jetpack.rs:20-22`) — a pocketed load makes derived gas ≤ 0 so the prediction does not thrust while the server (mass updated at `world/items.rs:151`) does. Same mechanism as same-batch `network.md` §5. |
| 6. Drawn feet skip Hull/Solid | KNOWN | The Solid half is already tracked at `docs/audits/review-7571bdc-a5c339e.md:706-708` (same `people_ground.rs:221-225` skip; Hull is the same match arm). Note the hunter's stated standing symptom does not occur: the animator rejects ground >0.3 m below the foot spot (`animate/stand.rs:34,140-146`) and stands the feet at body height. The residual real symptom from the same skip is walking on a >0.3 m hull/solid being judged airborne (`animate/stand.rs:169-179`). |
| 7. Walk/balance after feet leave ground | CONFIRMED (narrowed) | Balance and held stepping are applied whenever the footprint ray hits within `LEG_REACH` (`character.rs:260-306,345`, `character/footprint.rs:67`), and on fixed ground `feet::carried` returns the torque whole regardless of pressing (`character/feet.rs:52-54`) — a few ticks of air balance after toe-off, against `character.rs:14-16`. The walk-force half is overbroad: on flat ground the friction cone zeroes the stride when the legs bear nothing (`character.rs:274-280`), on a body the walk cap is ∝ legs (`character/feet.rs:189-195`) and carried torque is zero at zero pressing (`:72-74`); during a fast fall the damper term also makes the push positive before `LEG_LENGTH` (`character/legs.rs:95`). |
| 8. Reaction overwritten by steer order | CONFIRMED | `character::steer` assigns its own load/torque (`character.rs:337-338`) and only then adds (`+=`) a reaction onto the body stood on (`:346-352`); server steering is sessions in `BTreeMap<ClientId>` order, then left players (`server.rs:145-158`), so a player steered before the one stood on has their reaction torque overwritten (and subtracted again by `release`, `character/feet.rs:122-123`). Reachable when one player stands on another (contact bodies, carried torque `character/feet.rs:87-89`); no stacked-character test exists. |

### CONFIRMED findings, ranked by what a player notices first

1. **1 — cannot swim or float.** Every ocean entry on a normal spawn: the player sinks to the
   seabed and can only walk the bottom; "swim up" gives at most 80 N.
2. **2 — getting up under the deck.** Knocked down on the bridge deck (or any platform with air
   beneath), the character teleports down to the terrain under the bridge instead of standing
   where it lies.
3. **5 — jetpack desync after pocketing/dropping weight.** Pocket a rock, then thrust: the
   predicted avatar stays put (derived gas ≤ 0), then slides to the server's position on the
   next correction.
4. **4 — no (or weak) jump from rising ground.** On a rising lift/platform the jump simply does
   not fire at ≥1.4 m/s rise, or leaves well short of jump speed over the surface.
5. **3 — momentum invented in messy falls.** Falls into the ground or the striking body get a
   percent-to-tens-of-percent momentum/angular-momentum kick at handover; subtle, but exactly
   in the falls where conservation is the claim.
6. **7 — a few ticks of air balance.** After a jump the balance torque (and held stepping)
   still act until the hip ray passes `LEG_REACH`; small, and the walk force is mostly cone- or
   cap-killed as noted above.
7. **8 — standing on a player pushes them only sometimes.** Whether the lower player feels the
   reaction torque depends on steering (join) order, and vanishes when they have left.

Not ranked (not CONFIRMED as written): finding 6 is KNOWN (tracked review audit, Solid half) and
its standing symptom is filtered by the animator; the same skip's walking symptom — airborne pose
while walking on a >0.3 m hull/solid log — is real but is a different failure from the one stated.
