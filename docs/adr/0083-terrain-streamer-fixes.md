# ADR-0083: Terrain streamer fixes: B1 descent, M5 edit-log scaling, M6 chunk ids

Status: accepted at merge (number assigned by the lead). Source:
`docs/audits/audit-building-terrain.md` §B1, §M5, §M6 on g3. Scope:
`crates/creeer_terrain/**` only. No save or protocol change (save 30 /
protocol 53 unchanged); the chunk id is in-memory/client only.

## Prior work

- The spatial index and its `candidates()` box query, the coarse-chunk
  brush-resolution rule, and the per-edit replacement stamps are prior
  terrain fixes (#8/#9 in `docs/audits/bug-hunt/terrain.md`); this ADR
  removes their three scaling residuals rather than replacing them.
- Share-on-write through `Arc::make_mut` is the standard Rust COW idiom;
  the 64-bit id mix is boost `hash_combine` closed by the murmur3 fmix64
  finalizer (public-domain constants, integer arithmetic only, so ids are
  identical on every platform — LAWS 10).

## B1 — deep or isolated edits drawn where they collide

Root cause: `occupancy()` counted a chunk edited only when
`chunk_edits()` (brush-radius filtered at that level) was non-empty, and
`Edits::affecting` drops brushes under half a cell. A level-3 ancestor
wholly in generated rock over a 0.15 m shaft therefore read `Rock`, the
streamer treated it complete, and never descended to levels 0–1 that
resolve the shaft: collidable but invisible (LAWS 4).

Fix: occupancy is `Mixed` when *any* edit overlaps the chunk box widened
by one cell and its round, radius filter or not — one index query, no
mesh change. Coarse meshes still leave out brushes they cannot resolve
(`coarse_chunks_leave_out_brushes_they_cannot_resolve` unchanged); the
streamer now simply reaches a level that can draw them.

Measured: `a_deep_tunnel_is_drawn_by_the_streamer` (0.15 m shaft, camera
and assert at its 60 m-deep mid-point, `density(mid) > 0`) fails on base
with occupancy `Rock`, passes with a drawn chunk containing the
mid-point at level ≤ 1. The 0.4 m fill 100 m up behaves identically
(base `Air`).

## M5 — edit cost independent of total history

(a) Snapshot clone per blow. The first density call after each version
bump deep-cloned the whole log plus index. The live log is now
`RwLock<Arc<Edits>>` mutated share-on-write (`Arc::make_mut`); the
thread-local density cache holds a `Weak` gated by version, so a blow
normally clones nothing (a clone happens only if a query on another
thread holds the snapshot that instant, bounded by that query's local
edits). `Terrain::edits()` returns a small guard dereferencing to
`Edits`, so server/client callers (save clone, log slices) compile
unchanged. Measured (`density_after_one_blow_does_not_clone_the_log`,
50,000 far edits spread over ~20 km of index cells): blow+density
7.6441 ms → 0.0008 ms per blow, young log 0.0015 → 0.0010 ms.

(b) Whole-log scans per coarse chunk. One chunk build asked the index
about six times (occupancy, samples, two level fields, bands, sky
gate), and `candidates()` fell back to every id for coarse boxes. A
build now fetches one raw edit window per chunk — memoised per terrain,
version and key on the building thread — and filters it per view
(own/coarse/sample/bands/gate), exactly reproducing `affecting` per
level. `candidates()` picks the cheapest complete strategy per query:
enumerate box cells, walk occupied cells, or all ids. Measured
(`mesh_chunk_cost_does_not_grow_with_far_edits`, level-9 chunk):
chunk_edits 0.1714 ms → 0.0000 ms with 50,000 far edits; whole
`mesh_chunk` 7.68 ms (empty 6.76) → 6.80 ms (empty 6.82).

(c) Prefix scan per client tick. `replaced_since(seq, told)` scanned
every stamp up to `told` on every call. `Edits` now journals recent
replacements as (sequence, id), retained to 8,192 entries; an ask
inside the window answers from the tail since `seq` (empty in O(1) for
an up-to-date client), older asks fall back to the stamp scan.
`replaced_since_matches_a_scan_of_the_stamps` mirrors the stamps over
40,000 replacements. Measured: up-to-date call at 50,000 edits
0.02029 ms → 0.00000 ms.

## M6 — chunk ids past a thousand kilometres

Root cause: 19 bits per coordinate wrapped every 2,097,152 m at level
0; ±262,144 and 0/+524,288 chunk positions aliased onto one GPU slot on
any planet over ~1,049 km radius. A wider split cannot fit: 5 level
bits leave under 20 per coordinate (needed: 22 for a 7,000 km giant),
so the id is now a 64-bit hash mix of level and position over the full
i32 range — collision probability ~n²/2⁶⁵ for the chunks a planet can
show, and no aliasing band. `chunk_ids_stay_unique_past_a_thousand_kilometres`
checks the audit pairs, a ±1,750,000-chunk sweep on every axis at
levels 0/1/3/9/18, and 2,000 km / 7,000 km antipodes.

## Measured and rejected

| Experiment | Verdict |
|---|---|
| Persistent chunked log for O(1) snapshots | Rejected: `Edits::log() -> &[Edit]` is consumed by server/client code outside this slice's whitelist; a chunked log cannot hand back one contiguous slice. |
| Plain read-lock per density query (drop the snapshot) | Rejected: gives up the lock-free hot path the thread-local snapshot exists for; share-on-write keeps it at the same blow cost. |
| Unbounded replacement journal | Rejected: memory grew per replacement (the original #8 defect); the 8,192-entry cap plus stamp-scan fallback keeps the common case O(since) with bounded retention. |
