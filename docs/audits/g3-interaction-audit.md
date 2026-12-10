# G3 interaction audit: why aiming, swinging, carrying and felling feel "yanky"

Date: 2026-12-10 (branch `agent/jank-audit`, base `7571bdc`). Scope per the brief: everything
between the player's input and what they see — aim, swing, strike, pick up, carry, hold, drop,
throw, chop trees, work wood/stone. This is an audit with three tiny fixes applied (marked FIXED);
everything larger is a proposal. No physics was loosened anywhere.

## How to read this

Findings are ranked by (how often a player hits it) x (how wrong it feels), not by code drama.
Each has: what the player experiences, the root cause with `file:line`, the evidence, how severe
it is, and the physically correct fix (one generic system, Principle 14 in `plan.md` / ADR-0046 —
no snapping, ghosts, assists or magic thresholds; behaviour must emerge from the physics).

Measured numbers in this audit come from: the deterministic constants in code, read with a tick
budget worked out below; `cargo test -p creeer_sim --release
the_packs_tools_strike_hard_and_take_their_time -- --nocapture` (swing table); a temporary timing
test for `solid_ray` (runs recorded below, then replaced by a functional test); and
`--play-bench fell/knap --seconds 6` on this machine *while other agents were building on it in
parallel*, so wall-clock frame numbers that day are load-contaminated and are used only
qualitatively (the GPU-pass totals, ~7.2–7.4 ms p50 "all", are the cleaner signal). Interactive
play was not possible for the auditor; everything below is code-path + headless evidence.

## The latency budget, worked out (the single biggest cause of "yanky")

One click of the strike button travels:

| Stage | Cost | Source |
|---|---|---|
| Client sends the command (next session tick flush) | 0–1 tick (0–17 ms) | `crates/creeer_client/src/planet_net.rs:127` `PlanetSession::update` flushes per tick; the click queues a reliable message (`crates/creeer_server/src/client.rs:343`) |
| Server receives it (next server tick boundary) | 0–1 tick | `crates/creeer_server/src/server.rs` `tick()` drains memory/UDP links once per tick |
| Swing start clamped to at most `MOST_BUFFER` ticks ahead | 0–6 ticks (0–100 ms) | `crates/creeer_server/src/world/strikes.rs:104`, `crates/creeer_net/src/predict.rs:29` |
| **Time to blow** | **60 ticks (1.000 s), every tool** | `crates/creeer_sim/src/strike.rs:30` `TO_BLOW = 0.5 * CYCLE` |
| Result snapshot round (`SEND_EVERY`) | 0–2 ticks | `crates/creeer_net/src/channel.rs:22` |
| Interpolation delay before it is drawn | 4 ticks (67 ms) | `crates/creeer_server/src/client.rs:26` `DELAY` |
| **Click → visible cut, worst case (local server)** | **≈73 ticks ≈ 1.22 s** (typical ≈1.13 s) | sum of the above |

The player's *own* arm animation and blow sound start at the click (predicted), so they are not
the slow part — but they are drawn from a *different clock* than the blow (see F1/F2). Over a real
network add round-trip time and the input jitter buffer below. For comparison, held-item steering
(adds `INPUT_EVERY` = 2 ticks before an input is even sent, `predict.rs:21`, plus the server
jitter buffer of 2 ticks growing to 6, `predict.rs:27-29`, plus the avatar's own snapshot round)
carries a 33–200 ms transport lag that prediction has to paper over — see F3 and F8.

## Prior work (what good engines/games do, and what Creëer already takes from it)

| Source | What it does | For Creëer |
|---|---|---|
| Cross & Bower (2006); Muggenthaler et al. (2018); Trinh et al. (2018) — already in `strike.rs` | Swing speed falls as swing-weight^-0.27; a 1 kg rod is swung at 23.9 m/s at its end. Crucially these measure *the downswing itself* (~0.1–0.25 s), not a whole work cycle. | **Taken for spin/energy; missed for timing** (F1). `strike.rs:61` already computes each tool's true downswing time; `TO_BLOW` ignores it. |
| FAO forestry physiology (cited in `strike.rs:11-13`) | 25–35 axe strokes/min sustained chopping = a 2 s *cycle including freeing and resetting the tool*. | Correct for `CYCLE`; using half the cycle as *time to first blow* conflates recovery with preparation (F1). |
| Fiedler, "Fix Your Timestep!" (2004) — already cited in `predicted.rs:44` | Fixed-tick simulation with render interpolation between the last two states. | **Taken** (`Predicted::pose_with` lerps between ticks). The remaining judder is network-side (F8), not timestep-side. |
| Valve Source engine lag compensation & interpolation (Developer Community, "Lag compensation"; `cl_interp` ≈100 ms default) | The server rewinds bodies to the tick the shooter saw; other players are drawn ~100 ms in the past and extrapolated only briefly. Rewind is *exact* (stored positions), hits are judged as seen. | **Mostly taken** (`world/history.rs`, `reach.rs` judged-as-seen). The misses come from the places that do *not* rewind (the blow's reach re-check, F2) and from aim paths that never rewind at all (F4). |
| Zilles & Salisbury (1995), the god-object / haptic proxy — already cited in `steered.rs:14` | Keep the hand's intent ("where I mean it") strictly apart from the constrained proxy ("where the world lets it be"); display the proxy, and let the tether absorb the difference. | **Taken on the server** (`hands_plan::directly` tethers the plan to the held point). **Not taken on the client**, which draws the intent (F3). |
| Unity Netcode for Entities ghost spawning/despawning — already cited in `client/held.rs:14-17` | A despawn/spawn is applied when the interpolation tick reaches the tick it happened at, so old and new never both vanish for a frame. | **Taken** (`held.rs` round-gating). Felling still pops for a different reason: the *geometry* changes kind, not the timing (F9). |
| Analytic two-bone IK with a pole vector (standard game practice; e.g. the arm staging in `animate/arms.rs`) | The elbow is placed by the law of cosines each frame; the hand target is the constraint. If the target moves faster than the arm can reach, the hand *should* lag visibly or the body should stoop/turn. | Creëer does this (`animate/holding.rs` reach/stoop). The yank is upstream: the hand target itself is drawn from a law the server does not follow (F3). |
| Half-Life 2 gravity gun / Source manipulator (public SDK behaviour) | The held object is on a stiff critically-damped spring to the aim point, force-capped; contact with the world (resting on a ledge) is visible at once because the *object* is simulated, not keyframed to the aim. | Same family as Creëer's grip spring (`hands.rs`, 8 Hz). The difference is Creëer *also* draws a predicted copy of the object by replaying the hand law — and that copy ignores contacts (F3). |

## Findings, ranked

### F1 — Every blow lands exactly 1.000 s after the click, whatever the tool (Severity: high | Confidence: certain)

*Experience.* Click. The arm rises slowly for most of a second. Then, suddenly, the cut appears.
For a bow saw (downswing 0.098 s, raise 0.90 s) the wait is ten times the swing itself. Players
read this as input lag, because that is what it mostly is: the measured working cycle was used as
a *reaction time*.

*Root cause.* `crates/creeer_sim/src/strike.rs:27-30`: `CYCLE = 2.0` s (30 strokes/min, a
*sustained rhythm* — raise, strike, free, reset) and `TO_BLOW = 0.5 * CYCLE`, with the honest
comment "not measured: the rest frees the tool and sets it again". The per-tool raise is then
defined as whatever fills the gap (`strike.rs:67`, `raise = TO_BLOW - strike`), so the animation
(`crates/creeer_client/src/held.rs:61-73`) spends 75–90% of the wait in a smoothstep raise
(`crates/creeer_client/src/animate/upper.rs:199-209`).

*Evidence.* The shipped tools, measured by the existing test:

```
pickaxe: 17.5 rad/s, 15.9 m/s, 338 J, raised 0.76 s, struck 0.240 s
shovel:  17.1 rad/s, 25.3 m/s, 352 J, raised 0.75 s, struck 0.245 s
axe:     21.3 rad/s, 17.3 m/s, 241 J, raised 0.80 s, struck 0.197 s
bow_saw: 42.7 rad/s, 26.3 m/s,  74 J, raised 0.90 s, struck 0.098 s
```

(raise + strike = 1.000 s for all four — asserted in `strike_tests.rs`.) The downswing is the
measured physics (Cross & Bower); the raise is not measured anywhere.

*Fix (proposal P1).* Derive the raise from the same physics as the strike: a person raises the
tool through the overhead arc against gravity with the torque their shoulders/elbow can exert
(the same strength numbers `carry::STRENGTH` already uses), giving a tool-dependent raise of a
few hundred ms, and set `TO_BLOW = raise + strike` per tool instead of half a fixed cycle. Keep
`CYCLE` (the sustainable rhythm, which gates repeated blows) exactly as driven by the *recovery*:
freeing and resetting, measured or derived the same way. This is generic — every tool, made or
catalogue, gets its timing from its mass distribution — and it keeps the blow a real collision at
the end of a real swing. It changes `TO_BLOW` everywhere (server due-tick, client animation,
blow sound), so it wants its own ADR addendum with the raise derivation and a measured-and-
rejected row for the fixed 1.0 s. Estimated effort: a day, mostly tests.

### F2 — Misses and refusals are silent, and the prompt promises a strike the server then refuses (Severity: high | Confidence: certain)

*Experience.* Click. The arm swings, the sound plays — and nothing happens to the tree. Or:
click-click-click during a swing and nothing at all seems to happen. Or the crosshair says
"Strike" and the blow never lands because the server finds the point 6 cm off the surface it was
drawn on.

*Root cause.* Four independent silent paths:

1. **The blow re-checks reach 1 s later and gives up quietly.** `world/strikes.rs:207`:
   `if !within(centre, up, at) { return None }` — after a second of wind-up the player may have
   walked a step; the blow whiffs with no note, no sound distinction, no prompt change.
   `contact_standing_tree` does the same (`world/contact_work.rs:80-82`).
2. **Busy swings are refused by a string the player never hears as a reason.**
   `world/strikes.rs:108` returns `"still swinging"`; it becomes a `Refusal`, shown only as a
   transient HUD note (`client/receive.rs:67`) if it happens to be the latest refusal.
3. **The initiation reach tolerance is invisible.** The server accepts a point within `ON = 0.05` m
   of the surface as seen (`world/reach.rs:15`), judged against its tick-interpolated history;
   the client prompt only knows `in_reach` from its own sphere test
   (`crates/creeer_client/src/planet_aim.rs:112`). A target drawn on a quantised, interpolated
   surface can prompt "Strike" and be refused as "not on the body as it was"
   (`reach.rs:147`) — again only a transient refusal string.
4. **A click that does nothing at all.** `crates/creeer_client/src/planet_view.rs:338-344`:
   when the target filter drops a click (not armed, out of reach), `use_tool` falls into
   `None => {}`. No prompt change, no sound, nothing.

*Evidence.* Code paths above; the refusal strings exist but no code path turns a *missed blow*
into feedback (a whiff sound, a "too far" state, a changed prompt). The sound that does play at
blow time is keyed to the *current crosshair*, not to the outcome (F7).

*Fix (proposal P2).* Feedback must be a physical side effect, not a UI invention: (a) a blow that
lands on nothing is a swing through air — play the whoosh the swing already implies, and let the
prompts show "too far" the moment `reached` would fail (the client has everything needed: it
already computes `from_hands`); (b) a refused swing start should put the prompt into the busy
state for the remainder of the cycle ("raising… / recovering…", the two phases the animation
already draws) instead of a vanishing refusal line; (c) `use_tool`'s dead click should leave the
prompt's state text standing ("too far", "nothing in hand to strike with") rather than eating the
click. Effectively: make the *state machine the server already runs* visible on the client. No
new mechanics; effort ~½ day, mostly `prompts.rs`/`hud_seen.rs` plus wiring the refusal/miss
into `Connection` state.

### F3 — The carried thing the player sees is drawn by a law that ignores the world (Severity: high | Confidence: certain)

*Experience.* Lowering a beam onto posts or the ground: the beam you see slides *into* the posts
and keeps going where you aim it; then, a beat later, it is suddenly resting where the server has
it. Nailing where you see the beam misses the beam the server has. It feels like the held thing
is a ghost that snaps.

*Root cause.* The client replays the hand's movement law to draw its own load a round trip
early (`crates/creeer_server/src/client/steered.rs:58-84` `stepped`): translation at the speed
cap, turn at the torque cap — nothing else. The server's actual law for the same hold
(`world/hands_plan.rs:44-172` `directly`) additionally: tethers the plan to within
`DIRECT_LEAD = 0.08` m (heavy) / 0.20 m (light) of the physically held point; *blocks* the plan
against downward supports and fixed walls using `World::supports` (lines 85–135); ramps the
weight-transfer share `rest_share` so a resting part's weight is carried by the support, not the
spring; and cancels the grip's velocity into blocked normals. The client copy has none of
these, so while you press a part onto a surface the drawn part penetrates by exactly how far
past the surface you are aiming — commonly 10–30 cm when looking down to place. `steered_drawn`
(`steered.rs:244-262`) then adds `newest - shown` onto the interpolated server pose with no
smoothing, so the correction arrives as a snap, not a slide.

*Evidence.* The base commit's own builder play-test fails on exactly this:
`the_deck_is_built_by_hand_at_the_site` panics with the held part drawn
`(0.207, 0.248, −0.180)` m from where the script aimed it across the stringers — **0.37 m** —
and the eye ray to that drawn part never meets the part the server has. (This test fails
identically on the base commit; verified before any change in this branch, and listed under
"pre-existing failures" below.) The code comment in `hands.rs:247-253` records the same symptom
from play ("a beam resting on two posts lay a few centimetres from where it was aimed, and
held at the plan while nailed, it was lifted 4 cm off them and the nail found nothing") — that
one was fixed server-side; the client-drawn copy was not.

*Fix (proposal P3).* Draw the proxy, not the intent (Zilles & Salisbury): the client prediction
must include the same contact response the server applies. It does not need a second physics
world — the predicted avatar already steps nearby bodies (`predicted/nearby.rs`), and
`World::supports` on the client prediction world gives the same support set the server sees
(one tick of snapshots later). Concretely: run the *same* `directly` stepping (shared code, one
law — Principle 14) in `steered_input`, fed with the prediction world's supports for the load,
and clamp the drawn offset with the same smoothing the avatar correction uses
(`predict::Smoothing`, 0.1 s slide). When the server's pose then arrives it agrees with the
drawn one to millimetres and there is nothing to snap. Effort ~1–2 days; it also retires the
hand-rolled `turn_alpha` estimate in `steered.rs:86-114` (which guesses inertia as
`0.4·m·r²` for hulls/spheres instead of using the shape's real tensor the server uses).

### F4 — What the chalk preview shows is not what the server computes (Severity: high-medium | Confidence: certain)

*Experience.* The white chalk line says "Cleave along grain"; the server notches. Or the chalk
line sits on the bark 5 cm to the left of where the notch actually appears. The one piece of
feedback designed to make contact predictable is itself mispredicting.

*Root cause.* Preview and server run the same `plan_cut` but with different inputs, in four
places:

1. **Different ray.** Preview raycasts from the *camera*
   (`crates/creeer_client/src/solid_preview.rs:71,147`). The server raycasts a body from the
   struck point backwards along the *impulse direction* derived from the striker's shoulders
   (`world/contact_work.rs:218-220`, trying 0.45 m then 0.8 m offsets), and a standing tree
   from the axis outward along the striker's azimuth (`contact_work.rs:87-100`: direction from
   the avatar's *centre* to the stem axis, `z` long since fixed by the client). The camera in
   third person sits ~2.5 m behind the avatar; in first person it is smoothed (`planet_camera`)
   and offset from the shoulders. Different origin ⇒ different hit point, normal, and therefore
   different plan (peel vs notch is decided by `|aim·normal| < 0.42`,
   `crates/creeer_sim/src/solid/work.rs:264`).
2. **Different energy.** Preview plans with the swing's whole kinetic energy
   (`solid_preview.rs:202`, `energy: sw.energy`; hands path line 216). The server plans a body
   strike with the *collision* energy `0.5 · reduced · v²` (`world/strikes.rs:237-239`).
   For the axe (241 J) that is 89 J on a 1 kg body, 169 J on 5 kg, 198 J on 15 kg — the preview
   overstates the work by 1.2–2.7×, and notch depth goes as `sqrt(E)`
   (`solid/work.rs:300`, clamped 0.018–0.14 m), saw reach as `sqrt(E)`, cleave reach linearly.
   (For a rooted tree the server uses `swing.energy` too, `contact_work.rs:83` — trees agree,
   free bodies do not.) Measured by the new test
   `a_blow_on_a_free_body_spends_less_than_the_whole_swing`.
3. **A pretend solid.** For a standing tree with no prior cut, the preview invents a straight
   two-ring stem of the radius at the aim height (`solid_preview.rs:47-67`); for a felled log
   or box it invents a fresh straight stem/box from the replicated kind, ignoring every cut
   already in it (lines 98–140). The rendered trunk is bowed and fluted (F9), so the chalk can
   float off the wood or bury in it.
4. **A different blade angle.** Preview edge = horizontal across the camera ray's normal
   (lines 72–73); server edge = across the striker azimuth (contact_work lines 91–92). In third
   person these differ by the camera-to-avatar angle, which is exactly the angle that decides
   cleave (`edge·grain > 0.72`, `solid/work.rs:219`) vs notch.

*Fix (proposal P4).* One plan, computed once, from one set of inputs: the client should send the
swing with the *aim it used for the preview* (the server already trusts the client's `seen`
tick/point for reach; the missing piece is the aim direction and blade orientation, which are
the player's intent, not its result). The server then plans from that aim at the point as it
has moved with its body — the same lag-compensation shape `reached()` already implements — and
only the *energy* stays server-side, computed from the effective masses it alone knows. The
preview then plans with the collision energy estimated from the replicated mass (the client has
`matter.mass`; the point effective mass needs the shape tensor, which is in the replicated
`Kind` for bodies — for solids it is one `spec()` away). This deletes the camera/eye/shoulder/
centre four-way divergence by construction: there is one aim, sent once, judged as seen.
Effort ~2 days including protocol field + tests on both sides. Until then, at minimum, plan the
preview with collision energy from the replicated mass — a ~10-line change in
`solid_preview.rs::active_work_tool` that removes the biggest systematic error.

### F5 — FIXED (in this branch): a second click restarted the drawn swing the server was refusing

*Experience.* Clicking again mid-swing (the natural thing to do) restarted the arm's raise and
pushed the blow sound out by a fresh cycle — for a blow the server refused as "still swinging".

*Root cause.* `crates/creeer_server/src/client/aim.rs` `command_swing` inserted the new tick
into `swings[avatar]` unconditionally; the server's own word for the player's swing is ignored
on the client (`client/receive.rs:44-48`), so nothing ever corrected it.

*Fix applied.* `command_swing` now only records the swing if the previous one is out of its
cycle (with `MOST_BUFFER` slack for the server's start clamping). Regression test:
`a_click_inside_a_swing_does_not_restart_her_drawn_swing` (`server/reach_tests.rs`), passing.
The server still receives (and refuses) the extra command; the next step (P2) is to show the
busy state instead of sending it at all.

### F6 — Pickup is a round trip away: dead clicks and the double-Take race (Severity: medium | Confidence: certain)

*Experience.* Pick the axe up, immediately click to swing at the tree: nothing. Press Take
twice quickly to pick up and put down: the second press does nothing (or the wrong thing), and
then suddenly you are holding it.

*Root cause.* Everything about "what do my hands hold" is server-told state with no local echo:
`carrying()` reads the avatar's replicated `Kind::Character.carries`
(`crates/creeer_client/src/planet_aim.rs:145-158`); `use_tool`'s `armed` test
(`crates/creeer_client/src/planet_view.rs:331`) is false until the snapshot round trip lands
(~100–200 ms locally: command flush + server tick + `SEND_EVERY` + `DELAY` + the held-until-
drawn gating in `client/held.rs`). `grab_or_drop` (planet_aim.rs:162-195) decides grab-vs-drop
from that same lagged state, so a second Take inside the round trip re-sends a Grab the server
refuses ("hands full") instead of the intended Drop. The tool *appearance* has the same lag
(`Kind::Character.wields` arrives with the snapshot), so for ~150 ms after pressing 1–4 the
player swings an empty hand at a world whose prompts already say "Strike" (prompts read the
*local* `wielding`).

*Fix (proposal P5).* Optimistic hands state, reconciled like the avatar: record the intent at
click time (grabbed id / dropped / wielded index), draw the tool/hands from it, animate the
swing only from it, and clear it when the server's word arrives (adopting the server's if they
differ — they will differ when a grab is refused, which is then visible as the item staying on
the ground, not as a dead click). This is ordinary client prediction applied to inventory
state, the same pattern `Predicted` already uses for the avatar body. Effort ~1 day.

### F7 — The blow sound is played on whatever is under the crosshair 1 s later (Severity: medium | Confidence: certain)

*Experience.* Click on the log, pan away during the raise: you hear a wood-on-wood thunk from
the thing you are now looking at, while the log you struck is silent. Or a whiff (F2) still
thunks on whatever drifted under the crosshair.

*Root cause.* `crates/creeer_client/src/sounds_blows.rs:14-28`: at the `TO_BLOW` crossing it
asks `(h.aimed)()` — a fresh `planet_aim::target` **now** (`crates/creeer_client/src/sounds.rs:133-134`)
— and synthesises the blow for that body/point, with no connection to the aim locked at click
time (`world/strikes.rs` `Aim::Body(id, node, local)` follows the body; the sound follows the
mouse). It also precedes the visible cut by the snapshot delay (the sound is on the predicted
clock, the cut arrives on the drawn clock, ~67–100 ms apart).

*Fix (proposal P6, small).* Capture the aimed target when the swing starts (the frame
`swinging()` transitions `None → Some`) in `Sounds`, and synthesise that blow at `TO_BLOW`;
if the server then reports the blow missed (a `Blow` with no landing — it already reports
blows to the host), suppress/replace with the whoosh. ~20 lines in `sounds.rs` +
`sounds_blows.rs`. The deeper alignment (sound on the drawn clock so it meets the visible cut)
comes free once P1 lands the blow on the predicted clock the sound already uses.

### F8 — Non-predicted bodies judder: fixed 67 ms delay, bursty catch-up, extrapolation freeze (Severity: medium on a dedicated server, low locally | Confidence: high)

*Experience.* Other players, thrown things, falling logs: mostly smooth, then a hitch-step when
traffic bunches, or a held item that freezes for a few frames mid-flight and then jumps.

*Root cause.* Everyone but the local avatar (and the ≤12 nearby predicted bodies) is drawn from
snapshot interpolation at a *fixed* `DELAY = 4` ticks behind the newest snapshot
(`crates/creeer_server/src/client.rs:26`; `crates/creeer_net/src/interp.rs:101-141`). The
playback clock is pulled 10% toward the newest snapshot each update (interp.rs:135), so a
burst of late snapshots makes `drawn_at` accelerate — every interpolated body speeds up together
for a few frames. Past the newest snapshot, `EXTRAPOLATE = 6` ticks
(interp.rs:16,55) runs bodies on at constant velocity/spin and then *holds* them: a body whose
next snapshot is late visibly stops dead for up to a frame-burst, then catches up in one Hermite
span. Two smaller contributors: snapshot quantisation is ~1 mm / ~0.09°
(`crates/creeer_net/src/quant.rs:19-22`) — invisible alone, but it is the grain the Hermite
curve smooths *through*, so slow bodies can buzz by a millimetre-scale step each 33 ms snapshot;
and the server judges reach against *linear* tick interpolation (`world/reach.rs:169-173`)
while the client draws *Hermite* between snapshots (`interp.rs:87-99`) — millimetre-scale
disagreement on accelerating bodies, inside the 5 cm `ON` tolerance today (F2.3), but it is why
that tolerance has to exist at all.

*Fix (proposal P7).* Standard practice, no new physics: make the delay adaptive to measured
snapshot arrival jitter (Source's `cl_interp` does this per-client), and never let
`drawn_at` run past the newest snapshot minus one span — i.e. trade 33 ms of extra delay for
never freezing (extrapolation is the thing that looks broken; delay is not felt on bodies you
don't own). Keep the server judge and the client draw on the same interpolation: judge reach
against the same Hermite the client drew (history already stores per-tick states; the two
surrounding snapshots' velocities are in the snapshot). Effort ~1 day, mostly `interp.rs` +
`reach.rs` tests over a conditions link (the harness in `server/reach_tests.rs` already plays
over 100 ms ± 30 ms jitter, 5% loss).

### F9 — First-hit and felling geometry hand-offs pop (Severity: medium | Confidence: high)

*Experience.* First axe hit on a crooked tree: the trunk visibly straightens/jumps and turns
into a different-looking tube. The moment it goes over: branches jump a few centimetres, the
stump suddenly flares wider, and the crown sinks into the ground nose-first because only the
stem collides.

*Root causes (three hand-offs, three different geometries for one trunk):*

1. **Standing → notched.** Untouched trees are GPU-instanced variant meshes whose spine is
   bowed + gnarled + fluted per *variant* (`crates/creeer_render/src/tree_skeleton.rs:31-48`:
   `bow_amp` from the variant's RNG seed, `wiggle`, root lobes), instanced with only the lean
   rotation shared (`crates/creeer_sim/src/trees/spine.rs:46-54`). The aim test and the server
   both use a *straight* leaned cylinder of radius `r(z)`
   (`crates/creeer_client/src/tree_view.rs:237-262`; `world/contact_work.rs:99-100`), and the
   first hit swaps the draw to straight CPU rods + a straight-ringed solid
   (`tree_view.rs:151-160`, `tree_draw.rs:169-188`). The bow the aim ignores is, from the two
   formulas, 2–7 cm at a typical 0.7 m cut height and 5–19 cm at 2 m (birch/pine/oak;
   spruce 2–5 cm) — comparable to the radius of a small trunk and to the 5 cm reach tolerance.
   ADR-0046's "shared spine, zero pop" holds for the *lean rotation* only; bow, gnarl, flute
   and root flare never entered `spine.rs`'s world model (`world_spine` even uses its own
   third bow formula, spine.rs:68-72, used by nobody on the aim path).
2. **Notched → felled.** Branch bases are placed with `stem_bow(at.key, …)`
   (`crates/creeer_client/src/tree_draw.rs:74`, used in `tree_canopy.rs:32,100`) — keyed by
   standing tree id before the fall (`tree_view.rs` standing draw) and by
   `entity_id << 20` after (`tree_view.rs:206`). Different key, different bow hash, every
   branch base teleports by up to twice the bow at its node. Simultaneously the stump changes
   from the solid's straight rings (no flare, `world/contact_work.rs:335-362`
   `standing_stem_solid`) to `standing_cut_stem`'s flared stump
   (`tree_draw.rs:standing_cut_stem`, flare 1.0–1.45×).
3. **Falling contact.** The felled part collides as its stem hull only
   (`world/felling.rs:347-368` `part_body`: one hull, friction 0.6, restitution 0.1). Branches
   and crown — drawn in full — pass through terrain until the stem (radius ~0.1–0.4 m) rests, so
   the crown buries. There is also no aerodynamic drag on a 15 m crown falling sideways: the
   hinge pendulum accelerates the tip to full `sqrt(2·g·h)` speed, where a real crown's
   branches/leaves shed most of it. (Hinge release itself is physical and fine:
   `world/trees.rs:186-205`, released when the stem leans past the notch opening.)

*Fix (proposal P8).* One spine, used by mesh, aim and solid — finish ADR-0046's intent: bake
the *variant's* spine curve into `creeer_sim::trees::spine` keyed by (species, variant, dbh
band) instead of by tree seed, have the render skeleton consume that same curve (it already
takes a `TreeSpec`; the curve becomes data, not a second RNG), and have `tree_view::aim`, the
preview solid and `standing_stem_solid` all sample it. Branch placement keys off the tree id on
both sides of the fall. For the fall itself: give the part the crown's drag (the aero system
already models panels; a crown is a bluff body with a large drag area — one `Body` aero entry)
and collide the branch stubs near the ground contact (the hull is convex-only by design;
compound hulls per node whorl are the ADR-0046 answer and already exist as `SolidBody` cells).
Effort 2–4 days; the spine unification is the valuable half and is mechanical.

### F10 — FIXED (in this branch): every aim at a solid decoded its whole spec again

*Experience.* Around a log pile after felling, aiming (and therefore the frame) stutters in
proportion to how many solids are in view.

*Root cause.* `crates/creeer_server/src/client/aim_rays.rs` `solid_ray` decoded the replicated
spec and rebuilt the `SolidBody` (replaying every cut) on *every* call, with no cache and no
prefilter — while ordinary shapes next to it are cached in `AimShapes` precisely because "a
felled part's hull took 0.7 ms to build, and every part's was built anew at every aim"
(`crates/creeer_server/src/client/aim.rs:32-35`). The solid path bypassed that cache entirely,
and `aim_skipping` is called several times per frame (camera ray + eye ray in `planet_aim`, the
camera boom, the sounds' aimed closure, the builder).

*Evidence.* Temporary timing test before the fix (243-byte, 6-ring stem spec, this machine):
**0.011 ms/call hit, 0.010 ms/call far miss** (2000 iterations: 21.3 ms / 19.7 ms). At, say, 20
solids in view × 4 aims/frame × 60 fps that is ~0.9 ms/frame of pure re-decode — about 5% of
the frame budget, on top of the aim work the bench already measures (single `target()` p50
0.19 ms in `--play-bench fell`). Larger, heavily cut solids cost proportionally more (decode
replays cuts).

*Fix applied.* `aim_skipping` now caches the decoded body in `AimShapes` keyed by entity and
kept only while its spec bytes are unchanged (exact byte equality, forgotten on despawn like
the shape cache); `solid_ray` split into `solid_body` + `solid_hit`. Test:
`a_decoded_solid_body_hits_where_its_spec_did`. (Note: a distance prefilter was deliberately
*not* added — `reach_of(Kind::Solid)`'s 4.0 m is not a true bounding radius for long limbed
logs, so filtering on it could skip real hits.)

### F11 — Loose things and standing trees bypass the eye-occlusion check (Severity: medium-low | Confidence: certain)

*Experience.* Aim at a tree behind a crate (camera sees over it): the prompt says "Strike", the
click swings — and the server cuts the tree, through the crate. Aim at a stone behind a wall
the same way. The hands reach through solid matter, but only for these two target kinds.

*Root cause.* `crates/creeer_client/src/planet_aim.rs:57-99`: the loose and tree early returns
never run the eye-ray obstruction test that the body/ground path runs at lines 100–106
(`aim_skipping(eye, …)`, replace aimed if something is first within `SAME = 0.05` m).
Server-side, `strike_tree` checks only hands-distance (`world/felling.rs:43-46`) and
`StrikeLoose` only reach — neither checks for a body between eye and point (only terrain,
`world/reach.rs:114`).

*Fix (proposal P9, small).* Run the same eye-ray test for the loose/tree points before
returning them (fall through to the body path when blocked, so the prompt names the blocker),
and mirror it server-side for `StrikeTree`/`StrikeLoose` using the world's shapes along the
eye ray — the server already raycasts the ground there; bodies are the same loop it uses for
`reached`'s `on_body`. ~20 lines client + ~15 server, plus a `Game`-harness test.

### F12 — Held things are speed-capped far below mouse bandwidth (Severity: low-medium, by design | Confidence: certain)

*Experience.* Flick the view 180°: a long beam lags metres behind and swings round after you
stop. Twist a heavy pole with Q: it turns at a stately pace while the mouse has long finished.

*Root cause.* The caps are physical (hands are not mouse cursors) but they are set for *reaching
along a table*, not for carrying while turning: heavy steered translation `FASTEST = 2.0` m/s,
turn `STEERED_TURN = 2.85` rad/s (163°/s) with a torque-limited stopping curve
(`crates/creeer_sim/src/carry.rs:56-63,128`); the grip itself is an 8 Hz critically damped
spring tethered to within 8 cm of the hand (`world/hands.rs:24-26`, `hands_plan.rs:20`). Light
one-handed items already run 5.5 m/s / 16 rad/s / 14 Hz and feel fine — the heavy/light split is
by *mass*, but the turn cap that bites is inertia, which the torque cap already encodes.

*Fix (proposal P10).* Keep the force/torque caps (they are the physics: `STRENGTH`, wrist
torque) and raise the *kinematic* caps to what a person's hands actually do when moving a held
load quickly — peak hand speeds in reaching are 1.5–2 m/s for *placing*, but turning the body
with a carried beam sweeps the beam's far end at body-turn rates the player chooses with the
mouse. The honest formulation is the one already half-present: cap by torque and by the grip
spring's force, and let the plan's speed be whatever those give (the `plan_spare` law,
`carry.rs:155-158`), instead of a separate flat 2.0 m/s. Measure with the bridge bench
(`--play-bench bridge`): time for a 180° view flick vs beam-tip lag, before/after. Effort ~½
day + bench numbers; do not lower the grip stiffness to compensate (that trades lag for
oscillation, the G1.4f failure `hands.rs:11-12` records).

### F13 — The drawn swing does not aim at the target (Severity: low-medium | Confidence: certain)

*Experience.* In first person the axe head passes noticeably *beside/below/above* the chalk
point you clicked, especially aiming high or low or very close/far.

*Root cause.* `crates/creeer_client/src/animate/upper.rs:191-210` `swing` poses the shoulder
150°→30° and elbow on a fixed curve — the target's elevation and distance never enter. The
catalogue tool is drawn from the hand bone (`crates/creeer_client/src/held.rs:37-53`), so the
head follows that fixed arc. The server's blow, meanwhile, is computed along the shoulders→point
plane (`world/strikes.rs:212-219`): the *physics* aims, the *picture* doesn't.

*Fix (proposal P11).* Aim the drawn swing from the same shoulder frame the server uses: pitch
the swing arc by the locked target's elevation at swing start (the target is already locked in
`Aim` server-side; client-side it is the F7 capture). No new animation system — one rotation
composed into the existing pose. Effort ~½ day.

### F14 — The crosshair aim is recomputed from scratch several times a frame (Severity: low | Confidence: high)

*Evidence.* `planet_aim::target` (two full-scene `aim_skipping` passes + loose + tree scans) is
called from the HUD, the sounds' aimed closure, `solid_view::draw_planet` (which *also* calls
`draw_cut_preview` re-raycasting from the camera, F4.1), the camera boom, and on click from
`use_tool`. The bench's single-call aim phase is p50 0.19 ms (`--play-bench fell`, loaded
machine); the frame pays roughly 3–4× that every frame before F10's fix removed the solid
re-decode from each pass.

*Fix (proposal P12).* Compute `Target` once per frame next to the camera update and pass it to
HUD/sounds/preview (they already thread `&Camera` around); keep the on-click recompute (it must
be at the click). Pure plumbing, no behaviour change; saves ~0.5 ms/frame in busy scenes.
Effort ~½ day.

## Fixes applied in this branch

1. **Solid aim cache** (F10): `crates/creeer_server/src/client/aim.rs`,
   `crates/creeer_server/src/client/aim_rays.rs`, test in `client/aim_tests.rs`.
2. **No swing-animation restart on a refused click** (F5): `crates/creeer_server/src/client/aim.rs`
   `command_swing`, test in `crates/creeer_server/src/server/reach_tests.rs`.
3. **Collision-energy evidence test** (F4.2): `crates/creeer_sim/src/strike_tests.rs`
   `a_blow_on_a_free_body_spends_less_than_the_whole_swing` (documentation by test; the fix is P4).

## Proposals, in the order to do them

| # | Proposal | Addresses | Effort |
|---|---|---|---|
| P1 | Per-tool time-to-blow derived from raise physics; `CYCLE` becomes recovery only. ADR addendum + rejected-experiment row for fixed 1.0 s. | F1, part of F7 | ~1 day |
| P2 | Visible swing state machine (busy/miss/too-far) from server outcomes; dead clicks explain themselves. | F2 | ~½ day |
| P3 | Client steered prediction runs the server's `directly` law incl. supports/tether/smoothing; delete `turn_alpha` guess. | F3 | 1–2 days |
| P4 | One aim for preview and server (send aim+blade with the swing; preview plans with collision energy from replicated mass). | F4 | ~2 days (10-line preview-energy stopgap first) |
| P5 | Optimistic hands/inventory state with reconciliation (pickup, wield, drop). | F6 | ~1 day |
| P6 | Blow sound from the locked target at click, suppressed on a server miss. | F7 | ~20 lines |
| P7 | Adaptive interpolation delay; never extrapolate past newest-minus-a-span; judge reach on the drawn Hermite. | F8 | ~1 day |
| P8 | One spine for mesh/aim/solid (variant-keyed), branch-key continuity at felling, crown drag + whorl collision. | F9 | 2–4 days |
| P9 | Eye-occlusion for loose/tree aims, client and server. | F11 | ~½ day |
| P10 | Carry caps from torque/force only (drop flat speed caps); bench the flick lag. | F12 | ~½ day |
| P11 | Drawn swing aimed at the locked target. | F13 | ~½ day |
| P12 | One `Target` per frame, threaded to HUD/sounds/preview. | F14 | ~½ day |

## Pre-existing failures on the base commit (not caused here)

`cargo xtask fast` on the base commit (`7571bdc`, before any change in this branch) already
fails its release-test step with these 16 `creeer_server` tests (160 passed, 16 failed,
45 ignored). They are listed so nobody mistakes them for regressions from the fixes above;
the final run on this branch is compared against this list in `AGENT_REPORT.md`:

- `play::tests::every_scene_keeps_within_its_work_and_its_bandwidth`
- `server::tests::build_deck::the_deck_is_built_by_hand_at_the_site` (the F3 evidence)
- `server::tests::build_flow::a_board_nailed_while_held_holds_at_its_last_blow`
- `server::tests::build_flow::a_heavy_pole_stood_up_and_set_in_its_hole`
- `server::tests::build_flow::a_pole_laid_across_two_logs_and_nailed_to_both`
- `server::tests::build_flow::a_stringer_lying_flat_is_rolled_onto_its_edge`
- `server::tests::build_flow::two_posts_set_in_their_holes_and_a_beam_nailed_across_their_tops`
- `world::building::crossing_tests::a_board_nailed_to_one_stringer_is_nailed_to_the_next_and_a_crossing_takes_two_nails`
- `world::lod_tests::a_resting_stack_far_away_is_parked_and_comes_back_bit_for_bit`
- `world::rim_tests::a_pole_leaning_on_a_narrow_holes_rim_rests`
- `world::tree_joints_tests::a_pole_nailed_to_a_tree_carries_a_load_at_its_top`
- `world::tree_joints_tests::a_save_keeps_a_pole_nailed_to_a_tree`
- `world::tree_joints_tests::felling_the_tree_lets_the_pole_go_and_it_falls`
- `world::tree_joints_tests::in_survival_a_player_lashes_a_pole_to_a_tree_aiming_at_the_trunk`
- `world::tree_joints_tests::overloaded_the_nail_lets_go_and_the_pole_falls`
- `world::tree_joints_tests::unfastened_at_the_trunk_the_pole_lets_go`

## What was not verified

- Interactive feel (no display play possible): F1/F12/F13 severities are from timings and code,
  not from a human hand. The lead's playtest should sanity-check P1's raise derivation.
- Dedicated server over UDP with real latency/loss (tests use the in-process memory link plus
  the `Conditions` harness at 100 ms/5%): F8's freeze/jump magnitudes there are inferred from
  `interp.rs` constants, not measured on a socket.
- High-refresh rendering (144 Hz+) interaction with the 60 Hz prediction/interpolation split;
  `frame_ticks` is tested (`planet_net.rs` frame tests) but the *felt* smoothness at 144 Hz was
  not measured.
- `docs/future-improvements.md` was not edited (see AGENT_REPORT open questions): proposals
  P1–P12 are recorded here; whether they also belong in future-improvements is the lead's call
  to avoid duplicating two lists during a multi-agent run.
