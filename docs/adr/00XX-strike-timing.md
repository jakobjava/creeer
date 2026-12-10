# ADR-00XX: Strike timing — a blow lands when the swing lands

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
