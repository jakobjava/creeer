# ADR-0055 (addendum to ADR-0036): One steered-carry law, stepped on the client against the prediction world

- **Status:** Implemented 2026-12-10 (W3-13, ARCHITECTURE.md §5 row `hand-feel`; number assigned by the lead at merge).
- **Context:** The server's steered hands follow one contact-compliant plan (`hands_plan::directly`:
  god-object tether, support blocking, smoothed weight transfer, torque-limited turn). The client drew
  its own load by a copy of only the speed/turn caps (`steered.rs`: `stepped`, `turn_alpha`), so a load
  aimed into posts or the ground was drawn through them for a round trip, then snapped back to where
  the server had stopped it (audit F3; the user's top complaint: how picking up and holding looks).
  The display tether (`free_step`) limited the penetration after the shown law had passed the surface,
  but the first round trip still drew the load inside whatever stopped it.
- **Builds on:** ADR-0036 (one grip carry; the steered plan and its constants already shared through
  `creeer_sim::carry`), ADR-0025 (client prediction and rewind/replay), ADR-0050 (snapshot
  interpolation the drawn pose is measured against), ARCHITECTURE.md §2 "One carry".
- **Evidence:** `crates/creeer_sim/src/carry/directly.rs` (the law),
  `crates/creeer_server/src/world/hands_plan.rs` (server adapter),
  `crates/creeer_server/src/client/steered{,_probe,_drawn}.rs` (client stepping),
  `crates/creeer_server/src/predicted.rs` (`touching_at`, `avatar_state`),
  tests in `crates/creeer_server/src/server/steered_tests.rs` and `carry/directly.rs`.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Zilles & Salisbury (1995), the god-object / haptic proxy | Keeps the hand's intent (where the operator means the tool to be) apart from the constrained proxy (where the contact lets it be), the difference absorbed by the tether/spring between them; the proxy is what is displayed and felt. | **Taken twice over.** The server already took it for the plan (`directly` tethers the plan to the held point). The client now takes it for the drawing: it steps the same law (intent → blocked plan) and clamps the drawn proxy out of overlaps the prediction world reports — including sideways movable blockers, where on the server the physics body stops and the tether stops the plan. |
| Source engine gravity gun (public SDK behaviour) | The held object is simulated, so contact with the world (resting on a ledge) is visible at once: the object, not a keyframe, answers the aim. | **Adapted.** The client's load has no physics body (it is not predicted; `replicate` marks held bodies unpredictable), so instead of simulating it the client simulates its *plan* with the server's law, against the touches its prediction world can report. The drawn result is the same to millimetres (measured below). |
| Unreal resimulation bubble / Chaos prediction (already `predicted/nearby.rs`) | Rewinds and replays the inputs a snapshot has not yet applied, exactly, on corrected state. | **Taken for the avatar and nearby bodies; extended to the plan.** The steered follows are replayed the same way (`steered_start`), now through the shared law instead of a copy of its caps. |
| `docs/audits/g3-interaction-audit.md` F3/P3 (2026-12-10) | Names the divergence (client law ignores supports/tether/weight share; `turn_alpha` guesses hull inertia as 0.4·m·r²) and prescribes running the same `directly` stepping in `steered_input` fed by the prediction world's supports, with the shape's real tensor. | **Implemented, with one correction:** `World::supports` needs the load in the prediction world, and a held load never is (held bodies replicate `predicted: false`). The client therefore asks the prediction world what the load's replicated shapes *touch* at the planned pose (`touching_at`, the same narrow-phase queries `World::touching` uses for set-back states) — the same support set, geometrically, one tick of snapshots later in spirit. |

## Decision

1. **One steered step, in `creeer_sim`.** `hands_plan::directly` moves to
   `creeer_sim::carry::directly` as a pure step on plain data (`SteeredPlan { at, turn,
   rest_share }`, `SupportHit { normal, force, fixed, gap }`, explicit `dt`), with
   `steered_torque`/`steered_alpha` and the wrist torque (`WRIST`, 11.0 N·m: radial
   deviation 11.0, flexion 12.2, Delp et al.) beside the other carry constants. The server
   keeps only the adapter between its `Carry`/`Plan`/physics supports and the shared step;
   its numerics are unchanged (the move is verbatim; free-space steered measurements are
   bit-identical to the base commit).
2. **The client steps the same law against its prediction world.** Each input, `steered`
   steps `directly` from the newest follow toward the hold, fed with
   `Predicted::touching_at` at the load (ground, fixed shapes/trunks, predicted bodies;
   the avatar itself skipped, as the hands pass the load by the body on the server) and the
   avatar's predicted `(centre, velocity, up)`. Supports carry contact existence as force
   past the law's threshold (the client knows contact, not its size; the law blocks only
   movement aimed into the touch, which is what the server's measured force would block).
3. **The tensor is the replicated shape's.** `turn_alpha` is deleted. The turn limit comes
   from the shape the server replicated: a body's physics-shape inertia (box/sphere exact,
   hull from its corners), a solid's cell-integrated `mass_properties` tensor. Tree parts
   replicate no mass, so they (and unknown kinds) keep the old flat 60 rad/s² limit — see
   Limits.
4. **The drawn proxy is clamped out of the prediction world.** The client has no physics
   body for the load, so sideways against a movable thing the shared law (correctly, as on
   the server) does not block — there the physics body and tether do the stopping. The
   client equivalent: on the drawn pose, push the proxy out
   of the deepest reported overlap (≤4 re-asks). This also removes the grip-lag overshoot
   the delta drawing (`server pose + law travel`) would otherwise carry past a surface.
   The clamp is at the drawn pose only (not in the input step): the law's own blocking
   handles fixed/downward supports from the held pose, and one clamp site covers the rest.
5. **The legs brace for the push** (review blocker 4, found by the post test): a sustained
   grip pull reacted on the still avatar and the walk damper crept her backwards 122 mm,
   carrying the avatar-relative aim with her, so a plank aimed into a post stopped 62 mm
   short of the face however long it was held. `character::Intent::brace` now carries the
   previous tick's grip pull into the legs' load (postural anticipation: the reaction is
   known before it comes), and the carried box rests against the post face (touch gap
   0.05 mm measured). Prediction passes no brace (no grip is simulated there, so no
   reaction to brace against, and the braced server avatar matches the predicted one).
6. **Dead wrappers deleted:** `aimed_step`/`AIMED_TURN` and the zero-caller
   `steered_move_step`/`steered_turn_step` in `sim::carry` go with the copy they belonged to.

## Measured and rejected

| Experiment | Measured | Verdict |
|---|---|---|
| `World::supports(load)` on the prediction world (audit F3 as written) | Unavailable: held bodies replicate `predicted: false`, so the load is never in the prediction world to have supports. | Rejected as stated; `touching_at` (geometric touches of the replicated shapes at the planned pose) gives the same set. |
| Law-only client stepping (supports from touches at the held pose, no proxy clamp), post test | Ground: stopped (0.1 mm). Sideways fixed post: stopped once touching, but approach overshoot up to one tick's travel (~35 mm at 2 m/s) persisted, because the plan only blocks *further* entry from a held point already inside. | Kept for fixed/downward supports (it is the server's law, incl. weight share); the proxy clamp covers the approach overshoot and movable sideways blockers. |
| Margin-only early blocking (touch margin ≈ one tick's travel, ~40–90 mm) | Would stop the plan up to 9 cm short of a surface it is being placed on gently — a visible float. | Rejected; exact geometric clamp instead. |
| Stepping the load as a physics body in the prediction world (grip spring and all) | Would duplicate `hands.rs`' grip solving client-side and disturb nearby-body prediction/replay accounting (held bodies are deliberately excluded there). | Rejected; the plan step + proxy clamp reproduces the drawn pose to ≤10 mm worst transient, 0.0 mm at rest. |

## Validation

Play tests over the slow, lossy link (100 ms each way, 30 ms jitter, 5 % loss), release:

- Free move (regression guard, unchanged): drawn moving 34.7 mm in the first frame,
  there in 150 ms, correction 0.00 mm at 2.5 s — identical to the base commit.
- Pushed 150 mm into the ground: drawn **0.1 mm** in it at most (was 142 mm for a round
  trip, then held by the display tether); over 1 cm inside for 17 ms of the first frame
  only; server's box 0.5 mm above the ground.
- Aimed 60 mm past touching a fixed post (fixed avatar-relative aim, still avatar):
  drawn clear in the first frame (−33 mm), **at most 10.5 mm** into it during the
  approach, no frame moved more than 24.9 mm (no snap-back); at rest the server's own
  touch gap at the post is 0.05 mm — resting against the face — and correction 0.00 mm.
- Unit tests of the shared law: braking-profile step within the tether, fixed-wall stop
  with velocity into the wall removed, weight ramp 0 → 0.35 pressing down and → 0 on
  lift-off, turn tethered to the held turn.

## Cost

`cargo xtask loc`: vs the pre-branch base 483a213, 212,301 → 213,359 (+1,058 incl. g3's own
wave-3 merges since); vs the g3 tip this branch merged, +529 lines of which ~190 are the
new tests (production ≈ +340). The audit's −100 estimate assumed the client could call the
prediction world's existing `supports`; it cannot (the load is never in that world), so the
touch query (now the shared `World::touching_at`), the shape probe and the proxy clamp are
new production code the estimate did not price, against the server/client law copies and
the display tether deleted. Below-base was tried first (one touch path, probe cached per
kind, clamps and tether deleted in the review round: −250 lines) and is still not met:
the shared law itself (~200 production lines) moved from server to sim, and the prediction
query is the price of drawing stops instead of snap-backs. Stated plainly rather than met
by deleting the row's tests or the structure transient guard's replacement. No new per-tick physics stepping: while holding something, each input makes one
bounded narrow-phase touch query (ground + statics + ≤12 predicted bodies, shapes already
replicated and cached per kind — no spec decode per tick), the drawn frame makes one more
for the proxy clamp (re-asked only while actually overlapping, ≤3 extra), and the sub-tick
live-hold step one more if drawing between ticks.

## Limits

- **Structures and other players are not in the prediction world** (`predicted/nearby.rs`
  excludes structures and bodies resting on them). A load pressed onto a built deck or
  another player's body has no prediction-world shape at all, so the drawn load can ride
  inside it for the first round trip as it did before this row (the display tether that
  used to catch that case was deleted in the review round as a second drawn path). Putting structures in the prediction
  world is its own work (see `docs/future-improvements.md`, "The drawn load predicted with
  the server's own law").
- **Tree parts carry no replicated mass**, so their turn limit stays the flat fallback
  rather than a tensor-derived one; their probe shape (the stem hull) still gives touches.
- **Prediction touches carry no measured force.** A brush against a movable body reads the
  same as a press; the law's own filters (supporting-up / fixed-side, aim-into only) keep
  the difference to the proxy clamp, which only ever prevents overlap, never adds travel.
- The deck build play-test still fails exactly as on the base commit (drawn part 0.37 m
  from the aim across the stringers, bit-identical): its blockers are structures (absent
  above) and its lead is continuous-steering travel-to-come on the builder path, which
  belongs to the joining/building work (W3-14), not this row.
