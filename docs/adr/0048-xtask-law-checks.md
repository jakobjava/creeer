# ADR-0048: LAWS.md enforced by `cargo xtask` (banned words, dependency direction, line report, made-up-material test)

- **Status:** Accepted (agent/xtask-checks, 2026-12-10; implements LAWS.md laws 2, 7 and 12's "Checked by" lines).
- **Context:** LAWS.md (accepted 2026-12-10) requires four mechanical checks in `cargo xtask`: law 7's banned-words check on identifiers in the simulation/server crates, law 12's crate dependency direction and line-count report, and law 2's made-up-material test. None existed; the tree carried the very names law 7 bans (`try_limb_or_buck_crowned`, `world/felling.rs`, the `lumberjack`/`quarry` play scenes) and hardcoded material parameters in `solid/work.rs`.
- **Builds on:** ADR-0018 (data packs merge by id/name — the made-up-material pack is a pack), ADR-0046 (one physical interaction path the invented materials must drive unchanged), ADR-0031/0032 (species and rock data tables the test exercises).
- **Evidence:** `xtask/src/banned.rs` + `banned/scan.rs`, `xtask/src/deps.rs`, `xtask/src/loc.rs`, `xtask/banned-words-allowlist.txt`, `tests/packs/law2/invented/`, `crates/creeer_sim/src/law2_tests.rs`.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| **Clippy `disallowed-types` / `disallowed-methods`** (clippy.toml name lists) | Bans named types/methods by exact name in lint config. | **Adapted.** The name-list idea, but law 7 bans *word parts in any identifier* (`fell_tree`, `Felling`, `try_limb_or_buck_crowned`), which exact-name lists cannot express; our matcher splits snake/camel humps and strips the verbs' ordinary inflections (doubled consonant, dropped 'e'), with `river` excepted by name. Comments, strings and data files are allowed, so the scanner blanks them (including raw strings and escaped char literals) before reading identifiers. |
| **ESLint `id-blacklist` / `id-match`** | Regex bans on identifier names, commonly substring/regex matching. | **Rejected the substring form.** Measured against this tree: substring `fell`/`rive` would flag `fellow` and `river`; word-part matching with the inflection rules flags neither, and long stems (5+ letters) also match as compound prefixes (`lumberjack`). |
| **`syn` (full Rust AST parsing)** | Exact declaration/use extraction from a real parser. | **Rejected for xtask.** It would add a proc-macro dependency and its compile cost to the gate for no measured gain: an independent Python survey of the tree found the same hits as the shipped scanner except four `lumberjack` compounds the prefix rule exists to catch (118 vs 114). The hand scanner's edge cases (nested block comments, raw strings, byte/C strings, char literals vs lifetimes) are unit-tested. |
| **`cargo metadata` / cargo-deny graph checks; Python import-linter contracts; Bazel layering** | Dependency rules checked over the resolved package graph or layer declarations. | **Adapted, manifest-first.** The rule is about what a *manifest may declare* (including dev/build/target tables cargo metadata also reports, but only after full resolution). Reading the six `Cargo.toml` files directly is instant, needs no resolution, and catches a renamed dependency (`alias = { package = "creeer_net" }`) that a name grep would miss. Today the check passes: no simulation crate depends on server/client/render/ui/audio/net in any table. |
| **tokei / `git diff --numstat`** | tokei counts code lines per language; numstat gives added/deleted lines per file between refs. | **Adapted.** `cargo xtask loc [--since <ref>]` counts `.rs`/`.wgsl` lines per crate from the working tree and takes the change since `<ref>` from one `git diff --numstat` (plus untracked files counted whole), instead of a `git show` per file (thousands of processes). Checked against HEAD on this branch: `xtask +1186`, every other crate `+0`. |

## Decision

1. **Banned words** (`cargo xtask banned-words`, in `fast`/`ci`; `--list` prints every hit in allowlist format). The ten activity words (fell, buck, limb, knap, lumber, carve, chop, rive, quarry, debark) are rejected as word parts of any identifier in creeer_sim, creeer_server, creeer_physics and creeer_building. Today's 118 identifiers are recorded debt in `xtask/banned-words-allowlist.txt` (sim 30, server 77, building 11, physics 0), every line to delete in wave 3; the check fails on a new identifier *and* on a stale allowlist line, so the debt can only shrink.
2. **Dependency direction** (`cargo xtask deps`, in `fast`/`ci`). creeer_sim, creeer_physics (the solver crate), creeer_building, creeer_terrain, creeer_materials and creeer_math must not depend on creeer_server, creeer_client, creeer_render, creeer_ui, creeer_audio or creeer_net — in normal, dev, build or target-specific tables, renamed packages resolved.
3. **Line-count report** (`cargo xtask loc [--since <ref>]`, law 12): per-crate `.rs`/`.wgsl` lines now, and at `<ref>` with the change, so a growing branch says where and how much.
4. **Made-up-material test** (law 2): `tests/packs/law2/invented` is a data pack with an invented wood (`invented_wood`, across-grain 6.8 MPa against spruce's 1.8, density 950 kg/m³), an invented stone (engineering data and a terrain rock of its own mineral fractions: density 2585 kg/m³, hardness 8.2 GPa, strength 175 MPa, fracture energy 38 J/m²) and a species grown from the wood. `crates/creeer_sim/src/law2_tests.rs` loads them through the ordinary loaders and drives `plan_cut` (wedge notch, grain cleave, bark peel, saw kerf, stone chip), applies cuts, and runs the plastic section check — all finite, all responding to the invented numbers (the same blow cuts spruce deeper than the invented wood; the hardness gate sits at the invented stone's 8.2 GPa). The pack sits in its own `tests/packs/law2/` directory, opened explicitly, so the example pack's exact-count fixture tests are untouched.
5. **LAWS.md text unchanged**: laws 2, 7 and 12 already name these checks; implementing them needed no rewording.

## Measured and rejected

| Variant | Measured | Verdict |
|---|---|---|
| Substring matching for banned words | Flags `fellow`, `river`, `bucket`-shaped names that are not the activities | Rejected; word-part + inflection matching (above), `river` excepted by name |
| `syn` AST extraction in xtask | New heavy dependency for the gate; independent survey agrees with the scanner on all but the 4 intended prefix compounds | Rejected |
| `cargo metadata` graph for dependency direction | Needs full workspace resolution inside the fast gate; misses nothing the manifest read catches, including dev/build/target tables | Rejected; manifests read directly |
| Invented materials added to the example pack (`tests/packs/example`) | Breaks `content_tests`' exact counts (materials 15, rocks +1, species 4) that pin the example mod's shape | Rejected; separate `tests/packs/law2/` pack opened only by the law-2 test |
| `git show` per file for `loc --since` | ~1,500 file processes per report | Rejected; `git diff --numstat` + untracked counted whole (validated against HEAD) |

## Validation

- `cargo xtask banned-words`: ok with 118 allowlisted entries; a probe identifier is rejected and a stale line is rejected (unit tests cover the scanner, inflection table, allowlist parsing).
- `cargo xtask deps`: ok (no violations today). Unit tests cover workspace/dotted keys, dev/build/target tables, dotted dep headers, renamed packages, multiline tables and comments.
- `cargo xtask loc --since HEAD`: xtask `+1186` (this ADR's checks), all other crates zero; `--since=<ref>` and a bad ref behave (usage error, exit 1).
- `cargo test -p creeer_sim --release law2`: 3 passed, 2 ignored. The ignored two are proven live debts, run with `--ignored` they fail for the stated reasons: (1) `WorkMaterial::wood` hardcodes hardness 3.5e7 Pa and `cleave = 8% of across` — wood data has no hardness/cleavage field, so invented hardness cannot reach `plan_cut`; (2) `plan_cut`'s stone branch spends only compressive strength — a rock's `fracture_energy` (38 J/m² in the test pack) never reaches it, so two stones differing only there plan identical chips. Both are in `docs/future-improvements.md`.

## Limits

The banned-words matcher is morphological, not semantic: `Limb` (a body part in the character code) is allowlisted debt like any other, and a compound it cannot split (`lumberjack`) is caught only by the 5+-letter prefix rule. The dependency parser is line-based TOML, not a full parser: it tracks sections, dotted keys and renamed packages, and unit tests pin those shapes; exotic TOML (arrays of tables for dependencies do not exist) is out of scope. `loc --since` trusts `git diff` against the working tree, unstaged changes included.
