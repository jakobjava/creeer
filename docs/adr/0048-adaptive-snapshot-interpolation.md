# ADR-0048: An adaptive jitter buffer, a time-dilated playback clock, and blended run-on

- **Status:** Accepted (net-judder, 2026-12-10; implements audit F8's proposal P7 for the client side).
- **Context:** Everyone but the local avatar and the nearby predicted bodies was drawn from snapshot interpolation with three faults (audit `docs/audits/g3-interaction-audit.md` F8): a fixed 4-tick (67 ms) delay however the packets arrived; a playback clock pulled 10 % toward the newest snapshot *per update* — frame-rate dependent, and a burst of late snapshots made every body speed up together for a few frames; and run-on past the newest snapshot at constant velocity for 6 ticks, then a dead stop, then a catch-up jump when the next snapshot landed. The deterministic simulation was never the problem and is untouched here: this is presentation only, in `creeer_net::interp` and the `Connection` wiring that uses it.
- **Builds on:** ADR-0008 (snapshots, prediction), ADR-0025 (nearby-body prediction, whose `Smoothing` slide this generalises), the audit's F8.
- **Evidence:** `crates/creeer_net/src/interp.rs`, `interp/clock.rs`, `interp/tests.rs` (synthetic packet arrivals through the real `Sender`/`Receiver`); `--play-bench fell` on this branch.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| **Fiedler, "Snapshot Interpolation", gafferongames.com, 2014** (read in full for this ADR) | Buffer snapshots and interpolate (linear, then Hermite with velocities for position, slerp for orientation — velocity is then continuous across snapshots, which linear interpolation's is not). Rule of thumb: buffer enough delay to lose two packets in a row and still have something to interpolate towards — about 3× the send interval at 2–5 % loss (150 ms at 30 snapshots/s, 85 ms at 60/s) plus a frame or two of jitter. Extrapolation of rigid bodies judged poor: it knows nothing of collisions, so bodies extrapolate through floors and snap back. | **Taken.** Hermite+slerp already; the buffer rule sizes our adaptive target (below). Creëer sends 30/s, so Gaffer's 150 ms is 9 ticks — our cap of 12 ticks (200 ms) sits above it, our minimum of 4 ticks (67 ms, the old local behaviour) below it, reached only when measured jitter is nil. |
| **Fiedler, "Networked Physics", gafferongames.com, 2004** (read in full) | Smooth corrections exponentially (move ~10 % of the error per update, snap past 2 m), velocities snapped rather than smoothed. | **Adapted.** The 2 m snap bound is kept (`SNAP`). The per-update percentage is not: it is frame-rate dependent (the old clock's fault), so ours is per elapsed tick with a time constant, and the correction curve is quintic (below) rather than exponential so velocity and acceleration meet the resumed interpolation too. |
| **RFC 3550 (RTP), appendix A.8, interarrival jitter** (read for this ADR) | `J ← J + (|D| − J)/16`, where `D` is the difference between successive packets' arrival spacing and send spacing. The standard estimator of arrival jitter in ticks/seconds. | **Taken as-is** (gain 1/16 a snapshot), with server ticks for send spacing and local ticks (the client's own elapsed time) for arrival spacing. Loss alone does not raise it (an on-time next snapshot has the right spacing) — see Limits. |
| **Valve Source lag compensation / interpolation** (as recorded in the F8 audit; the wiki pages themselves were bot-blocked when fetched for this ADR, and Riot's Valorant netcode pages returned 404 — no claim here rests on them) | Other players drawn ~100 ms in the past (`cl_interp`), server rewinds exact stored positions to judge shots as seen. | The delay scale matches ours. Creëer's server already rewinds (`world/history.rs`, `reach.rs`); that the judge interpolates linearly between ticks while the client draws Hermite between snapshots is a millimetre-scale disagreement inside the existing 5 cm tolerance — deferred, see Limits and future-improvements. |
| **Unity Netcode for Entities ghost interpolation** (already cited in `client/held.rs`) | Spawns/despawns applied when the interpolation tick reaches them. | Already taken for held messages; unchanged. |

## Decision

One stateful clock per connection (`creeer_net::interp::Playback`, in `interp/clock.rs`), replacing the fixed delay + per-update pull + stateless sample:

1. **Adaptive buffer.** Each new newest snapshot gives one jitter sample `D = (local arrival spacing) − (server tick spacing)`; RFC 3550's estimator (gain 1/16) tracks `|D|`. The delay waited for is `clamp(MIN_DELAY + 2·jitter, 4, 12)` ticks. On a quiet link jitter is 0 and the delay is exactly the old 4 ticks — the local case is unchanged, and a test pins it.
2. **Phase-smoothed target.** The drawn tick's target is `phase + local`, where `phase` takes on an eighth of each arrival's implied phase (`newest − delay − local`). One bunched arrival steps the target by a fraction of a tick, not by the bunch.
3. **Rate-limited, slew-limited clock (time dilation).** The drawn tick advances at `1 + dev` times the local rate, `dev` commanded proportionally to lag error (full ±25 % at 30 ticks of error) and itself slew-limited to 0.002 per elapsed tick (0.12/s). Bursts and delay growth are therefore absorbed as slow-down/speed-up spread over a second or so, never as a step: at 8.5 m/s the clock adds at most ~1 m/s² of acceleration and ~120 m/s³ of jerk when the rate change reverses. Past 30 ticks of error the clock resets onto the packets, as the old one did.
4. **Free run-on, then an eased stop.** Past the newest snapshot a body runs on at full velocity for 4 ticks, then its speed eases to nothing over 12 ticks (smootherstep down: velocity and acceleration both continuous at the joins), stopping 10 ticks' travel out. Brief gaps — the common case — extrapolate exactly as before, with no deceleration at all.
5. **Quintic blend-back.** When snapshots resume past where the clock was extrapolating, the offset, velocity and acceleration differences between the drawn pose and the resumed interpolation at the drawn tick become a quintic Hermite blend to zero over 24 ticks (0.4 s) — position, velocity and acceleration all meet the interpolation continuously. Past 2 m (or 1 rad of turn) the correction is a jump and is drawn at once, as in `predict::Smoothing`. Turning blends by smootherstep only (Limits).

## Measured and rejected

All jerk/acceleration figures are finite differences at one tick per sample on a gliding body at 8.25 m/s (true jerk zero), snapshots every 2 ticks, 6 ticks' latency, arrival jitter −3…+3 ticks, every 17th snapshot lost. "Old" numbers are a Python replica of the pre-change clock and sampler on the same pattern; "new" numbers are the Rust tests through the real `Sender`/`Receiver` (quantised states included).

| Variant | Measured | Verdict |
|---|---|---|
| Old clock (fixed 4 ticks, pull 10 %/update, run-on clamped at 6 ticks) | Max jerk 20,090 m/s³ (p99 18,724), max acceleration 272 m/s² on the jitter pattern; even on a perfect link, jerk 6,475 m/s³ from the per-frame rate steps | Rejected (this ADR replaces it) |
| Exponential ease-out run-on `H(1−e^{−h/H})` instead of free+taper | Decelerates a coasting body from the first tick past the newest snapshot (~85 m/s² at 8.5 m/s immediately): brief, ordinary gaps judder | Rejected; free run-on for 4 ticks, taper only after |
| Target stepping per arrival (no phase smoothing), rate cap only | Jerk ≈ 6,490 m/s³ in the Python prototype: each arrival's spacing error steps the target and flips the commanded rate | Rejected; phase smoothing (⅛/arrival) plus slew |
| Rate slew 0.005/tick (0.3/s) | Jerk ≈ 308 m/s³ (prototype, same pattern) | Rejected for 0.002/tick (0.12/s): jerk ≈ 123 m/s³ prototype, 272 m/s³ in the quantised Rust test with segment artefacts included |
| Smootherstep blend-back (position only) | Stall test acceleration peaked at 562 m/s²: the taper had stopped the body, the resumed interpolation moves it, and the velocity steps in one tick | Rejected for the quintic (offset+velocity+acceleration matched); stall test now peaks at 75 m/s² against the truth's own 50 m/s² reversal peak |
| Gaffer's fixed 150 ms buffer (9 ticks) at all times | Would double the local delay for no benefit on a perfect link | Rejected as a floor; kept as the scale the adaptive cap (12 ticks) sits above |

## Validation

`cargo test -p creeer_net --release` (36 passed), in particular `interp::tests`:

- **Parabola kept:** a thrown crate between snapshots (one lost) stays within 2 mm / 2·10⁻⁴ rad of truth — the old Hermite exactness is unchanged.
- **Quiet link unchanged:** zero jitter measured, delay exactly `MIN_DELAY` (4 ticks), drawn tick at server−4 within 0.75 ticks for 300 settled frames.
- **Jitter + loss:** delay grows past 6 ticks (cap 12), drawn acceleration ≤ 2.91 m/s² and jerk ≤ 272 m/s³ measured (bounds 8 and 500, derived in the test from the slew bound ~120 m/s³ plus quantisation and blend allowances), rate deviation never past ±0.25, lag within [−4, 15] ticks after settling, drawn pose within 0.1 m of truth at the drawn tick, drawn tick never backwards. The old clock measured 20,090 m/s³ on the same pattern.
- **Stall through a reversal:** no frame's travel over 0.45 m (a pop would be metres), acceleration ≤ 75 m/s² and jerk ≤ 1,100 m/s³ measured (bounds 120 / 1,500; the truth itself peaks at 50 m/s² and 316 m/s³ through its cushioned reversal), and after the blend the drawn pose is within 0.02 m of truth.
- **Server integration:** `cargo test -p creeer_server --release -- reach` — 18 passed, including the conditions-link tests (100 ms ± 30 ms jitter, 5 % loss) that play through `Connection`.
- **`cargo xtask fast`:** file-length, fmt and clippy steps pass; the release-test step fails only on the 16 pre-existing `creeer_server` failures listed in LAWS.md's known breaches — each was run on the base commit (`54b279a`) and fails identically there (same list, same messages). No other crate's tests regressed.
- **Local play:** `--play-bench fell --seconds 6` runs as before (tree felled, no frame with no drawn part); GPU "all" p50 7.211 ms on a machine shared with other agents' builds, against the audit's 7.2–7.4 ms in the same conditions.

## Cost

The clock is O(1) per update plus two snapshot-history scans per arrival (already the receiver's shape). The blend reconstruction runs only on arrivals where the clock was extrapolating — rare, and bounded by the entity count. `sample` builds the same pose map as before. No measurable frame cost (`--play-bench fell` above).

## Limits

Deferred items are also in `docs/future-improvements.md` (Networking): the turn blend is smootherstep-only (no angular-velocity matching, so a spin change hidden by a stall can still step angular velocity — positions, which dominate the perceived judder, are matched to acceleration); pure loss with on-time successors does not grow the buffer (covered meanwhile by the free run-on and blend); the server's reach judge still linear-interpolates per-tick history against the client's Hermite draw (millimetres, inside the 5 cm tolerance); and snapshot quantisation (~1 mm) sets a floor under drawn smoothness that no clock can go below.
