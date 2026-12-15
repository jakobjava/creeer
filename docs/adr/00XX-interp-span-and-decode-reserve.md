# ADR-00XX — Interpolation span edges and vec decode reservation (audit m8 + m9)

Status: accepted (mechanism audit fix slice; the lead renumbers this file at merge).
Closes `docs/audits/audit-save-net.md` §m8 and §m9. No save or protocol change:
base save 33 / protocol 57 stand (rationale at the end).

## Prior work

- §m8 (proven in the audit, re-verified here with failing-first tests on the
  base): the between-snapshots branch of `sample_at_derivs`
  (`crates/creeer_net/src/interp.rs`) iterated only the later snapshot's
  states. A body absent from the earlier snapshot was drawn with `still(sb)`
  — its later pose, at rest — for the whole span; a body absent from the
  later snapshot vanished from the span's first tick. That contradicts the
  stated rule that a body is drawn from the first snapshot that has it, and
  over a loss gap (burst of dropped baselines, re-acquisition after a stall)
  the pop-in/freeze lasts up to ~0.5 s (LAWS 10: corrections invisible, no
  pops); at the normal 2-tick span it is ≤33 ms.
- §m9 (same audit): `Vec<T>::decode` (`crates/creeer_math/src/codec/impls.rs`)
  decoded `(0..n).map(T::decode).collect()` with `n` from `Reader::count(1)`.
  `count` bounds `n` by the remaining bytes at 1 byte per element, but
  `collect` over a range uses the range's exact size hint and reserves
  `n × size_of::<T>()` bytes up front. A crafted ~1 MB `Inputs` claiming
  ~10^6 inputs (each `AvatarInput` ≈136 bytes in memory) therefore reserved
  ~136 MB per packet before the first element decode failed — repeatable
  pre-Hello denial of service on the host. `read_inputs`
  (`crates/creeer_net/src/message/inputs.rs`) had the same pattern.
- The existing guard in `Reader::count` is the precedent: a count is a sanity
  bound on element number, and anything sized from untrusted input is capped
  by the bytes actually remaining. This slice extends that principle from
  element count to reserved bytes at the two sites below. It is not the last
  count-sized reservation in the codebase: `crates/creeer_net/src/message/
  plastic.rs` (`Plastic::decode`, `count(4)` / `count(2)` / `count(1)`) and
  the stale-id list in `crates/creeer_net/src/snapshot.rs` `Receiver::read`
  (`count(1)`, `Vec::with_capacity(count)`) still reserve from the count,
  bounded there by `count`'s minimum-wire-bytes argument to at most ~8× the
  bytes remaining. Those siblings are tracked but out of scope here (owned
  by the parallel save-net slices); the claim of this slice is scoped to
  `Vec<T>::decode` and `read_inputs`.

## Decision 1 (m8): between two snapshots, draw exactly the earlier snapshot's bodies

The rule, stated once at the branch in `sample_at_derivs`: a body is drawn
from the first snapshot that has it.

- in both snapshots → interpolate as before (`between_derivs`, unchanged);
- only in the later snapshot → absent from samples strictly between the two
  ticks; it first appears at its introducing snapshot's tick;
- only in the earlier snapshot → present strictly between, at its
  earlier-snapshot pose (`still(sa)`), until the later snapshot drops it.

One consequence makes the implementation a single loop: everything drawn in
the span is in the earlier snapshot, so the branch iterates `a.states` and
looks each body up in `b` (interpolate if found, `still(sa)` if not). This
replaces the later-only iteration (LAWS 12: one path, no flag or second
sampler).

Boundary ticks, verified against the existing interp tests (all of which keep
a body in every snapshot, so none of them encode the edge bug, and all pass
unmodified):

- Sample exactly at the newest snapshot: the after-newest branch, unchanged.
- Sample exactly at a snapshot `b` that is not the newest: `b` is the earlier
  snapshot of the next pair at `u = 0`, so the sample is `b` exactly.
- Sample exactly at the earlier snapshot `a` (`u = 0` in this branch): bodies
  in both interpolate to their `a` pose, exactly as before. For edge bodies
  the rule now also applies at this one tick instead of showing the later
  snapshot's set at the earlier tick (a later-only body at its future pose;
  an earlier-only body absent at its own last-but-one tick). That slice was
  the same bug at the span's endpoint; the stated rule — drawn from the
  first snapshot that has it — is now true at every tick of the span,
  endpoints included. Flagged here for the lead's review at merge.

## Decision 2 (m9): the count bounds how many, never how much is reserved

Both decode sites now push-decode into a vector whose initial capacity is

```
min(count, remaining_bytes / max(size_of::<T>(), 1))   elements
```

(`size_of::<AvatarInput>()` in `read_inputs`), so the up-front reservation
in bytes — elements × `size_of::<T>()` — cannot exceed the bytes actually
left to read, however large a crafted count claims. `Reader::remaining()`
supplies the byte count; `count` stays the sanity bound on element number.

For the audit's scenario ([f64; 17], 136 bytes): a 1002-byte packet claiming
1000 elements reserved 1000 × 136 = 136000 bytes (~136× the packet) before;
it now reserves min(1000, 1000/136) = 7 elements = 952 bytes, at most the
bytes left — stronger than the audit's ~2× packet bound, by construction.

Honest packets are unchanged in values and in error cases (elements decode
in the same order, so the first failure is the same `DecodeError` at the
same byte), and honest fixed-size elements (wire size = memory size, e.g.
`Vec<DVec3>`) still reserve exactly their count. Elements smaller on the
wire than in memory grow the vector geometrically as they decode, which is
the standard amortised push cost and is bounded by the decoded data itself.

### Allocator-test disposition (audit's failing-first seam): stopped, per brief decision 4

The audit prescribes a counting test allocator asserting reservation
≤ ~2× packet length. Attempted here with a temporary probe (counting
`GlobalAlloc` wrapper in the codec tests, removed before shipping; never
committed):

- A standalone rustc probe shows a `#[global_allocator]` static in a submodule
  compiles fine — placement is not the blocker.
- In this crate it cannot compile at all: the workspace denies `unsafe_code`
  (`Cargo.toml` lints; the compiler reports `-D unsafe-code` on the
  `unsafe impl`, the `unsafe fn`s and the `unsafe` blocks — 7 errors), and
  every `GlobalAlloc` implementation requires `unsafe`. LAWS 12 (zero
  `unsafe`) overrides the brief, so the wrapper cannot ship even under
  `#[cfg(test)]` without weakening the lint, which is not done.
- It would also have been process-wide for the whole `creeer_math` test
  binary; making the count robust under parallel test execution would need
  thread-attributed counting inside that same unsafe wrapper — moot while
  `unsafe` is banned.

Per decision 4 the sub-item stops here. The fix is instead proven by the
truncated-payload `Err(DecodeError)` test
(`vec_decode_reserves_at_most_the_bytes_left`, with an honest `[f64; 17]`
vector roundtripping in the same test), the honest roundtrip suites staying
green unmodified, and the bound above holding by construction for every
element type.

## Measured and rejected

| Experiment | Result | Why rejected |
|---|---|---|
| Counting global allocator test for the reservation bound (temporary probe in codec tests) | Does not compile in-crate: `-D unsafe-code` rejects the `unsafe impl GlobalAlloc` and its blocks (standalone rustc probe compiles, so placement is fine) | LAWS 12 zero `unsafe` overrides; cannot ship even as `#[cfg(test)]` without weakening the workspace lint. Bound proven by construction instead (see Decision 2). |
| `Vec::new()` with no initial capacity at all | Works, and also satisfies the bound after growth | Rejected for honest traffic: fixed-size element vectors would regrow geometrically instead of reserving their exact count up front as they do today. The bytes-capped capacity keeps honest reservations identical. |

## Perf

Both fixes are allocation/iteration-neutral for honest traffic: m8 iterates
the earlier snapshot instead of the later one (same order of work, same
collect); m9 reserves exactly as before for fixed-size elements. No bench
added — there is no honest-traffic work change to measure; worst-tick budget
(LAWS 11) is unaffected.

## No save / protocol bump

Neither change touches the wire format or any save: honest bytes decode to
identical values, crafted bytes that used to over-reserve now fail with the
same `DecodeError` type, and client sampling is internal. Save 33 /
protocol 57 stand.

## Downstream effect found by the full gate (STOP item for the lead)

`cargo xtask fast` on the final tree passes file-length, banned-words,
dependency-direction, format and clippy, and fails its release-tests step on
exactly one test: `server::reach_tests::
a_falling_crate_predicted_with_her_is_reached_as_it_is`
(`creeer_server`: 337 passed, this 1 failed, 42 ignored). Verified by
checkout comparison: the test passes on base `651d205d` and fails here, so
the failure is this slice's intended behaviour change, not a pre-existing
failure.

Mechanism: the scenario spawns a crate beside the avatar, runs 14 ticks over
the link's 100 ms latency / 30 ms jitter / 5% loss, then reads
`client.poses()[&id]`. At 14 ticks the playback drawn tick still falls in
the gap before the first snapshot containing the crate, so under Decision 1
the crate is correctly not drawn yet; before the fix it was drawn there at
its future pose, which is what the 14-tick timing silently relied on.
Diagnostic (temporary, reverted): with `game.run(40, still)` instead of 14
the whole scenario passes unchanged — aim, reach and server judgement all
hold. Recalibrating that settle time is outside this slice's whitelist
(`crates/creeer_server/src/server/reach_tests.rs` belongs to the server/g3
work), so it is STOP+reported to the lead rather than edited here; no
assertion is weakened by the longer settle, but the change is theirs to make
(or to accept a longer scenario).

## Tests

- m8 failing-first (red on base, green after):
  `a_body_is_not_drawn_before_the_snapshot_that_introduces_it`,
  `a_body_is_not_dropped_before_the_snapshot_that_removes_it`
  (snapshots at ticks 10/30; absent at 20 before introduction, present at 20
  at its tick-10 pose before removal, both versions agreeing at tick 30).
- m9: `vec_decode_reserves_at_most_the_bytes_left` (truncated payload whose
  count equals the bytes left, `[f64; 17]` elements: clean
  `Err("bytes ended early")`; honest vector roundtrips). This test passes on
  the base too — the reservation defect is not observable without an
  allocator, which is exactly the stopped sub-item above.
- All pre-existing interp, codec and inputs tests pass unmodified.
