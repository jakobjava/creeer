# ADR-00XX: Standing-solid staleness by cached spec bytes; tree/stress views on the shared poses sample

Status: accepted at merge (number assigned by the lead). Source:
`docs/audits/audit-client.md` §m14, item (c) only — the sequel ADR-0094
deferred ("Solid spec hashing in `solid_view.rs` is not in this slice …
a sequel after marks merges"). Scope: client CPU only. No save or protocol
change (base save 32 / protocol 55 unchanged): pure in-process caching,
drawn paint and meshes identical.

## Prior work

- ADR-0094 built the shared per-frame poses sample (`Connection::poses_shared()`
  + `poses_shared_builds()`, `crates/creeer_server/src/client/draw.rs`) and
  migrated the walking-frame callers, explicitly leaving `solid_view`,
  `tree_view` and `stress_view` on the clone API for this sequel. Marks
  (`7c7d80bc`) have since merged, so `solid_view.rs` is free to change.
- The audit's prescribed direction (m14 item 5) was "keys solids by
  (id, spec len/version) instead of rehashing", bench-gated on the
  `fell`/`bridge` play-bench phase timings.
- Codec survey for a usable stamp (this slice's grep evidence):
  `TreeCut` (`crates/creeer_net/src/message/trees.rs:9-16`) is
  `id, z, notches, down, solid: Vec<u8>` — no version/stamp field.
  `SolidSpec`'s encoder (`crates/creeer_sim/src/solid/spec_codec.rs:165-185`)
  writes `shape` first, then material, density, grain, and only then
  `revision: u32`. There is no spec-header version a client can read
  cheaply: reaching `revision` means decoding the variable-size shape and
  material first. The expected case from the brief held — no usable stamp.

## m14(c) — staleness without per-frame hashing

Root cause: `emit_standing_notches` folded `fnv64` over every standing
solid's full spec bytes every frame (`solid_view.rs:87` at base) to decide
whether the cached paint was stale. Spec size grows with cut history, so
per-frame work grew with it (LAWS 11: work independent of cut history).

Fix (`crates/creeer_client/src/solid_view.rs`): `SolidView` keeps
`standing_specs: BTreeMap<u64, Vec<u8>>` — the spec bytes each standing
cache entry was built from, cloned once per rebuild, never per frame.
Per frame, staleness is byte equality (memcmp) of the told spec against
that cache. `CachedSolid.hash` keeps its current meaning — the full
`fnv64`, computed once per rebuild on the stale path only and passed to
`build_cached` as before — so marks and chalk ride the same rebuild and
the drawn paint/meshes are identical. The spec cache entry is removed
with its mesh entry when a tree leaves view. An undecodable spec keeps
the old behaviour exactly (retried next frame; previous paint stands).

A `(id, len)`-only key is **not** sufficient and is rejected below: a
same-length spec change (a mark byte flipped in place, fatter rings at
the same encoded length) must rebuild (LAWS 12). Byte equality catches
every change a hash would, at memcmp cost and with no fold over the bytes
on the unchanged path (the unchanged path is still O(len) for the compare
itself — `Vec<u8>` equality short-circuits at the first differing byte
and, for identical bytes, is a single memcmp, vs the FNV multiply-xor
fold per byte before; the unit pin below asserts the fold count, not the
compare).

`solid_pieces.rs` (replicated entity solids) is deliberately unchanged:
it is outside this slice's whitelist, keeps its per-frame `fnv64` (the
function stays for it), and `build_cached`'s signature is untouched.
Migrating it to the same byte-compare is a follow-up for whoever owns
that file next; nothing here blocks it (`CachedSolid` is unchanged).

## Tree/stress views on the shared poses sample

`tree_view.rs:138` and `stress_view.rs:81` cloned the whole poses map
per frame via `c.poses()`. Both now read `c.poses_shared()` (the
`Arc<BTreeMap<…>>` derefs at the same read sites; values identical).
`draw.rs` is untouched and the clone API `poses()` is unchanged for its
remaining unmigrated callers. Note `poses()` already delegated to the
shared build, so builds-per-stamp was already one — what the migration
removes is the per-caller whole-map clone.

## Measured and rejected

| Experiment | Verdict |
|---|---|
| Key on `(id, spec len)` only | Rejected: `a_same_length_spec_change_rebuilds_the_paint` (fatter rings, identical encoded length, different bytes) must rebuild; a len-only key leaves stale paint. Byte equality is the mechanism. |
| Spec-header stamp (`revision` read from first bytes) | Rejected: no such header exists. `SolidSpec` encodes `shape` first; `revision` sits after shape+material+density+grain (`spec_codec.rs:165-185`), and `TreeCut` carries no stamp. Reaching it costs most of a decode. |
| Hash a prefix / sampled bytes only | Rejected: marks are trailing spec fields (`spec_codec.rs:184`); a prefix hash misses exactly the mark edits that ride this rebuild. |
| Store spec bytes on `CachedSolid` | Rejected for scope: one construction site serves both the standing and entity paths, and the entity path (forbidden file here) would carry an empty, misleading field. The parallel `standing_specs` map keeps the change inside the standing path; entries are inserted/removed with their cache entries. |
| Migrate `solid_pieces.rs` to byte-compare | Not taken: outside the whitelist (fnv64 stays as-is for it). Follow-up candidate, noted above. |

No server-tick change (client-only slice; the LAWS 11 5 ms worst server
tick is untouched).

## Tests (written first, red on base)

New `crates/creeer_client/src/solid_view_hash_tests.rs` (wired beside
`solid_view_tests.rs`, which sits at the 399-line gate), with a
`#[cfg(test)]` counter incremented inside `fnv64` (precedent:
`poses_shared_builds()`):

- `unchanged_solid_specs_are_not_rehashed_per_frame` — red on base for
  the stated reason (frame 2 hashed once: `left: 1, right: 0`); green
  after: zero hashes on frame 2, mesh ids and instance counts identical.
- `a_longer_spec_rebuilds_the_paint` — a laid mark grows the spec by its
  49 bytes; exactly one hash + rebuild, cache hash names the new spec.
- `a_same_length_spec_change_rebuilds_the_paint` — same byte length,
  different bytes; rebuilds. The guard against len-only keying.
- `tree_and_stress_views_share_one_poses_sample` — one stamp consuming
  both views builds ≤1 shared map; shared values equal the clone API's.

Hash-counting tests serialize on a mutex (poison-tolerant) because the
counter is process-wide.

## Bench evidence (`--play-bench <scene> --seconds 12 --gate`, before → after)

Both scenes failed `OWN_GATE = 6.0 ms` worst-own-work before *and* after
on this shared machine, under heavy multi-agent contention (render p50
18–32 ms against the gate's idle-machine 8.6 ms assumption; server and
session spikes in every run, including the base runs): the gate failure
is the machine, not this slice, and is reported as measured. One
standalone rerun each was taken, per the brief.

| scene phase p50 (ms) | fell before | fell after | fell after (rerun) | bridge before | bridge after | bridge after (rerun) |
|---|---|---|---|---|---|---|
| scene | 1.40 | 1.33 | 1.37 | 1.23 | 1.25 | 1.18 |
| own-work worst (gate 6.0) | 23.10 | 20.86 | 41.72 | 56.17 | 43.70 | 81.58 |

`scene` p50 is unchanged within contention noise, as expected: at bench
densities (at most a handful of standing notches) the removed FNV fold
is sub-millisecond; the win is structural — frame work no longer scales
with a solid's cut history — and is proven by the counting tests (zero
hashes on an unchanged frame), where the bench cannot resolve it.
