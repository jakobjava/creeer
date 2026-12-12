# Playtest audit 2026-12-11 — site stake (7) and carrying visuals (8)

Read-only audit at base `677f3c4`. No code was run or compiled (per brief: CPU-saturated
machine). Every claim below is traced to `file:line` in this tree; existing audits and
ADRs were checked first, and recorded limits are marked as such.

Scope: symptom 7 (the Folio stake can only be moved toward/away and does not settle on
the terrain) and symptom 8 (first person: hands do not grip a long squared beam, one
hovers beside it and a forearm passes through it; third person: a plank held straight
up above the head in an odd arm pose).

## What was already recorded (not re-reported as new)

- Stake preview is only refreshed in the walking branch and clicking pins the cached
  preview: `docs/audits/bug-hunt/drafting.md` #5 (CONFIRMED). Stake yaw is relative to
  the live camera forward and yaw/lift leak across stakes: ibid. #6 (CONFIRMED).
  Symptom 7 is those two, plus a third mechanism neither records (no terrain settle,
  §1.3 below).
- Drawn arms stop ~0.1 m short of a ground pickup 0.55 m ahead (drawn arm span
  $\approx$0.67 m vs `reach::ARM` 0.75 m): `docs/future-improvements.md` (Characters,
  "Ground pickups at arm's length") and ADR-0036's 2026-12-10 limits. Symptom 8 is that
  recorded gap amplified to decimetres by the long-beam hold distance, plus two
  mechanisms no audit records (§2.2, §2.3).
- The drawn load's prediction excludes structures/other players, so a load pressed onto
  a built deck rides inside it for one round trip:
  `docs/future-improvements.md` (Characters, "The drawn load predicted…"). Not the
  cause here: the beam is in free space.
- Two-bone IK with no bone stretching was a deliberate, surveyed choice (Unreal/Unity
  effectors + pole; "beyond reach the arm stops"): ADR-0036 Prior work and decision 5.
  The fix must not stretch arms; it must stop asking them to reach a metre past the beam.

---

## 1. Symptom 7 — the stake

### 1.1 How the anchor is chosen today (trace)

1. `L` calls `Drafting::toggle_stake` (`crates/creeer_client/src/draft_site.rs:72`),
   setting `staking = true`. Nothing else is captured (no yaw, no grab offset).
2. While staking, `Drafting::update` (`draft_site.rs:162`) recomputes the preview every
   frame as `connection.aim(camera.position, camera.forward(), 14.0)` mapped through
   `horizon_frame(hit.point, camera.forward(), stake_yaw, stake_lift)`
   (`draft_site.rs:173`). `Connection::aim` returns the first hit of any kind — body,
   structure, tree, or terrain — with terrain only winning if it is nearer
   (`crates/creeer_server/src/client/aim.rs:122`, `:230`).
3. `horizon_frame` (`draft_site.rs:288`) builds the folio frame at that single hit
   point: up = the point's planet radius, base axis = the camera forward projected on
   the horizon, then rotated by `stake_yaw`, plus `up * stake_lift`.
4. Left click pins the cached `stake_preview` verbatim (`draft_site.rs:134`); there is
   no recomputation at click time (contrast `MeasureTape::click`, which re-aims:
   `crates/creeer_client/src/measure.rs:53`).
5. A pinned `StakedFolio` is one immutable `Frame64` (`draft_site.rs:24`); every slot
   is the rigid transform of its 2D member by that frame
   (`crates/creeer_building/src/draft.rs:187`, `:210`). Nothing ever updates it. The
   only way to move a pinned folio is to re-enter staking mode and re-aim the whole
   origin at the new crosshair point. Scroll adjusts only the live-relative yaw and a
   global lift (`draft_site.rs:120`).

### 1.2 Why it can only move toward/away (root cause)

`crates/creeer_client/src/app/planet.rs:116` calls `draft.update` only inside the
walking branch; the fly/orbit branch (`planet.rs:148`) never does, and the planet
sandbox starts with `walking = false` (`crates/creeer_client/src/planet_view.rs:149`;
`enter_planet` at `app/planet.rs:24` does not set it). So in fly mode the preview is
frozen at the last walking aim (or `None` forever if the player never walked, in which
case the click is swallowed and nothing pins). Flying around a frozen guide changes
only its distance and bearing — exactly the reported feel.

Even while walking, translation and rotation are coupled: panning the view to aim the
origin 3 m sideways rotates `camera.forward()`, and `horizon_frame` derives the
folio's base axis from that same forward, so the folio pivots about the player instead
of translating. Pitch alone sweeps the hit point along the ground line ahead, which is
why pitch (distance) works and yaw (sideways placement at a fixed orientation) does
not. There is no ground-plane drag with a grab offset and no separate translate
control; the origin is whatever the centre ray happens to hit, up to the 14 m
`STAKE_REACH` (`draft_site.rs:17`) — past that, or aimed at the sky, the preview
vanishes altogether.

### 1.3 Why it does not follow the terrain (root cause)

The origin is one hit point; the folio is rigid. On any relief across its footprint
(a 3 m starter footbridge spans ±1.5 m, `draft_starters.rs:16`), the far end buries or
floats by the height difference, because no code in `draft_site.rs` ever samples the
ground under the slots. Two compounding cases: aiming at a trunk, crate or structure
plants the origin on that body's surface, mid-air above the ground beneath it, with a
radial "up" that is not the surface normal either; and the global `stake_lift`
(Shift+scroll, $\pm$2…4 m) is the only height control. The engine already owns the
right pattern and uses it for kit parts — `where_put` casts rays under a footprint and
rests the part on the highest hit (`crates/creeer_client/src/kit_ui.rs:140`) — but
staking never got it. Note the folio must stay rigid and level (Side/Front/Top sheets
share one datum; a bridge deck over a gully is level by design): settling means
resting the whole frame on the ground, not draping members onto the slope.

### 1.4 Fix (senior-engineer shape; LAWS 8 aid, LAWS 12 one path)

All client-side — staking is a local guide aid with no server state (ADR-0044 Limits),
so no protocol change. Files: `crates/creeer_client/src/draft_site.rs`,
`crates/creeer_client/src/app/planet.rs`.

1. **Refresh in both modes, pin the current aim.** Move the `draft.update` call out of
   the walking branch in `planet_frame` (one call before the branch split), and make
   `Drafting::click` recompute the frame from the click-time camera instead of the
   cached preview (the `MeasureTape::click` pattern). `stake_preview` then survives
   only as the drawn preview. This deletes the stale-pin half of bug-hunt #5.
2. **Decouple translation from rotation.** Capture an absolute stake yaw (about the
   hit point's up) when staking starts; scroll edits that absolute yaw. The preview
   frame is built from (aim point, absolute yaw, lift) — never from the live forward —
   so panning translates the folio without rotating it. Reset `stake_lift` (and yaw)
   on entering staking; delete `horizon_frame`'s forward parameter. This deletes
   bug-hunt #6's mechanism.
3. **Anchor on the ground, then settle the footprint.** Replace "first hit of any
   kind" with a stake ray: if the aim hits terrain, use it; if it hits a body, project
   that point down along local up to the terrain (`ground_ray` down, as
   `people_ground.rs:217` already does for feet; the connection exposes its terrain).
   Then, for the preview and the pin, sample the ground under every visible slot's
   ends/centre (the `where_put` footprint pattern) and lift the origin by
   `max(0, highest ground − slot bottom)` over the footprint, plus the explicit
   wheel lift. The guide then rests on the highest ground under it — no buried far
   feet, decks still level over gullies — and the preview shows the settled pose, so
   what is drawn is what pins.

Tests that fail today (names; first two are bug-hunt #5/#6's, restated as the
reproducers for this branch):

- `a_stake_preview_follows_the_aim_while_flying` — singleplayer `PlanetView`
  (harness pattern `holding_tests.rs:102`), `walking = false`, staking on; move the
  camera; assert `stake_preview` origin moved with the aim. Fails today: the fly
  branch never calls `update`.
- `panning_does_not_rotate_a_stake_preview` — unit: build the frame at one point with
  one absolute yaw from two different camera forwards; assert identical slot axes.
  Fails today by construction (`horizon_frame` takes the live forward).
- `a_stake_settles_on_the_highest_ground_under_its_footprint` — stake the starter
  footbridge aimed at the low end of a rise (terrain via the `holding_tests.rs:110`
  ground helper); assert no slot corner is below the terrain and the lowest corner
  touches it. Fails today: far corners bury by the rise.
- `a_stake_aimed_at_a_body_rests_on_the_ground_below_it` — aim the stake ray at a kit
  crate/tree; assert the preview origin sits on terrain (density $\approx$0 at the
  origin), not on the body's surface point.
- `a_stake_click_pins_the_current_aim_not_the_cached_preview` — set a preview, move
  the aim, click; assert the pinned origin matches the new aim (bug-hunt #5).

Risk: low-medium. Settle sampling is a handful of ground rays per frame while staking
only (slots are 10–100). The absolute-yaw change alters muscle memory for anyone who
compensated for the pivot behaviour; the scripted `planet_shot_build` jig view stakes
by assignment, not by `update`, so it is unaffected. One judgement call for the lead:
samples over water/gully beds use terrain height as-is (a deck folio resting on its
banks is the starter-bridge case and works out); a folio staked wholly over a lake
would rest on the lakebed — acceptable for a guide, and the wheel lift remains.

Confidence: high on both mechanisms (direct code reads; #5/#6 already independently
verified in the bug hunt). Medium on which mode the user was in — the report fits fly
mode best, but the walking pivot produces the same words.

---

## 2. Symptom 8 — carrying visuals

### 2.1 The chain, and where the two laws disagree

Server physics: `world/hands.rs` grips the load at one grip point with a capped
spring. For a steered hold the grip is zeroed to the load's balance point
(`hands.rs:100`), the target is the client's `Hold` (centre offset + turn,
`hands.rs:265`), and the only reach clamp is the 2.5 m placing reach from the eyes
(`hands.rs:299`, `reach::PLACING` in `crates/creeer_sim/src/reach.rs:65` — ADR-0036's
deliberate "arm extender"). Torque capacity assumes two hands spread
`carry::hands_span(length)` apart, up to 1.1 m (`crates/creeer_sim/src/carry.rs:63`).

Client pose: `Holding::update_with_draft` (`crates/creeer_client/src/holding.rs:221`)
sends `direct_hold` — centre on the view ray from the upper chest at the scroll
distance, expanded by `clear_distance` so the part clears the eyes
(`crates/creeer_server/src/client/place.rs:137`). The drawn load is that pose
rebased onto the predicted avatar (`client/draw.rs:58`, `client/aim.rs:255`,
`client/steered/drawn.rs:46`).

Drawn hands: `animate/grasp.rs` derives hand targets from the load's box and the told
grip (centre), then `animate/arms.rs` solves two-bone IK to a hard arm-span limit
(`arms.rs:44`, `:57` — no stretching, per ADR-0036). The drawn span is $\approx$0.67 m
shoulder-to-hand (measured in `docs/future-improvements.md`, Characters).

So the disagreement is structural: the server may hold a beam's centre 0.8–2.5 m from
the chest ("placing"), while the drawn skeleton can only touch targets $\approx$0.6 m
from the shoulders, and stooping only helps below shoulder height
(`animate/holding.rs:112` returns no stoop for a load held within 0.30 m of shoulder
height). At the default grab distance for a long part (below) both hands stop
decimetres short of the beam — one appears beside it, the other, pointing straight at
a target on the beam's axis behind its near face, reads as a forearm through the beam.
Two further defects decide *which* wrong pose the beam is in, and how square sections
are gripped.

### 2.2 Defect A — an end-on long beam is never turned across the hands (high confidence)

`initial_hold` levels pitch but keeps heading (`place.rs:69`): a beam lying along the
view stays end-on. The client has a fix-up for exactly this — "turn across both hands
so its near end stays clear of the chest" (`holding.rs:285`) — but it sits inside
`if !initialized && max_dist < reach::PLACING` (`holding.rs:273`). Long parts get
`max_dist = PLACING` by definition (`place.rs:92`: bounding radius $\ge$0.75 m; a
2.4 m sill's is $\approx$1.2 m, a 3 m stringer's $\approx$1.5 m; solids return
`None` corners and fall back to `PLACING` too, `holding.rs:271`). The across-turn is
therefore dead code for precisely the parts it names — it only ever runs for compact
two-hand parts. Kit beams spawn with length along local +X upright
(`crates/creeer_server/src/world/item_bodies.rs:22`, `:31`), so facing along that axis
gives the end-on case about half the time, which fits the intermittency of the report.

End-on, `clear_distance` pushes the centre to half-length + 0.26 m from the hold
origin (`place.rs:288`): $\approx$1.5–1.8 m for a sill/stringer. The grip targets
(centre $\pm$0.2 m along the axis, §2.3) are then $\approx$1 m beyond the drawn arms'
span: both arms point straight at the beam's near end, hands floating short of it,
forearms collinear with the beam — the reported first-person picture. (The across-beam
case at the initial $\approx$0.8 m centre distance is marginal rather than hopeless —
targets $\approx$0.85 m from the shoulders vs $\approx$0.67 m drawn span,
`place.rs:79` — and is the recorded §"already known" gap, amplified.)

### 2.3 Defect B — squared beams are gripped as round poles (medium-high confidence)

Any load whose least box moment is under a tenth of its largest is "slender"
(`grasp.rs:84`), which includes every long squared beam, and is routed to `on_pole`
(`grasp.rs:180`) — the round-pole grip. There the section radius is the *largest*
cross-section half-extent (`grasp.rs:90`), the fingers close on a capped 25 mm handle
(`grasp.rs:231`, `WRAP_MOST`), the palm direction x comes from the shoulder→grip ray
rather than from a face of the beam (`grasp.rs:235`), and the two hands sit
`HANDS_APART` = 0.4 m apart about the grip (`grasp.rs:203`) — not the
`hands_span(length)` (up to 1.1 m) the server's torque law assumes
(`carry.rs:63`, `hands.rs:127`). For a 150×75 mm stringer the palm offset uses
0.075 m where the face the hand actually approaches may be 0.0375 m away, and the
fingers wrap a 25 mm cylinder that does not exist inside a 75–150 mm section. The
existing tests only cover a 60 mm round pole at `carry::held` distance
(`animate/arms_tests.rs:142`, `style_holding.rs:45`); no test draws a squared beam at
a `direct_hold` pose, which is why ADR-0036's 2026-11-29 "hands cleanly on both sides
of stringers" verification did not catch the live creative-mode path.

For a vertical load the same code degenerates: `thumb_way` returns the axis itself
(§2.4), and z falls back to `any_orthonormal_vector()` when the shoulder→grip ray is
parallel to the axis (`grasp.rs:238`).

### 2.4 The vertical plank in third person (high confidence on mechanism)

A part grabbed upright stays upright: `initial_hold` maps a long axis within 45° of
up onto up itself (`place.rs:69`), and the steered grip then holds it at its balance
point with that turn (`hands.rs:100`). A 3 m plank carried upright therefore has its
centre at chest height ahead of the player and its top 1.5 m above that — above the
head — with both hands stacked on its axis $\pm$0.2 m about the centre and the
degenerate hand frame of §2.3. The simulated pose is faithful (the player can lay it
level with `R`, `hold_stand_or_lay` at `place.rs:164`); what is broken is the drawn
hands on a vertical axis and the expectation mismatch: nothing in the grab path ever
offers the horizontal two-hand carry for a part grabbed upright, and ADR-0036
deliberately rejected shoulder carry as a *separate* pose while leaving "shoulder
carry by mass as a possible pose of the same grip" open (ADR-0036, 2026-12-10
amendment). Auto-laying on grab is *not* proposed: grabbing a post upright to set it
in a hole is a core workflow (ADR-0027/0036). The fix is grip correctness on the
vertical axis (below), so an upright plank at least reads as held, not as arms in an
odd pose.

### 2.5 Fix (one carry law, shared; Principle 14 / LAWS 9 & 12)

The principle: the pose the server grips, the pose the client steers to, and the pose
the skeleton draws must be one law with one reachable set. No IK stretching, no
viewmodel arms (ADR-0036 already rejected both).

1. **Turn end-on long parts across at grab, in the one place.** Move the across-turn
   from `holding.rs` into `Connection::initial_hold` (`place.rs:62`, shared by the
   game client and the scripted builders), gated on two-hand + long axis within
   $\approx$25° of the view heading — and delete the dead client branch at
   `holding.rs:285`. `initial_hold` already owns levelling; heading is the same
   decision. The builder scripts re-align explicitly (`align_long_to`,
   `builder_tests.rs:194`), so they keep their poses.
2. **Bring the initial two-hand carry inside the drawn arms' reach.** For a two-hand
   part turned across, start the centre at the skeleton's own carry point
   (`carry::held` — elbows + forearm, $\approx$0.35 m ahead of the axis,
   `carry.rs:178`) instead of the radius-based $\approx$0.8 m in `place.rs:79`.
   Scrolling out to placing distance remains the player's choice beyond arm reach,
   where hands stopping short is the honest LIMIT already recorded — but a fresh
   grab must be touchable. (Lead decision embedded here: the 2.5 m placing reach
   itself is ADR-0036's user-chosen "arm extender"; this fix does not revisit it.)
3. **Grip squared sections on their faces, round sections overhand — one `reaches`
   law.** In `grasp.rs`, a slender load whose section is rectangular (box/solid, no
   hull points) gets the under-palm grip the box path already uses (`on_side`'s
   Edge/Open holds, `grasp.rs:257`): palms under the lowest face at
   $\pm\frac12$`hands_span(length)` along the axis, palm normal up, face distance
   from the actual half-extent along that normal. Round hulls keep `on_pole`.
   Replace every drawn `HANDS_APART` with `carry::hands_span` so drawn spread and
   server torque (`hands.rs:41` unsteered `grip()` too) are the same number; delete
   the constant's other uses.
4. **Deterministic hand frame for vertical axes.** When the shoulder→grip ray is
   parallel to the pole axis, take z from the body's forward rejected from the axis
   instead of `any_orthonormal_vector()` (`grasp.rs:235`).

Tests that fail today (names; harness patterns exist in `animate/arms_tests.rs:61`
`hold()` and `server/play/held_tests.rs:63`):

- `an_end_on_long_beam_is_turned_across_the_hands_on_grab` — sill/stringer box lying
  along the view heading, two-hand; after `initial_hold`, assert long axis
  $\perp$ heading ($|$dot$| < 0.1$) and centre distance $\le$ `carry::held` ahead
  +0.1 m. Fails today: axis stays along the view at $\approx$0.82 m
  (`place.rs:79`), and the client across-turn never fires (`holding.rs:273`).
- `hands_lie_on_a_squared_beams_bottom_face` — `Load` half (1.5, 0.075, 0.0375) across
  the body at the initial-hold pose; after 60 frames assert each drawn hand's
  rest-frame origin is within 1 cm of the beam's bottom face, palm normal within
  $\approx$15° of up, and no forearm segment midpoint inside the beam's box grown by
  1 cm. Fails today: `on_pole` targets the axis with a 25 mm wrap.
- `a_vertical_loads_hands_have_a_body_relative_frame` — vertical-axis load, grip
  above the shoulders; assert finite frames, hand y along the axis, hand z horizontal
  (dot with axis $<0.1$) and mirrored between hands. Fails today: z is the
  `any_orthonormal_vector` fallback.
- `two_hands_on_a_long_beam_span_what_the_torque_law_assumes` — drawn hand apart
  distance on a 3 m beam equals `carry::hands_span(3.0)` within 1 cm. Fails today:
  drawn 0.4 m vs law 1.1 m (update the round-pole expectation in
  `arms_tests.rs:166` to the same law, with the reason recorded).
- `a_grabbed_stringer_is_within_the_drawn_arms_reach` — the user case end-to-end:
  kit stringer grabbed lying end-on, one `Holding` update, then the animator `hold()`
  harness; assert both hands on the beam ($<$1 cm, the existing `off[]` metric).
  Fails today by decimetres.

Risk: medium. (a) Turning across at grab changes scripted builders that relied on
end-on preservation — mitigated by their explicit re-alignment, but `build_play`
scenes must be re-run. (b) Wide span (1.1 m) pushes hand targets sideways; with the
carry-in distance of fix 2 they stay within span for a centred beam, and the pairing
in `on_pole` (`grasp.rs:211`) already assigns nearer shoulders — verify with the
tests above before widening round poles (the span law may legitimately differ by
section: under-palm beams want the wide span for torque, overhand poles shoulder
width; if so, `hands_span` gains the section as its only extra input, still one law).
(c) Under-palm gripping of a beam the player steers *onto* posts: palms under the
beam are correct until it rests; the existing `clear`/support logic in `reach_out`
(`animate/holding.rs:173`) already relaxes fingers against ground contact.

Confidence: high on Defect A (pure logic read: guard $\land$ `max_dist` values) and
on the reach-distance disagreement (in-repo measured span vs the placing-reach code
paths). Medium on the exact palm offset sign for square sections — `on_pole`'s
circular model is certainly wrong for 75–150 mm faces, but the centimetre error
direction needs the §2.5 test run to pin down; that test is written to measure it
either way.

---

## Summary for the lead

| Symptom | Root cause (one line) | Key lines | Confidence |
|---|---|---|---|
| 7a only distance changes | Stake preview refreshes only while walking; in fly mode it is frozen, and while walking the folio frame is rebuilt from the live camera forward so panning pivots it about the player instead of translating it | `app/planet.rs:116`, `draft_site.rs:173`, `:288` | high |
| 7b no terrain settle | Origin is a single ray hit (possibly on a body); the rigid folio is never sampled against the ground under its footprint | `draft_site.rs:173`, `draft.rs:187` | high |
| 8a hands hover / forearm through beam | End-on long beams are never turned across (guard excludes exactly them), so they are held $\approx$1.8 m out on axis; even across, server placing reach (2.5 m) vs drawn span ($\approx$0.67 m) disagree | `holding.rs:273`, `place.rs:137`, `hands.rs:299`, `arms.rs:57` | high |
| 8b square-beam grip + vertical plank | Slender squared sections take the round-pole grip (circular radius, 25 mm wrap, shoulder-ray palm direction, 0.4 m span vs the 1.1 m torque law); vertical axes hit a degenerate hand-frame fallback | `grasp.rs:84`, `:203`, `:231`, `:238` | medium-high |

Deliberately not proposed: IK bone stretching (rejected in ADR-0036), shoulder carry
as a separate mode (rejected in ADR-0036; same grip could grow that pose later),
per-member terrain draping of folios (would tear the sheet datum), and any change to
the 2.5 m placing reach (user-chosen in ADR-0036; flagged here only where the drawn
skeleton cannot follow it).
