# ADR-00XX: Item decode is depth-bounded at 64 levels

- **Status:** Accepted (audit-save-net M6 fix; number assigned at merge).
- **Context:** `Item::Piece(piece, inside)` decodes its `inside: Vec<Item>` recursively.
  On the audit base this was `crates/creeer_sim/src/items/codec.rs:170`; on this base
  (save v27/protocol 52, after the g3-metal-pool phase gating in the same file) the
  recursive call is the `Self::Piece(r.get()?, r.get()?)` arm of `Decode for Item`
  (`items/codec.rs`, the arm that reads a piece then its inside list) -- the recursion
  itself is unchanged, only its line moved. A crafted or damaged save nesting pieces
  ~3000 deep (about 38 bytes a level, ~114 KiB of `ITEM` bytes) overflowed a 2 MiB-stack
  thread and aborted the process (`STATUS_STACK_OVERFLOW`, 0xc00000fd) instead of being
  refused. Depth 500 decoded cleanly on the audit base. ADR-0008 promises a damaged save
  is "refused with where, never a crash": this finding broke that promise on the load path
  shared by singleplayer and the dedicated server.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| ADR-0008 (saves: "a damaged one is refused with where, never a crash (tested with cuts and random byte changes)"; decoding checks counts, indices, ranges) | The codec refuses anything no honest writer emits, at the byte where it stops | **Taken.** A too-deep nest is damaged bytes: refusal with the byte position, on the existing `DecodeError` -> `SaveError::Damaged` path. No new error kind |
| `creeer_math::codec::Reader::count` (every count bounded by the bytes left, so a corrupt count never allocates gigabytes) | Bounds breadth and allocation from the wire length | **Taken unchanged for breadth.** Depth needed its own bound because 38 bytes a level buys a whole stack frame a level -- length alone does not bound recursion |
| serde / bincode-style recursive-deserializer practice (depth-limited recursion, e.g. serde_json's 128-level nesting limit for its recursive parser) | A stated nesting cap inside the one recursive decoder; the cap is far above any honest document | **Taken as the pattern, sized to this data:** 64 levels (below). The cap lives in the single `Item`/`Store` decode in `items/codec.rs`, so every caller (saves, built records, inventory messages) gets it with no per-caller copy (LAWS 12) |

## Decision

1. **One bound, inside the codec.** `Decode for Item` and `Decode for Store` decode
   through `decode_item`/`decode_items` in `crates/creeer_sim/src/items/codec.rs`, which
   thread a depth counter through the one recursive step (`Piece` -> its inside list).
   The public `Decode` entry points are unchanged, so no caller changes: `items_from`
   (bodies, pockets, laid) and `built_from` (`BILT` records, whose `Vec<Item>` reaches
   `Item::decode` per element) are both covered by the same bound. Siblings do not
   accumulate depth; only nesting does.
2. **Cap = 64 levels.** The 65th nested item is refused before its tag is read
   (`DecodeError` "an item nested too deeply", which both save entry points already map
   to `SaveError::Damaged`). An empty inside list at level 64 still reads: the cap counts
   items, and an empty list adds none.
3. **Refuse, never clamp** (below). No wire change: the inside list is still written and
   read exactly as a `Vec<Item>` (`Reader::count(1)` plus that many items), so every
   honest save loads bit for bit as before (LAWS 10). No save or protocol version bump:
   the only inputs whose meaning changes are ones that previously aborted the process.
4. **Worst case (LAWS 11).** Decode stack use is bounded by 64 frames times the
   per-level frame cost, however long the file. Work on one nest is bounded by
   64 x per-level cost before refusal; breadth across a file remains bounded by the
   bytes left (`Reader::count`), as before. The guard is an O(1) counter increment a
   level: no allocation change, no tick cost, load-time only.

## Evidence for the cap

- **Honest depth, measured from the writer data.** The shipped kit (`data/kit.ron`)
  has exactly two walled containers: `crate` (0.5 x 0.4 x 0.4 m, wall 0.018 m, inside
  0.464 x 0.364 x 0.364 m) and `load crate` (0.8 x 0.5 x 0.5 m, wall 0.022 m, inside
  0.756 x 0.456 x 0.456 m). A thing goes into a store only if every sorted extent fits
  (`Store::refuses`), so: a crate (0.5 m longest) does **not** fit in a crate's inside
  (0.464 m), a load crate fits in nothing walled, and a crate fits in a load crate.
  The deepest honest nest is therefore load crate -> crate -> stone/bulk: **2 piece
  levels**. Fixture scenes agree (the v10 fixture scene is crate -> stone + sand, and a
  pebble in a clothing pocket: a `Store` layer outside the piece levels). 64 is over
  thirty times the honest maximum.
- **Crash depth, measured.** 3000 levels ~= 114 KiB on a 2 MiB-stack thread:
  `STATUS_STACK_OVERFLOW`, process abort (reproduced as the failing-first test's red
  run, `target/agent-tmp/red.log`). Depth 500 was clean on the audit base. 64 is orders
  of magnitude below the crash and orders above honest use, as the audit prescribed.
- **Regression tests** (`crates/creeer_sim/src/save/items_tests.rs`): a 3000-deep nest
  built byte by byte a level at a time is `Err(SaveError::Damaged(_))` -- and the decode
  thread returns -- through both `items_from` (`ITEM`) and `built_from` (`BILT`); a
  32-deep nest still round-trips byte for byte through `items_from`.

## Why refusal, not clamp

Clamping (reading to depth 64 and silently dropping or truncating the rest) would
invent matter and lose it without a word: the loaded world would differ from the saved
one with no signal, against ADR-0008's "refused with where" and LAWS 10's bit-for-bit
load. No honest writer emits past 2 levels, so refusal costs no honest save anything;
a truncated inventing-load would cost a damaged one its honesty. The existing damaged
error already says where (the byte position in `DecodeError`).

## Measured and rejected

| Experiment | Result |
|---|---|
| Clamp/truncate at the cap and load the rest as empty | Rejected (above): silently alters the world; contradicts ADR-0008. No code written |
| Iterative (explicit-stack) `Item` decoder | Rejected: a second, larger decode path (LAWS 12 wants one path) to admit depths no writer produces; the bounded recursion is a few lines and keeps one frame per level, capped |
| Cap at the audit's crash-adjacent region (hundreds) | Rejected: stack use would still scale with a 2 MiB host thread's frame size (release/debug frames differ); 64 bounds stack by construction at any frame size |
