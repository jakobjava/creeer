# ADR-0054: Strike timing — a blow lands when the swing lands

- **Status:** Accepted (2026-12-10; amends ADR-0027 decision 5's timing and completes
  ADR-0053's server list). Number to be assigned by the lead at merge.
- **Context:** `docs/audits/g3-interaction-audit.md` F1, F2, F7, F13 and the quality map's
  #1/#3. Every blow landed exactly 1.000 s after the click whatever the tool
  (`TO_BLOW = 0.5*CYCLE`), the raise being whatever filled the gap; misses and refusals
  were silent; the blow sound played on whatever was under the crosshair a second later;
  the drawn swing never aimed at its target; and the server still sent "% through" and
  numbered outcome notes (ADR-0053 had removed their display and listed the strings).
- **Builds on:** ADR-0027 (the swing law: Cross & Bower spin, FAO cycle), ADR-0046 (one
  contact→work pipeline), ADR-0053 (no hidden knowledge; its server-string list).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Cross & Bower (2006); Muggenthaler et al. (2018); Trinh et al. (2018) — already in `strike.rs` | Swing speed falls as swing-weight^-0.27; a 1 kg rod is swung at 23.9 m/s at its end. Crucially these measure *the downswing itself* (~0.1–0.25 s), not a whole work cycle. | **Taken for spin/energy and the downswing's duration; now also for timing.** `strike.rs` already computed each tool's true downswing time (`2·120°/spin`); only the raise was faked. |
| FAO forestry physiology (cited in `strike.rs`) | 25–35 axe strokes/min sustained chopping = a 2 s *cycle including freeing and resetting the tool*. | **Taken for `CYCLE` (what gates the next swing); no longer halved into a time-to-blow.** The remainder of the cycle after this swing's blow is freeing the tool and setting it again — what the measured rhythm actually contains. |
| McDaniel et al., via Gallagher et al. (already `carry.rs`) | Men lift 58.6 kg to elbow height on average (SD 11.2), the strength the hands' spare acceleration is built from (`carry::plan_spare`). | **Taken for the raise:** the hands accelerate the tool and arms at the spare strength left over the tool's weight, then brake to rest overhead. No new strength constant; a light tool balanced at the grip still turns about the wrist, floored at a 10 cm lever. |
| Chivalry 2 / Mordhau (Torn Banner / Vermillion Digital) | Melee attacks are three phases — windup, release, recovery — with each weapon's windup/release scaled by its size and weight (a maul is slow to raise and slow to fall; a dagger is fast both ways) and recovery gating the next swing. | **Adapted:** raise → downswing → recovery (= the rest of `CYCLE`), with both timed phases from the tool's own mass distribution by the one law in `creeer_sim` — server, client animation and sound share it, so prediction and server cannot disagree about *when*. |
| Exanima (Inertia Software); Blade & Sorcery (The Warp Frog) | No attack timer at all: the hit lands when the (physics- or VR-driven) arm actually arrives, and a heavy held thing is slow because the arm must move it. | **Direction taken, mechanism not:** our player has no motion-tracked arm (LAWS 6: actions are move/look/reach/swing through the body model), so the arrival is the drawn swing's own end — raise and downswing integrated from strength and measured spin, not a preset wait. A fully simulated arm's swing is future work (`docs/future-improvements.md`). |
| Kingdom Come: Deliverance (Warhorse) | Directional combos with learned timing windows and stamina; the *player* supplies the timing. | Not applicable: Creëer has no combo input (LAWS 6's fixed action set); timing belongs to the body's physics, not a skill window. |
| Valve Source lag compensation (Developer Community) | Hits judged as seen, rewind ≤ ~250 ms. | Already taken for reach (`world/reach.rs`); extended here to the blow's *sound and sight*: the aim is locked at the click, the blow is judged on that aim as it has moved with its body, and the server's result is told back (`ServerMessage::Blow`, protocol 40). |

## Decision

1. **One timing law, in `creeer_sim::strike`.** `Swing` gains its raise from
   `raise_time(mass, carry)`: accelerate tool+arms tangentially at
   `carry::plan_spare` (net of weight), brake evenly to rest through the same 120° arc —
   `t_raise = 2·√(θ/α)`, α that acceleration over the lever to the tool's centre.
   `Swing::to_blow()` is raise + the measured downswing. `TO_BLOW` is deleted; `CYCLE`
   (2 s) remains only as the gate on the next swing. Measured on the packs' tools:

   | tool | raise | downswing | blow at |
   |---|---|---|---|
   | bow saw | 0.16 s | 0.098 s | **0.26 s** |
   | axe | 0.46 s | 0.197 s | **0.65 s** |
   | pickaxe | 0.52 s | 0.240 s | **0.76 s** |
   | shovel | 0.54 s | 0.245 s | **0.79 s** |

   (Was 1.000 s for all four.) The server captures the swing at its start and falls its
   blow at its own due tick; the client draws and sounds by the same `to_blow`.

2. **Every outcome is perceivable.** A swing that lands on nothing is a `Miss` on the
   server and a `Blow { missed }` report to everyone who sees the striker (protocol 40),
   never a silent nothing. On the client: the aim is locked at the click
   (`Connection::swing_aims`); the drawn swing is pitched at that aim's elevation from
   the shoulders (`upper::swing`); the blow sounds at the tool's own blow time on the
   locked body as it stands then (predicted locally: the locked point carried with its
   body, within reach of the predicted avatar or not), corrected by the server's report
   when they disagree; a miss sounds as the head sweeping air (a drag-noise whoosh in
   `creeer_audio`, stopped when the downswing is through). A click inside a swing does
   not restart the drawn swing (the server refuses it "still swinging" — the jitter
   buffer is *added* to the cycle, see Measured and rejected), no Strike is prompted
   while a swing is in progress, and a strike refusal takes the drawn swing down at
   once: the arm stops short instead of swinging through at air.

3. **No totals, no weighed outcomes (completes ADR-0053).** The "% through" notes in
   `contact_work.rs`, `felling.rs` (bucking) and `unbuilding.rs` (cut member) are
   deleted, as are the numbered outcome notes in the strike paths: peeled bark is no
   longer weighed in grams, a bruise no longer quotes joules, dug ground no longer
   kilograms and litres. The notch deepening, the chips, the heap and the strip lying
   there are the feedback. Two tests that asserted those notes now assert the physical
   cut instead.

## Measured and rejected

| Idea | Measured | Why rejected |
|---|---|---|
| Fixed `TO_BLOW = 0.5·CYCLE` = 1.000 s for every tool (the old law) | Bow saw: 0.90 s of fake raise for a 0.098 s downswing; pickaxe 0.76 s of raise for 0.240 s (audit F1 table) | Conflates the sustainable *rhythm* (raise+strike+free+reset) with time-to-first-blow; reads as input lag (LAWS 10) |
| Raise at the downswing's own torque (peak spin built evenly, then braked: raise ≈ √2·downswing) | Axe blow at 0.48 s, pickaxe at 0.58 s, saw at 0.24 s | Spends maximal downswing effort — trunk and legs driving momentum built over the whole body — in reverse on a preparatory raise people pace to the sustainable rhythm; the raise is a lift, and the lift strength is measured (`carry::plan_spare`). Kept the triangular profile, priced it at lifting strength |
| Per-tool constants table (a typed windup per catalogue tool) | — | A made-up-tool test would need code per tool (LAWS 2); the law above gets every tool, made or catalogue, from its mass and balance alone |
| Jank-audit branch's swing-restart fix (cycle *minus* the jitter buffer) | A click a few ticks before the cycle's end restarted the drawn swing for a blow the server still refused ("still swinging": its start is clamped up to `MOST_BUFFER` ahead) | It restarted the raise and the blow sound for a blow that never came. Ours *adds* the buffer: a busy click leaves the drawn swing standing (a few ticks' gap at the cycle's end, arm already at rest) |
| Blow sound only from the server's report (no local prediction) | Arrives a snapshot round and a link-trip after the blow tick (~50–150 ms), after the visible cut it should meet on a fast link, and double-sounds nothing: the prediction is what meets LAW 10's next-frame feedback | Predicted locally from the locked aim (which is accurate: same law, same aim lock, reach rechecked at contact), *corrected* by the report when they disagree — the correction is then a whoosh or thud a round late, on the rare disagreement |
| Sounding the blow on the crosshair at blow time (the old law) | Panning away during the raise sounded the blow on whatever replaced the target (audit F7) | The sound follows the locked aim and the server's struck body/point, never the mouse |

## Validation

- `creeer_sim::strike` tests: per-tool blow times (table above, ordering saw < axe <
  pick/shovel, all < 1 s and < `CYCLE`), made-tool and bare-hand ordering, raise monotonic
  in mass and balance; the measured spin/energy tests unchanged.
- Server: an axe blow falls at its own due ticks (not a second), a crate carried off
  during the raise is a recorded `Miss`, the striker is told her landed blow and her
  miss over a 100 ms ± 30 ms, 5 %-loss link, a busy click does not restart her drawn
  swing or its locked aim, and no note totals work or weighs an outcome (grep test over
  the three work sources + behaviour on a standing tree).
- Client/audio: a swing aimed high strikes higher and aimed low lower; no Strike is
  prompted while swinging; a whoosh is drag noise growing with speed² that sounds until
  stopped and ends.
- `--play-bench fell/knap --seconds 6`: both scenes run; knap lies flakes (blows land
  under the new timing). Frame numbers that day are load-contaminated by parallel agents
  (knap GPU all-pass p50 7.3 ms; fell's render p50 inflated) and are not used as gates.
- `cargo xtask fast`: file length, banned words, dependency direction, fmt and clippy
  pass; the release tests fail only with the 16 pre-existing `creeer_server` failures
  proven identical on the base commit `4fd9adb` (165 passed / 16 failed there; the same
  16 here). The two made-tools tests that asserted the deleted notes now assert the
  physical cut.

## Limits

- A made tool's *drawn* swing is still timed as the catalogue axe's (`people.rs`): the
  server times it by its own swing, so its drawn blow and sound can be a few tenths early
  or late until the made tool's swing is told with its kind. Recorded in
  `docs/future-improvements.md`.
- Only the player's own swing has a locked aim to pitch and sound by; another player's
  drawn swing pitches level and its blow is heard from the server's report on what it
  struck (sent to who sees the striker). Telling the aim with `Swing` is future work.
- The recovery remainder of `CYCLE` (freeing the tool, setting it again) is still the
  measured sustainable rhythm minus this swing's own times, not a freeing time measured
  per tool — a stuck axe's freeing is a contact problem of its own.
- Raising is priced at two-handed spare strength (axe and pick are raised in both hands,
  though drawn from the right hand bone); a one-handed tool's raise is overstated in
  strength by that choice, bounded by the balance floor above.

## Addendum: strike-timing review follow-ups (2026-12-11, agent/strike-followups)

**Context.** The review of the merged strike-timing branch (MERGE verdict) listed nine
minors, 1–9, all in the seam between the server's timing/aim and the client's drawn swing
and blow sound. This addendum closes all nine. It supersedes the first Limit above (a made
tool's drawn swing is no longer timed as the catalogue axe's).

**Prior work.**

| Source | What it does | For Creëer |
|---|---|---|
| Valve Source lag compensation (already taken, above) | The server judges the hit as seen and reports the contact result | **Kept, completed:** the report now also names the struck member for blows on no entity (a standing stem), and refusal reasons travel as a kind, judged where they arise |
| This engine's continuous voices (`creeer_audio` whoosh: a drag-noise voice sounding until stopped) | A whoosh is keyed and stoppable; a struck body's ring (`Excite::Blow`) decays on its own and ignores stopping | **Taken as the replacement mechanism:** a prediction the server overturns has its whoosh stopped and the blow sounded — one swing heard once. The landed thud cannot be recalled (below) |
| Chivalry 2 / Mordhau phase timing (above) | Windup/release/recovery per weapon | **Kept:** the recovery remainder is now explicit for tools whose blow outlasts the cycle: the span is the blow plus one downswing to free the tool, one law (`Swing::span`) shared by server gating, retention and client drawing |

**Decision.**

1. **Trees and loose things lock their aim like bodies.** `strike_tree`/`strike_loose`
   take the aimed point at the click (`Connection::swing_aims`, as `strike` always did):
   the drawn swing pitches at it and the blow sounds at the real contact. A tree blow's
   report carries the struck member (protocol 43: `StruckMember` — its wood, the stem
   about the blow in its leaned frame, its radius; `contact_standing_tree` returns it),
   and the client resolves the same member locally for its predicted sound
   (`TreeView::member_at`, `LooseView::member_at` — scatter stones by their rock, branches
   by their wood, laid things by their word). Wood sounds like wood, never ground rock.
2. **Refusals stop short on a kind, not wording.** `ServerMessage::Refusal(String,
   RefusalKind)` (protocol 43): the server classifies where the command is known —
   `StillSwinging` for a strike inside a swing under way, `StrikeStopped` for any other
   refused strike, `Other` otherwise — and the client stops its drawn swing (tick, locked
   aim, captured swing) on `StrikeStopped`. "Taken", "not on the ground" and "behind the
   ground" stop short like every other refused strike.
3. **A miss falls where the swing fell.** Each swing captures its aim point at its start
   (`at_start`); `aim_point` falls back to it when the aimed body, tree or lying thing is
   gone — never the origin, never the striker.
4. **The locked point follows its body's turn.** The client locks the body's full frame
   (not translation only) and carries the point by `strike::carried_to` — the body's own
   frame transform, as the server judges it at the blow.
5. **A wrong prediction is replaced, never double-sounded.** Landing on the server's side
   of a wrong prediction: predicted miss → stop its whoosh, sound the blow; predicted
   landed → add nothing (`strike::correction`, one decision shared and unit-tested).
6. **A very heavy held thing blows after the cycle, together.** `Swing::span` (the cycle,
   or blow + one downswing when the raise outlasts it) is the one span: server due tick,
   gating and retention, and the client's drawn seconds all use it. Its blow is drawn and
   heard at its own time, never clamped inside the cycle.
7. **A made tool is timed by its captured swing.** `ItemLook` carries its swing numbers
   (mass, gyration, balance, reach, head mass; protocol 43); the connection captures each
   swing at its start (its own click, another's `Swing`) — catalogue tool or held item,
   by the one `strike::swing_of` — and the drawn progress (`Swing::progress`, shared with
   `Held`), blow time and blow sound all use that capture. A wield change mid-swing does
   not retime it (the capture stands; a kind-change respawn no longer drops the drawn
   swing either).
8. **Bounded reports.** `blow_reports` drops its oldest half past 4096 (counted in
   `reports_dropped`, which resynchronises the sound consumer's index); the world's
   reports drop likewise past 8192 when nobody takes them.

**Measured and rejected.**

| Idea | Measured | Why rejected |
|---|---|---|
| Stopping a predicted landed thud when the server says miss | `Excite::Blow` voices ignore `stopping` (`voice.rs`: done when the ring decays, t > 0.05 s and quiet); a stop command fades only continuous voices | The ring cannot be recalled — it is already in the air. So the correction adds no second sound (`AlreadySounded`); only the whoosh (continuous, stoppable) is replaced. A recalled thud would need the blow voice itself to honour stopping — recorded in `docs/future-improvements.md` |
| Extension of the cycle for heavy swings as `to_blow + CYCLE` (a full extra rhythm) | Would keep a 3.4 s raise's swing gated 5.4 s | Freeing a tool is a pull-out, not a whole new raise+strike; one downswing (`strike`) is the scale of the freeing arc. The span is a floor, not a rhythm |

**Validation.** Each minor has a test that failed before it: sim
(`span`/`progress` past the cycle, `carried_to` through a 90° turn, `correction` table);
net round-trips (member blow, refusal kinds, swing params); server world (tree report
carries its wood and radius, body-gone and lying-taken misses land at the locked point,
a 58 kg rod's blow falls at its own 3.5 s and gates until its span); server client over a
100 ms ± 30 ms, 5 %-loss link (tree/loose aims locked, a made lump's captured blow time
to the nanosecond and kept through a mid-swing drop, a heavy swing still drawn past
the cycle, a "taken" refusal stopping short on its kind, 9000 reports bounded);
client (`TreeView`/`LooseView` member resolution names the matter). `--play-bench
knap --seconds 6` lies a flake under the new timing; `fell` runs. `cargo xtask fast`:
see AGENT_REPORT of the branch (the pre-existing `creeer_server` failures unchanged).

**Limits (updated).** The predicted landed thud still cannot be recalled when the server
misses (above). Another player's drawn swing still pitches level (its aim is not in
`ServerMessage::Swing`); its timing and sound now use its captured swing, its blow heard
from the report's struck body or member. The heavy span's freeing allowance (one
downswing) is a scale, not a measured freeing time — the same caveat as the recovery
remainder above.

## Addendum round 2: review of the follow-ups (2026-12-11)

**Blocker — the busy gate is the previous swing's span.** The client's first
implementation gated a click on the span of the swing it was about to capture (the new
tool's): swapped axe → heavy rod, a click past the axe's cycle was refused locally for a
blow the server (gating on the swing it kept) would have begun; swapped back, a click
inside the rod's span restarted a drawn swing the server refuses. The gate is now the
captured swing already standing (`aim_strike.rs`), tested both ways between the spans.

**StillSwinging by state, not wording.** The kind was classified by matching the reason
text ("still swinging"); a click inside a swing under way refused for another reason
(hands emptied mid-swing) was misclassified `StrikeStopped` and took the standing swing
down. The server now judges the kind by its own state (`swing_active`): inside a swing
under way, `StillSwinging` whatever the reason. Covered end to end (in-air refusal stops
short; empty-hands click inside the swing stands — fails under string classification).

**Laid things carry their material (protocol 44).** A predicted blow on a laid thing
resolved its word ("stone"), which names no material in the sound library; `Laid` now
carries its matter's name (server-side, the head piece's material) and the prediction
sounds on that, the word only where no matter is told.
