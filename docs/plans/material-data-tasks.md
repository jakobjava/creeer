# Material behaviour as data — Group C split into safe agent tasks

Scope: audit Group C ("Material law as complete data") from
`docs/audits/audit-special-cases.md` (branch `agent/audit-special-cases`, Groups section):
rows **18, 29, 31, 32, 33, 36, 37, 38, 39, 40, 41, 45, 52, 53, 61**, plus the parts of
**26, 27, 57** that Group C claims. Goal (LAWS law 2): every per-material/per-kind number
now in code becomes a pack-data field; a missing field is a load error, never a
spruce/steel default; the made-up-material test (`crates/creeer_sim/src/law2_tests.rs`,
pack `tests/packs/law2/`) covers it.

Base for all line numbers: this branch's tip at planning time, `c24d1d54` on `g3`.
Every constant below was re-grepped on that revision (the audit was written against an
older base; where a row has partly landed since, that is stated). Docs only — no code
changes in this plan.

## Schema patterns every task must reuse (do not invent new ones)

1. **Engineering law rows.** `crates/creeer_materials/src/law.rs`: `MatterLaw` (runtime,
   `Copy`) ← `LawDef` (`#[serde(deny_unknown_fields)]`, unit strings parsed with
   `parse_as`, e.g. `f_c_perp: String` carrying `"1.8 MPa"`) ← `data/materials/engineering.ron`
   `law: (...)` blocks. Validation: `MatterLaw::check()` (positive list, ranges) called
   from `engineering::check()`. New law fields follow this exactly: `String` with a
   `Dimension` for unit-bearing quantities, bare `f64` only for dimensionless shares
   (precedent: `saw_rip_factor`, `restitution`), positive/range check in `check()`.
2. **Terrain-rock synthesis ratios.** `data/rocklaw.ron` →
   `crates/creeer_materials/src/law.rs` `RockLaw`/`RockLawDef` (bare floats + `sources`
   string, positive checks) → `crates/creeer_sim/src/items/kit_law.rs` `rock_law()`.
   Synthesised laws must fill every new `MatterLaw` field from these pack ratios.
3. **Pair tables.** `crates/creeer_materials/src/friction.rs` `FrictionTable`
   (`data/friction.ron`, explicit pair wins, else geometric mean of self values;
   validator `crates/creeer_sim/src/content/materials.rs` requires a self pair per
   material). Loader merges packs via `creeer_data::Data`.
4. **Fuel reactions.** `crates/creeer_materials/src/reaction.rs` `Reaction`/`ReactionDef`
   (already per-material: heating values, `oxidation: (a, beta, Ea-string)`, char yields;
   `check()` refuses NaN/out-of-range). New kinetics fields mirror the oxidation triple.
5. **Flora.** `crates/creeer_sim/src/trees/species.rs` `SpeciesDef`/`Crown`/`Growth`
   (`deny_unknown_fields`, range checks in `load()`), `trees/form.rs` `TreeForm`,
   data in `data/flora/trees.ron`.
6. **Validator + made-up-material test.** `creeer_tools validate` path builds materials
   the same way as the game (`crates/creeer_sim/src/content/materials.rs`). Law-2 pack:
   `tests/packs/law2/` (invented wood/stone/species). Each task below names the test
   that must prove the invented material states the new field and behaves differently
   because of it. A test that only checks "loads" is not enough where behaviour is claimed.

Universal rules for every task: new fields are **required** (no `#[serde(default)]`)
unless the row spec says otherwise; shipped packs gain the field in the same commit
(deny-unknown makes a missing field a loud load error — that is the point); values
copied from today's code constants keep behaviour identical in the first commit, so
any behaviour test that moves must be justified from first principles, per `00-rules.md`.

## Explicitly out of scope (Group A/B will delete it — do not touch, do not pre-fix)

- `crates/creeer_sim/src/trees/chop.rs` whole file (`FRICTION`, `OPENING`, `Cut`):
  deleted by W3-8 after W3-7 (`docs/plans/W3-8-legacy-delete.md` §2). Row 31's chop
  constant and row 19 are therefore **skipped**, not tasked (see row 31).
- `try_limb_or_buck_crowned`, `bucks`/`limbing` ledgers, `fell()`/`release_hinges`,
  `trees::Part`/`grow_part`: deleted by Groups A/B (W3-7→W3-9). Row 38's
  `felling.rs` chip site is skipped for the same reason.
- `WorkKind` labels (row 17, Group B): sizing tasks below keep returning today's
  kinds; deleting the enum is Group B's job, not a data task's.
- Wedge notch geometry clamps (row 35: `half_angle`/`half_width`/depth cap in
  `sizing.rs:258-278`): Group B sizing rework owns these. The bite/flake tasks touch
  only the glance-off and brittle-chip branches of the same file.

---

## Per-row specifications

### Row 18 — grainless = brittle-rock proxy (`grain.is_none()` branches on material class)

Audit: `solid/work/sizing.rs:87`, `making.rs:32`, `heat_state.rs:242`.

Exact constants/logic today (verified):

- `crates/creeer_sim/src/solid/work/sizing.rs:87`:
  `if solid.grain.is_none() {` → hardness gate `:88-90`
  (`CHIP_HARDNESS_RATIO`, `"too soft to chip this stone"`) and the conchoidal flake plan
  `:98-121` (`FaceSurface::Flaked`). Auger branch also keys on it:
  `sizing.rs:57` `if solid.grain.is_none() && c.hardness_pa < 0.75 * law.hardness`,
  surface tag `:74-78` (`Split` vs `Natural`).
- `crates/creeer_sim/src/making.rs:32`: `if solid.grain.is_some() { return None; }`
  in `edge_of` — a grainless solid is assumed knappable stone.
- `crates/creeer_sim/src/heat_state.rs:242-247`:
  `let shape = if solid.grain.is_some() { Shape::Cylinder(...) } else { Shape::Sphere(...) }`
  for still-air convection.

Target data/fields: **no new pack field required** — the branch must read numbers the
law already carries (`g_split`, `yield_strength`, `elongation`, `e_par`, `grain_size`).
Ductile-vs-brittle criterion (Griffith, first principles): a crack runs before bulk
yield when the fracture stress `σ_f ≈ sqrt(E·G_c / (π·a))` (a = `grain_size`, or a
stated flaw scale where absent) is below `yield_strength`; yielding first means
dent/flow. `elongation == 0` with `g_split > 0` is brittle by construction on shipped
rows — the task must print this criterion on the shipped laws (chert/granite brittle,
steels/copper ductile, woods fibrous) before coding it, and state what an invented
isotropic ductile material (law2 pack) must do: dent, not flake.
Convection shape: from slenderness (bounds aspect ratio: long thin → cylinder,
compact → sphere), no material data involved.

Schema change: none. Consumer change: `sizing.rs` (brittle branch gate + auger gate),
`making.rs` `edge_of` (takes the law or a brittle verdict; callers `piece_of` and
server making paths updated), `heat_state.rs` (shape from aspect).
Test: law2 isotropic invented material with `elongation > 0` dents under a blunt blow
(no `Flaked` scar) while invented stone flakes; convection test with a grainless rod
uses cylinder shape (heat_state tests). Size: **M**. After T03 (same sizing file).

### Row 26 (part) — chem branches on species name; closed code tables

Audit: `creeer_chem/src/real.rs:215`, `transport.rs:80`, tables at `real.rs:37`,
`transport.rs:20`.

Exact constants today (verified):

- `crates/creeer_chem/src/real.rs:37`: `pub const SUBSTANCES: [Critical; 12]`
  (first row `:39` `gas: "H2O"`, tc 647.096 K, pc 22.064e6 Pa, …).
- `real.rs:189`: `SUBSTANCES.iter().find(|c| c.gas == gas)` (name lookup);
  `real.rs:215`: `if self.gas == "H2O" { return Some(molar_mass / water_density(t)); }`.
- `crates/creeer_chem/src/transport.rs:20`:
  `pub const LENNARD_JONES: [(&str, f64, f64); 14]` (`:34` `("H2O", 2.605, 572.4)`);
  `transport.rs:80`: `if s.name == "H2O" { … }`; `:83` name lookup by `s.name`.

Target data file: **new `data/chemistry/real.ron`** (sidecar; the generated NASA
`species.ron` — 1798 rows, `creeer_materials/src/species.rs` `SpeciesDef` — is not
hand-edited). Fields per species row: `critical_t` (K string), `critical_p` (Pa string),
`acentric`, `polar_a`, `polar_b`, `virial: bool`, `rackett_z`, `density_298`
(kg/m³), `lj_sigma` (m), `lj_epsilon_k` (K), `liquid_curve: Option<…>` for the water
saturated-density/viscosity correlations (curve rows as data, replacing the
`water_density`/`steam_viscosity` code paths).

Schema change: `creeer_materials::species::Species` gains the fields as `Option`s
(most NASA species state none — `None` means ideal-gas/no-liquid, today's behaviour
for unlisted species); `SpeciesDef` gains `#[serde(default)]` options **only here**
(the sidecar, keyed by species name in data, carries the 12+14 shipped rows).
`real.rs`/`transport.rs` read fields; both name comparisons deleted. Loader: chem
reads the sidecar through `creeer_data::Data` (add the dep) merged by species name.
Test: invented species in a chem test pack states LJ + critical data and gets
non-ideal viscosity/virial with no code change; existing `transport_tests`/
`vle_tests` numbers unchanged (same shipped values from data). Size: **M**.

### Row 27 (part) — thermal fluid is a two-variant code enum

Audit: `creeer_thermal/src/fluid.rs:23`, tables `:63,93`.

Exact constants today (verified):

- `crates/creeer_thermal/src/fluid.rs:23-28`: `pub enum Medium { Air, Water }`.
- `fluid.rs:63`: `const AIR: [(f64, f64, f64, f64); 19]` (Incropera A.4).
- `fluid.rs:93`: `const WATER: [WaterRow; 22]` (Incropera A.6).
- Module doc `fluid.rs:11-12` admits the species database does not exist yet.

Target data file: **new `data/thermal/fluids.ron`**. Row shape (serde enum on `kind`):
`gas: (molar_mass_kg_mol, table: [(T_K, mu_Pa_s, k_W_mK, cp_J_kgK)])` — density from
ideal gas at state, as today — and `liquid: (table: [(T_K, rho, cp, mu, k, beta)])`,
exactly today's two table shapes as data. A third fluid is a new row.

Schema change: `creeer_thermal` gains a `creeer_data` dependency (leaf crate; check
no cycle — `creeer_data` depends on neither) and `FluidTable::from_data`;
`Medium` becomes a table id (`String`/index into the loaded table); `Medium::at`
looks the row up. Call sites (`heat_state.rs` still-air/water links) pass pack ids.
Test: pack with a third invented fluid row convects with its stated properties;
shipped air/water numbers bit-identical (existing thermal tests). Size: **M**.

### Row 29 — silent steel/concrete surface defaults in physics

Audit: `world/body.rs:71,96`, `world/surface.rs:28`, `STEEL_S235` duplication.

Exact constants today (verified):

- `crates/creeer_physics/src/world/surface.rs:28`:
  `pub const STEEL: Self = Self::new(210.0e9, 0.3);` `:30` ALUMINIUM
  `Self::new(69.0e9, 0.33)`, `:32` CONCRETE `Self::new(30.0e9, 0.2)`, `:34` ROCK
  `Self::new(50.0e9, 0.25)`, `:36` RUBBER `Self::new(7.0e6, 0.49)`.
- `crates/creeer_physics/src/world/body.rs:71`:
  `.map_or(Surface::STEEL, |e| Surface::of(&e.material))` (empty structure → steel);
  `body.rs:96`: `surface: Surface::STEEL,` in `Body::new`. Contrast the crate's own
  policy two fields up (`body.rs:19-25`): friction/restitution are zero-until-tagged
  because "a body without material data is a validator error, not a silent default".
- `crates/creeer_physics/src/world/mod.rs:147`: `static_surface: Surface::CONCRETE,`
  in `World::new` (friction/restitution at `:145-146` are 0.0 until tagged — surface
  is the inconsistent one).
- `crates/creeer_physics/src/structure/section.rs:108` `pub const STEEL_S235`
  (210e9/80.8e9/7850/235e6…) and `:130` `ALUMINIUM_6061_T6` duplicate the pack rows
  `steel_s235`/`aluminium_6061_t6` in `data/materials/engineering.ron`, held equal
  only by tests (`docs/future-improvements.md:412` tracks the S235 half).

Target data: no new material numbers for bodies — `Surface::of(&Material)` already
derives (E, ν=E/2G−1 capped) from a member's material, and `Densities::tag`
(`kit_law.rs:122-130`) already stamps friction/restitution from pack data at spawn.
Ground needs per-ground (E, ν): the primary target is `data/geology/rocks.ron` loose
and solid rows gaining `surface_modulus` (Pa string) + `surface_poisson`, required by
the validator for every rock usable as ground. Per-ground modulus numbers already
exist for sound in `data/sound/grounds.ron` (soil 20 MPa, mud 5, gravel 150,
regolith 30 — material-data audit §11); the task cites or migrates those values into
the geology rows so sound and contact stop carrying two truths (decider states which
file wins in the commit; do not leave both populated).

Schema/consumer change: `Body::new`/`rigid`/`rigid_with` require an explicit
`Surface` (compile error = the untagged-body error, matching friction policy);
`World::new(dt, static_surface)` likewise. Production tagging: `Densities::tag`
extended to set `body.surface` from the material row; `apply_ground` extended to set
`static_surface` from the ground row. The five surface consts and the two section
consts are deleted from production code; tests/benches that used them construct
`Surface::new(210.0e9, 0.3)` explicitly (test data, not a production default) or
build from the reference pack. Mechanical churn: ~100 `World::new` test sites —
budget for it, do not hide it in a "small" commit.

Test: untagged body/world cannot be built in production paths (compile-level);
invented material's E/ν from its pack row drives its contact modulus (physics test
with law2-style row); ground surface follows the pack's ground row (change row →
contact stiffness changes). Size: **M** (churn-heavy, logic small). Disjoint from
`agent/core-joints` (which touches `world/joint/*`, `world/tgs/*` only).

### Row 31 — four disagreeing friction literals (chop site skipped: Group A/B deletes it)

Audit: `trees/chop.rs:25`, `making.rs:95`, `character.rs:70`, `ragdoll.rs:113`.
Already tracked in `docs/future-improvements.md:55`.

Exact constants today (verified):

- `crates/creeer_sim/src/trees/chop.rs:25`: `pub const FRICTION: f64 = 0.3;`
  used `:43`. **Skipped**: W3-8 deletes this file (see Out of scope).
- `crates/creeer_sim/src/making.rs:95`: `const FRICTION: f64 = 0.5;`
  used `:163`: `let lashed = 2.0 * wraps * tension * FRICTION;` in `bind_split`.
  The building lashing path already reads data: `data/fasteners.ron:47`
  `friction: 0.4` for `bast_lashing`; `data/friction.ron:20` gives
  `spruce_bast`/`spruce_bast` μ=0.5 and `:44-47` wood self pairs μ=0.5 — the bind
  clamp is bast-on-wood, a pair nobody states.
- `crates/creeer_sim/src/character.rs:70`: `const BOOTS: f64 = 0.9;`
  used `:119` (`body.friction = BOOTS`) and `:277` (`BOOTS.min(…)` walking cap).
- `crates/creeer_sim/src/character/ragdoll.rs:113`: `const FRICTION: f64 = 0.8;`
  used `:226` (`b.friction = FRICTION`).

Target data: `data/friction.ron` explicit pairs `(spruce_bast, spruce_green)` etc.
μ=0.4 (matching `fasteners.ron`'s lashing clamp, so hand-bound and catalogue-bound
lashings agree — the 0.5-vs-0.4 contradiction in the material-data audit headline 4).
`bind_split` gains the resolved pair value as a parameter (server making code passes
`densities.friction(binding_material, haft_material)`; missing pair = error at bind
setup, consistent with `FrictionTable` geometric-mean fallback documented in
`friction.rs:120-128`).

Blocked sub-items (stated honestly, not silently dropped): BOOTS and ragdoll friction
have no material ids to pair against (no rubber/cloth engineering rows exist;
`docs/future-improvements.md:55`). Task T01 covers `making.rs` only; character/ragdoll
stay `#[allow]`-documented debt until a wearables-materials data task creates sole/
garment rows (prerequisite noted in T01, not hidden).

Test: hand-bound hold strength changes when the pack pair changes (making test with
two friction packs); validator still requires self pairs. Size: **S** (making only).

### Row 32 — bark peel ignores the bark law that already exists

Audit: `solid/work.rs:92`, `sizing.rs:177`, `making.rs:92`, `contact_work.rs:325`.

Exact constants today (verified):

- `crates/creeer_sim/src/solid/work.rs:92`:
  `pub const BARK_PEEL_DEPTH: f64 = 0.004;`
- `crates/creeer_sim/src/solid/work/sizing.rs:177`:
  `if hit.surface == FaceSurface::Bark && aim.dot(hit.normal).abs() < 0.42 {`
  `:178`: `let radius = (wedge.length * 1.6).clamp(0.10, 0.28);` `:184`:
  `depth: BARK_PEEL_DEPTH`. Peel is wedge-only (`:155-157` blunt profile refuses:
  `"it only bruised the bark: nothing sharp"`).
- Law data exists but is dead in sim: `crates/creeer_materials/src/law.rs:83`
  `bark_thickness: Option<f64>`, `:87` `bark_separation: Option<f64>`, validated
  `:282-299`; row id `Material::bark_material`
  (`crates/creeer_materials/src/engineering.rs:125`), joined check `:380-387`,
  table check `crates/creeer_materials/src/table.rs:66-86`. Shipped rows state all
  (`engineering.ron` spruce/pine/birch/oak `bark_material: Some(…)` at `:705,764,822,891`).
  No sim consumer reads `bark_thickness`/`bark_separation` (grep: tests only).
- `crates/creeer_sim/src/making.rs:92`: `pub const BARK: f64 = 0.0015;`
  (hand-strip thickness in `strip()`, `:99-120`).
- `crates/creeer_server/src/world/contact_work.rs:324-335` `lay_bark_strip`:
  bast name hard-coded `let bast_name = "spruce_bast";` (`:325`, `_wood` param
  ignored), density fallback `.unwrap_or(450.0)` (`:331`), `let width = 0.07;`
  (`:333`), thickness from `making::BARK` (`:334`).

Target data: **no new fields** — consume `law.bark_thickness` (peel depth),
`law.bark_separation` (peel when tangential work per area exceeds it; the 0.42 angle
trigger becomes the work test), `Material::bark_material` (laid strip species, via
the solid's material row). Hand strip (`making::strip`) takes thickness from the
branch material's law (signature gains the law/value; server caller passes it).
Strip width from removed volume ÷ (length × thickness) geometry, not 0.07.

Schema change: none. Consumer change: `sizing.rs` peel branch (incl. tangential
blunt peel — blunt profile on bark peels when the work test passes; square-on blow
still only bruises), `work.rs` (delete `BARK_PEEL_DEPTH`), `making.rs` `strip()`,
`contact_work.rs` `lay_bark_strip` (species from row, density error if row missing —
delete the 450.0 fallback).

Test: **the red tests on `agent/g3-peel-species` are the contract** — do not rewrite
them to pass: `crates/creeer_sim/src/solid/work_tests5.rs` (spruce 8 mm vs oak 20 mm
peel depth, tangential blunt peels, square blunt bruises, no-law peels nothing) and
`crates/creeer_server/src/world/contact_work_peel_tests.rs` (strip is the stem
species' bast, mass-exact to 1e-9 kg). Plus law2: invented wood's bark thickness
drives its peel depth. Size: **M**. **After `agent/g3-peel-species` merges** (it owns
the red tests; implementing against them on this base is the task) **and after
`agent/w3-crowned-solid`** (`contact_work.rs` heavily changed there).

### Row 33 — directional bite resistance as code constants

Audit: `solid/work/calibration.rs:39`.

Exact constants today (verified):

- `crates/creeer_sim/src/solid/work/calibration.rs:39`:
  `pub const BITE_ACROSS: f64 = 1.84;` `:43`: `pub const BITE_WITH_GRAIN: f64 = 2.45;`
  (both FITTED to spruce glance thresholds, comments `:30-43`).
- Consumer `sizing.rs:191-196`: bite selected by `cleave_orientation`, added to pair
  friction in the glance-off test.

Target data file: `data/materials/engineering.ron` law blocks.
Fields: `bite_across: f64`, `bite_with_grain: f64` (dimensionless, added to μ as
today). Shipped woods start at today's fitted values with the calibration source
cited in-file; non-wood rows state researched/estimated values with sources (the
wedge glance path only fires on grained solids today, but the field is required on
every row — missing = load error, per pattern 1). Synthesised rocks fill from new
`rocklaw.ron` fields `bite_across`/`bite_with_grain` (bare floats, pattern 2).

Schema change: `MatterLaw` + `LawDef` fields; `check()` positive list gains both;
`RockLaw`/`RockLawDef` + `kit_law.rs` synthesis fill them; `calibration.rs` consts
deleted (process constants `SEVER_PRESSURE_RATIO`/`BLOW_TRANSFER`/`FRACTURE_SHARE`
stay code — they are process, not material, per the file's own header).
Test: law2 invented wood with different bite values glances at a different angle
(threshold from `tanθ = μ + bite/m_r` computed in-test); spruce behaviour unchanged.
Size: **S** alone; tasked together with row 36 (T03) since both rewrite the same two
branches — combined **M**. Sequential with T02/T04 (same `sizing.rs`).

### Row 36 — brittle-chip flake geometry fitted to chert, in code

Audit: `sizing.rs:98`, `calibration.rs:54,63`. Marked *unsure* in the audit for
empirical crack geometry; the Law-2 objection is chert's values living in code.

Exact constants today (verified), all in `crates/creeer_sim/src/solid/work/sizing.rs`:

- `:98`: `let mut flake = (CRACK_SHARE * c.energy_j / law.g_split.max(1.0) / 1.6).sqrt();`
  (1.6 = two faces of L × 0.8L).
- `:102`: cap `0.6 * ext.max_element()`; `:103-106` swept-volume cap `vol / 3.0`.
- `:107`: `let thick = 0.2 * flake;` `:108`: plane tilt
  `(into + across_edge * 0.55).normalize()`; `:109`: offset `thick * 0.4`;
  `:110`: span via `CHIP_EXTENT_FACTOR`.
- `calibration.rs:54`: `pub const CRACK_SHARE: f64 = 0.005;`
  `calibration.rs:63`: `pub const CHIP_EXTENT_FACTOR: f64 = 0.79;`

Target fields (on `MatterLaw`/`LawDef`, dimensionless): `flake_thick_share` (0.2),
`flake_aspect` (0.8 — the width share; divisor becomes `2.0 * flake_aspect`),
`flake_plane_tilt` (0.55), `flake_extent_cap` (0.6). `CRACK_SHARE` stays code
(energy bookkeeping, audit agrees). Offset 0.4×thick and vol/3 cap: state as process
caps in code comments or fold into `flake_extent_cap` — decider must pick one and
say why in the commit; do not silently keep magic numbers unlabelled.
Synthesised rocks: `rocklaw.ron` gains the four values (pattern 2). Validator:
`flake_thick_share ∈ (0,1)`, `flake_aspect ∈ (0,2]`, `flake_plane_tilt ∈ [0,2]`,
`flake_extent_cap ∈ (0,1]`.

Test: chert numbers unchanged; law2 twin stones differing only in
`flake_thick_share` chip to different thicknesses at equal energy/`g_split`.
Size: **M** (with row 33 as T03).

### Row 37 — duplicated `across` field; synthesised rock equalities in code

Audit: `engineering.rs:80`, `kit_law.rs:63`.

Exact state today (verified):

- `crates/creeer_materials/src/engineering.rs:80`: `pub across: Option<f64>`
  on `Material` (def `:194-195`, build `:274-276`). Duplication confirmed in data:
  `data/materials/engineering.ron` `spruce_green` carries
  `across: Some("1.8 MPa")` **and** law `f_c_perp: "1.8 MPa"` — same number, two fields.
- Legacy readers: `crates/creeer_sim/src/trees/species.rs:229-231`
  (`wood.across.ok_or_else(… "its wood has no strength across")`), and
  `crates/creeer_sim/src/items/kit.rs:108-110`
  `pub fn across(&self, material) { self.materials.get(material)?.across }`.
  Tests pinning it: `law2_tests.rs:69,86,112,132`.
- Synthesis equalities in `crates/creeer_sim/src/items/kit_law.rs` `rock_law()`:
  `:63` `hankinson_n: [2.0; 4]`, `:65-68`
  `g_cross/g_shear/r_par/r_perp = breaks.fracture_energy`,
  `:74` `saw_rip_factor: 1.0`. (Tensile/bending/shear divisors and bore factor are
  already pack ratios in `data/rocklaw.ron` — only these four equalities remain.)

Target: delete `Material::across`/`MaterialDef::across` and every `across:` line in
`engineering.ron`; all readers use `law.f_c_perp` (`Densities::across` becomes
`law().map(|l| l.f_c_perp)` or is deleted for direct `law()` calls — decider picks,
one path). `rocklaw.ron` gains: `hankinson_n: (f64, f64, f64, f64)`,
`g_cross_ratio`, `g_shear_ratio`, `separation_ratio` (× fracture energy, for
`r_par`/`r_perp`), `saw_rip_factor`. `RockLaw`/`RockLawDef` + range checks mirror
the existing divisors; `kit_law.rs` fills from them, equalities deleted.

Test: pack equality test (if any holds across == f_c_perp) deleted with the field;
law2 invented stone synthesis asserts hankinson/ratios come from the pack's rocklaw;
species load for a wood whose row states only the law (no `across:`) succeeds.
Size: **M**. Law-file chain: before T03/T12/T14 (all touch `law.rs`/`species.rs`).

### Row 38 — outcome-kind bulk constants (pack fraction, c_p, repose, swell)

Audit: `contact_work.rs:240`, `item_bodies.rs:9`, `digging.rs:34`.

Exact constants today (verified):

- `crates/creeer_server/src/world/contact_work.rs:234-243` grit:
  `lay_bulk(…, 0.6, 800.0, 0.12)` (pack 0.6, c_p 800 J/kg·K); `:250-259` chips:
  `0.35, 2700.0`; `:285` `lay_wood_chips` repeats `0.35, 2700.0`. `lay_bulk`
  signature `:291-313`: `bulk_density: pack * density`, `specific_heat` param,
  `temperature: 288.15` hard-coded.
- `crates/creeer_server/src/world/mech_saw.rs:170-179` scatter `0.35, 2700.0`;
  `:342-350` `lay_sawdust`: `specific_heat: 2700.0`, `bulk_density: 0.35 * density`.
- Skipped site: `crates/creeer_server/src/world/felling.rs:154`
  `specific_heat: 2700.0` with `:17` `const CHIPS_SOLID: f64 = 0.35` — dies with the
  crowned path (Group A/B); do not task it.
- `crates/creeer_server/src/world/item_bodies.rs:9`: `const REPOSE: f64 = 0.61;`
  used `:90` in `heap()` for every `Item::Bulk`.
- `crates/creeer_server/src/world/digging.rs:34-35`:
  `const SWELL_ROCK: f64 = 1.5; const SWELL_SOIL: f64 = 1.25;` `:37`
  `const SPECIFIC_HEAT: f64 = 800.0;` used at `:207-208` by strength kind.

Target data/fields: c_p is **already data** for engineering rows
(`Material.specific_heat` curve) — callers read it at 288.15 K instead of literals.
Rocks need one: synthesised-law c_p via `rocklaw.ron` `specific_heat` field
(J/kg·K bare float + source, pattern 2; digging's 800 for soil stays pack-stated).
New `MatterLaw` fields (required, pattern 1): `bulk_pack: f64 ∈ (0,1]`
(loose bulk density ÷ solid density: chips, grit, sawdust per material) and
`repose_angle: f64` rad (heap cone). Synthesised rocks fill both + swell from
`rocklaw.ron` (`bulk_pack`, `repose_angle`, `swell_solid`, `swell_soil` — swell
keyed by strength kind today; per-pack numbers are the honest v1, per-rock rows are
a follow-up if a rock ever needs its own). `lay_bulk` drops its pack/c_p params and
resolves both from the material's law at the call site (one helper in `Densities`).
`heap()` reads repose from the bulk's dominant composition material's law
(`body_of` already receives `Option<&Densities>`, `item_bodies.rs:18,32-47`).

Test: two materials with different pack/repose/c_p lay different heaps (server test
pattern of `contact_work_peel_tests`); digging heap mass still conserved (existing
digging tests); law2 invented material heap angle follows its row. Size: **M**.
After T02 (`contact_work.rs`) and T06 (`law.rs`/`kit_law.rs`).

### Row 39 — post-in-soil springs: slip/damping/interaction in code, `MAX` sentinel

Audit: `crates/creeer_building/src/soil.rs:38,62`.

Exact constants today (verified):

- `crates/creeer_building/src/soil.rs:41`: `const ULTIMATE_SLIP: f64 = 0.1;`
  (share of diameter; used `:61` `let slip = ULTIMATE_SLIP * d`).
- `soil.rs:67`: `withdrawal: f64::MAX` (soil-never-pulls-out sentinel);
  `:72` `slip_at_failure: 100.0 * slip`; `:75` `interaction: 2.0`; `:76`
  `damping: 0.02` — all in `Soil::spring()` (`:46-78`).
- Sentinel consumer: `crates/creeer_physics/src/structure/fastened.rs:166`:
  `self.fastened.filter(|f| f.withdrawal < f64::MAX)`.
- `Soil` struct (`soil.rs:23-28`) carries only density/friction/cohesion, built at
  `crates/creeer_server/src/world/posts.rs:174-178` from the `rocks.ron` loose row.

Target data fields: on the loose-ground rock rows (`data/geology/rocks.ron`,
`Strength::Loose` entries) via `creeer_terrain` rock schema:
`ultimate_slip_share: f64` (× diameter, dimensionless), `soil_damping: f64`,
`soil_interaction: f64` — required for loose rows, validated positive.
`Soil` struct gains the three fields (construction at `posts.rs:174` passes them
from the rock row). `withdrawal: f64::MAX` replaced by a finite symmetric capacity
derived from skin friction × a stated slip distance (decider states the derivation
in a comment with units: withdrawal capacity N = lateral ultimate × stated factor,
or axial skin × (slip_at_failure distance) — pick one, no sentinel), and the
`fastened.rs:166` filter deleted in the same commit.

Test: post pull-out/lateral tests (`soil_tests.rs`, server post tests) unchanged in
outcome with pack values equal to today's constants; different soil row → different
slip. Size: **S/M** (field plumbing through terrain schema is the bulk). Disjoint
from `agent/core-joints` (no joint files touched).

### Row 40 — every tool spawns with the same joint hold and head proportions

Audit: `crates/creeer_sim/src/tools.rs:172,124`.

Exact constants today (verified):

- `crates/creeer_sim/src/tools.rs:172`: `hold: 50_000.0, // forged eye / steel frame`
  for every recipe (stone axe, saw, pick alike).
- `tools.rs:120`: blunt head `let long = (head_vol / thin * 2.56).sqrt();`
  `:121` `DVec3::new(long, long / 2.56, thin)`; `:124` edged head
  `DVec3::new(side * 1.6, side, side * 0.625)` — one invented block aspect for all heads.
  Recipes (`data/tools.ron` → `Recipe`, `tools.rs:18-56`) state mass/head mass/length
  but no head dimensions and no hold.

Target data fields in `data/tools.ron` `Recipe`: `hold_n: f64` (N, required —
joint shear capacity of eye/frame × head material, stated per tool with source) and
`head_dims: (f64, f64, f64)` (m, the head block's length/width/thickness; measured
from the tool models — `data/models/models.ron` bounds are the source to cite per row).
`Recipe::item()` sizes the head block from `head_dims` (both blunt and edged paths);
`problems()` (`tools.rs:191+`) validates density × volume vs recipe `head` mass
within a stated tolerance (the W3-4 validation-datum pattern: measured numbers stay
the datum, runtime swings by pieces).

Test: two recipes differing only in `hold_n` retain differently under load (existing
made-tools test pattern); validator rejects head_dims whose implied mass is off by
more than the stated tolerance; shipped tools' masses unchanged within tolerance.
Size: **S**. Wave-A parallel-safe (only `tools.rs`/`tools.ron`).

### Row 41 — pyrolysis Arrhenius pair and crown drag as fitted code constants

Audit: `fuel.rs:28`, `trees.rs:55`.

Exact constants today (verified):

- `crates/creeer_sim/src/fuel.rs:28`: `const PYROLYSIS_A: f64 = 2.9e10;`
  `:29`: `const PYROLYSIS_EA: f64 = 180_000.0;` Header `:20-27` admits rows carry no
  Arrhenius pair (fitted so k(773 K)=0.02/s). Consumer:
  `crates/creeer_sim/src/fuel/step.rs:90`
  `let k = PYROLYSIS_A * det::exp(-PYROLYSIS_EA / (R * t1));`
  Contrast oxidation, already per-material: `Reaction.oxidation_a/beta/activation`
  (`crates/creeer_materials/src/reaction.rs:65-69`, def `:331-332`).
- `crates/creeer_sim/src/trees.rs:55`: `const CROWN_DRAG: f64 = 0.35;`
  (comment `:52-54` lists Sitka streamlined, Norway spruce 0.59 in-situ, broadleaves
  0.15–0.22). Consumer `:149` in `Tree::wind_on_crown`. `Crown`
  (`trees/species.rs:75-81`) has ratio/outline/radius — no drag field.
  Note: `wind_on_crown`/`load_at` survive Group A as severance inputs
  (`docs/plans/W3-9-rooted-tree.md:79-84`), so this field is wanted — sequenced after
  `agent/w3-crowned-solid` which rewrites `trees.rs`.

Target fields: (a) `ReactionDef.pyrolysis: (f64, String)` = (A in 1/s bare like
oxidation's a, Ea in J/mol unit string) → `Reaction.pyrolysis_a` /
`pyrolysis_activation`; `Reaction::check()` positive-A / non-negative-Ea (mirror
oxidation checks, `reaction.rs:203-217`). Shipped reaction rows in
`engineering.ron` start at today's fitted pair with the Di Blasi band cited.
(b) `Crown.drag: f64` required (dimensionless); `species::load()` range check added
to the `ok` conjunction (`species.rs:239-268`, suggest `(0.0, 2.0]`); flora rows
state per-species values with sources.

Test: invented reaction row (law2 pack) pyrolyses at its own rate distinct from
spruce at equal temperature (fuel test pattern); species load rejects missing/out-of-range
drag (negative RON test); wind load on two species differs only by drag.
Sizes: **S + S** (two tasks T10/T11 — disjoint files except the shared
`engineering.ron` flora/materials boundary is clean: reaction rows vs flora file).
T10 **after `agent/g3-heat-hearth`** (it edits `crates/creeer_sim/src/fuel/step.rs`,
the consumer). T11 **after `agent/w3-crowned-solid`**.

### Row 45 — one bite depth for every tool and ground (*unsure* in audit; smallest task)

Audit: `crates/creeer_sim/src/dig.rs:31`.

Exact constants today (verified):

- `crates/creeer_sim/src/dig.rs:31`: `pub const BITE: f64 = 0.1;` (m).
  Uses: `:61` Mohr–Coulomb passive term `0.5 * density * g * BITE * kp` in
  `excavation_energy()`, `:99` penetration clamp `clamp(1e-3, BITE)` in `peak_force()`.
- `dig.rs:48-51` `hands()`: hard-coded 80 kg body, 0.45 m forearm
  (`strike::swing_of(0.022 * 80.0, …)`), duplicating character anthropometry that
  lives in `character.rs` (e.g. `MASS`).

Target: `excavation_energy(strength, density, g, bite_m)` — bite from the locked
head's tip radius/profile at the digging call site
(`crates/creeer_server/src/world/digging.rs` already sizes blows from tip/hardness),
not one constant for fingers/pick/shovel. `hands()` reads body mass/segment lengths
from the character definition (single source in `character.rs`) — code dedup, **no
pack file** (character anthropometry has no pack home today; inventing one is out of
scope and must be said in the task's ADR note if proposed).

Test: pick vs fingers at equal energy excavate different volumes in loose ground by
the stated bite derivation; existing digging tests hold (update call-site values
with justification). Size: **S**. Lowest priority in Group C (audit *unsure*);
after T07 (shares `digging.rs`). May be deferred whole — say so in the report if cut.

### Row 52 — flora packs silently filled with spruce-like code defaults

Audit: `trees/species.rs:110`, `trees/form.rs:68-106`, `skeleton_grow.rs:259`.

Exact state today (verified):

- `crates/creeer_sim/src/trees/species.rs:107-116`: `impl Default for Growth` —
  `"A spruce-like default"` ring_width 0.0018, sapwood 0.09, bark 0.008.
  `SpeciesDef` `:131-132` `#[serde(default)] form: TreeForm`, `:136-137`
  `#[serde(default)] growth: Growth`.
- `crates/creeer_sim/src/trees/form.rs:68-106`: thirteen `default_*` fns
  (e.g. `default_gnarl() -> 0.35` `:83-85`), `Default for TreeForm` `:108-127`,
  `LeafShape::Broadleaf` default `:13-14`. Every field `#[serde(default = …)]`.
- Generator counts in code: `crates/creeer_sim/src/trees/skeleton_grow.rs:47`
  `if form.crown_split < 0.94` (leader gate), `:259-263`
  `let count = if species.form.gnarl > 0.5 || band_of(species, dbh) >= 1 { 3 } else { 2 };`
  (leader count). Fork count `skeleton_crown.rs:180` (`2`/`1` by bough length) is
  adjacent — optional follow-up, not required by this row.

Target: shipped `data/flora/trees.ron` states `growth` and every `form` field for
every species (first commit fills values **equal to today's defaults where omitted**
— behaviour-preserving, verified by existing grow tests). Then: remove all
`#[serde(default)]` on `SpeciesDef.growth/form` and `TreeForm` fields, delete
`Growth::default`, `TreeForm::default`, the thirteen fns. New required field
`TreeForm.leader_count: u8` (range-checked in `load()`; generator uses it directly —
`crown_split < 0.94` gate becomes `leader_count > 1` derived in the grower, stated
explicitly). Law2 testpack `testpine` species must state all fields (update pack).

Test: species load rejects a species missing `growth`/`form`/`leader_count`
(negative RON tests in species tests); grown shipped archetypes bit-identical
(existing skeleton tests). Size: **M**. After T06 (`species.rs` shared: across read).

### Row 53 — validator gates on the closed `Kind` enum

Audit: `crates/creeer_materials/src/law.rs:183`, `table.rs:76`.

Exact code today (verified):

- `crates/creeer_materials/src/law.rs:183-185`:
  `if wood && e_perp.is_none() { return Err("law: a wood must state its across-grain modulus e_perp".into()); }`
  where `wood` comes from `LawBase.wood` = `self.kind == Kind::Wood`
  (`crates/creeer_materials/src/engineering.rs:262`). Non-woods get
  `e_perp = e_par` silently (`law.rs:189`).
- `crates/creeer_materials/src/table.rs:76-81` `check_bark()`:
  `Some(bast) if bast.kind != Kind::Wood => Err(… "is not a Wood row")`.

Target rule (no new fields): require `e_perp` from what the row **claims**, for every
kind — if `f_t_perp < f_t_par || f_c_perp < f_c_par` (anisotropic claim) then
`e_perp` must be stated; an isotropic invented material (perp == par throughout)
may omit it and gets `e_perp = e_par`. Bast legitimacy from the law's bark fields:
source row states the bark pair (already enforced, `engineering.rs:380-387`) and the
stated bast id exists in the table (keep that half of `check_bark`); delete the
`Kind::Wood` test.

Test: rewrite `bark_material_must_name_a_wood_row`
(`crates/creeer_materials/src/material_tests.rs:283`) — non-Wood bast loads when the
source states bark; isotropic invented ceramic without `e_perp` loads (law2 pack
addition or materials test RON); anisotropic row without `e_perp` refused for any kind.
Size: **S**. Law-file chain: after T06, before/with T03 (same `law.rs` — sequential).

### Row 57 (part) — device/fluid presets as code constants

Audit: `crates/creeer_electric/src/devices.rs:27`, `crates/creeer_fluids/src/pipes/mod.rs:45`.

Exact constants today (verified):

- `crates/creeer_electric/src/devices.rs:27` `pub const N4148`, `:34` `N4007`,
  `:42` `RED_LED`, `:113` `pub fn li_ion_18650()` (13-point OCV table in code),
  `:145` `pub fn lead_acid_12v_100ah()`, `:204` `pub const KC200GT`,
  `:253` `pub const SCOOTER_24V`. All pub-constructible structs (defaults, not gates).
- `crates/creeer_fluids/src/pipes/mod.rs:45-48`:
  `pub const Liquid::WATER_20C` (998.21 kg/m³, 1.0016e-3 Pa·s);
  `crates/creeer_fluids/src/pipes/gas.rs:24`: `pub const Gas::METHANE_15C`.

Target data files: **new `data/electric/devices.ron`** (diode/battery/solar/machine
rows, `deny_unknown_fields`, bare SI floats with header units — the `tools.ron`
precedent) and **`data/fluids/presets.ron`** (liquid/gas rows: density, viscosity +
state). Load pattern: `include_str!` reference text → parse (the
`MaterialTable::reference()` precedent, `table.rs:15,92-94`), so no new crate
dependency is forced; pack override via `creeer_data` is a stated follow-up, not v1.
Code consts deleted; benches/tests load the same RON (values identical).

Test: existing validation numbers unchanged (`crates/creeer_electric/src/validation.rs`
1N4148/KC200GT cases, fluids bench cases); invented device/fluid row loads and steps.
Sizes: **S** (electric) + **S** (fluids). Fluids half **after `agent/fix-audit-fluids`**
(rewrites `pipes/*`); electric half disjoint from every flagged branch.

### Row 61 — client paint falls back to spruce growth numbers

Audit: `crates/creeer_client/src/solid_view.rs:313`, `solid_paint.rs:116`.

Exact constants today (verified):

- `crates/creeer_client/src/solid_view.rs:313-315`:
  `ring_width_m: 0.0018, sapwood_m: 0.09, bark_m: 0.008` (nameless-solid arm);
  species arm `:254-256` reads `species.growth.*`.
- `crates/creeer_client/src/solid_shared.rs:59-61`: same three literals.
- `crates/creeer_client/src/solid_paint.rs:116` doc: "a spruce-like default when the
  solid has no species"; `:140,143,146` fallback roughness 0.92 / 0.78 / 0.86.

Target: growth numbers get one pack home on the **law** (pattern 1): new
`LawDef` fields `ring_width: Option<String>`, `sapwood: Option<String>` (metres,
unit strings), required exactly when `bark_thickness` is stated (extend the
both-or-none match at `law.rs:282-299` to the triple; `engineering.ron` wood rows
take the flora values). Flora `Growth.bark` is then deleted (law is the single
source; `species::load` fills `Species.growth.bark` from the wood's law — loader
already resolves the wood row, `species.rs:228-231`); `ring_width`/`sapwood` in
flora likewise deleted, filled from law. Client: server stamps the growth triple
into the solid paint payload from the material's law at spawn (wire field on the
matter/solid entity — decider names the exact struct after re-grep); fallbacks in
`solid_view.rs`/`solid_shared.rs` deleted (missing growth = plain paints branch on
`None`, no invented numbers). Roughness/colour literals (0.92/0.78/0.86) are
display-only art constants: **explicitly deferred** (art-style governed, not material
behaviour) — say so in the task commit, do not silently keep them as "data".

Test: invented material solid paints with invented ring width (client test,
`solid_view_tests.rs` pattern); validator rejects bark-without-ring/sapwood rows.
Size: **M**. After T06+T12 (law/flora chain), **after `agent/w3-crowned-solid`**
(`solid_view.rs`/`tree_view.rs` changed there) and after
`agent/fix-audit-save-net-codec` if the wire struct lands in its codec files.

---

## Branch-overlap evidence (checked 2026-12-13, `git diff --stat g3...<branch>`)

| Branch | Changed files (summary) | Consequence for Group C |
|---|---|---|
| `agent/w3-crowned-solid` | 86 files: server `trees*.rs`, `felling.rs`, `solids/*`, `contact_work.rs`, `trees.rs`; sim `trees/felled.rs`, `save/trees.rs`; physics `world/detect.rs`, `tgs/*`; net `entity_codec.rs`; client `tree_view.rs`, `solid_view.rs` | Tasks touching `contact_work.rs`, `trees.rs`, `solid_view.rs`, `entity_codec.rs` are **after w3-crowned-solid**: T02, T07, T11, T14 |
| `agent/g3-heat-hearth` | sim `fuel/step.rs`, `fuel_tests*.rs`, new `hearth*.rs` | T10 (pyrolysis consumer is `fuel/step.rs:90`) **after g3-heat-hearth** |
| `agent/g3-peel-species` | sim `solid/work.rs` (+test mod only), `work_tests5.rs` (new, red); server `contact_work_peel_tests.rs` (new, red), `world.rs` | T02 **after g3-peel-species** — its red tests are the contract; do not edit them |
| `agent/g3-metal-moulds` | no commits beyond the merge-base (`bc504864`, ancestor of HEAD) — `git log HEAD..<branch>` empty | No evidence of overlap **today**; re-run the diff at task start. Flagged pending, not cleared |
| `agent/g3-rotor-flow` | sim `mech_world/{types,work,rotor,validate}.rs`, server `mech*.rs`, `save/mech*.rs` | No Group C file overlap (`mech_world` untouched by all tasks below) — clear |
| `agent/g3-gate-mount` | no commits beyond the merge-base (`6fea3e0f`, ancestor of HEAD) | Same as metal-moulds: re-check at task start |
| `agent/core-joints` | physics `world/joint/*`, `world/tgs/{joints,joint_pos}.rs` | T05 touches `world/body.rs`/`surface.rs`/`mod.rs` + `section.rs` — disjoint files, clear (coordinate only if both land same week) |
| `agent/fix-audit-fluids` | fluids `pipes/*`, `aero/*`, sim `aero.rs`/`sea/*` | T19 (fluid presets) **after fix-audit-fluids**; T17 thermal is a different crate — clear |
| `agent/fix-audit-save-net-codec` | sim `items/codec.rs`, `save/items_tests.rs` | T14 only if its wire field lands in item/codec files — check at start; default design (matter/solid entity payload) avoids it |

## Agent tasks (each ≤ half a day; parallel waves disjoint; chains sequential)

File lists are the **complete touch list** — a task that needs one more file joins
the chain of that file's owner. "After" = must merge first. Sizes: S ≪ half day,
M ≈ half day.

| Task | Rows | Files touched | After | Size |
|---|---|---|---|---|
| **T01** bind friction from pack | 31 (making only) | `sim/src/making.rs`, `data/friction.ron`, sim making tests, server making call site | — (before T02/T04 which share `making.rs`) | S |
| **T02** bark peel from law | 32 | `sim/src/solid/work.rs`, `sim/src/solid/work/sizing.rs`, `sim/src/making.rs`, `server/src/world/contact_work.rs` (+ peel tests already landed by peel-species) | g3-peel-species, w3-crowned-solid, T01 | M |
| **T03** bite + flake law fields | 33, 36 | `materials/src/law.rs`, `data/materials/engineering.ron`, `data/rocklaw.ron`, `sim/src/items/kit_law.rs`, `sim/src/solid/work/sizing.rs`, `sim/src/solid/work/calibration.rs` | T02, T06, T12 (law chain) | M |
| **T04** brittle-vs-ductile branch | 18 | `sim/src/solid/work/sizing.rs`, `sim/src/making.rs`, `sim/src/heat_state.rs` (+ tests) | T03 (sizing), T02 (making) | M |
| **T05** surface defaults from pack | 29 | `physics/src/world/{body,surface,mod}.rs`, `physics/src/structure/section.rs`, `sim/src/items/kit_law.rs` (tag/apply_ground), `data/geology/rocks.ron` ground fields (+ `terrain` rock schema), `World::new`/`Body` test call sites (mechanical) | — (Wave A; sequential with T06 on `kit_law.rs` — run T05 **before** T06 or accept rebase) | M |
| **T06** delete `across`; rock ratios to pack | 37 | `materials/src/{engineering,law}.rs`, `data/materials/engineering.ron`, `data/rocklaw.ron`, `sim/src/items/kit_law.rs`, `sim/src/items/kit.rs`, `sim/src/trees/species.rs`, `sim/src/law2_tests.rs` | — (head of law chain) | M |
| **T07** bulk pack/c_p/repose/swell from law | 38 | `materials/src/law.rs`, `data/materials/engineering.ron`, `data/rocklaw.ron`, `sim/src/items/kit_law.rs`, `server/src/world/{contact_work,mech_saw,item_bodies,digging}.rs` | T02, T06 | M |
| **T08** soil slip/damping/interaction data | 39 | `building/src/soil.rs`, `physics/src/structure/fastened.rs`, `data/geology/rocks.ron`, `terrain/src/geology/rocks.rs`, `server/src/world/posts.rs` | — (Wave A) | S/M |
| **T09** tool hold + head dims from recipe | 40 | `sim/src/tools.rs`, `data/tools.ron`, sim tools tests | — (Wave A) | S |
| **T10** pyrolysis pair on Reaction | 41a | `materials/src/reaction.rs`, `data/materials/engineering.ron`, `sim/src/fuel.rs`, `sim/src/fuel/step.rs`, law2 pack + fuel tests | g3-heat-hearth | S |
| **T11** crown drag on Crown | 41b | `sim/src/trees/species.rs`, `data/flora/trees.ron`, `sim/src/trees.rs` | w3-crowned-solid; after T06 (`species.rs`) | S |
| **T12** validator Kind gates from claims | 53 | `materials/src/law.rs`, `materials/src/table.rs`, `materials/src/material_tests.rs` | T06 (law chain) | S |
| **T13** flora growth/form required | 52 | `sim/src/trees/species.rs`, `sim/src/trees/form.rs`, `sim/src/trees/skeleton_grow.rs`, `data/flora/trees.ron`, law2 pack flora | T06 (`species.rs`) | M |
| **T14** growth triple on law → client paint | 61 | `materials/src/law.rs`, `data/materials/engineering.ron`, `sim/src/trees/species.rs`, net matter/solid payload, `client/src/{solid_view,solid_shared,solid_paint}.rs` | T06, T13, w3-crowned-solid (+ codec branch if wire struct overlaps) | M |
| **T15** dig bite from head; hands from character | 45 | `sim/src/dig.rs`, `server/src/world/digging.rs`, `sim/src/character.rs` | T07 (`digging.rs`); `character.rs` is touched by no other task | S |
| **T16** chem real-gas/LJ data fields | 26p | `materials/src/species.rs`, `data/chemistry/real.ron` (new), `chem/src/{real,transport}.rs` (+ tests) | — (Wave A) | M |
| **T17** thermal medium as data table | 27p | `thermal/src/fluid.rs`, `data/thermal/fluids.ron` (new), `thermal/Cargo.toml`, `sim/src/heat_state.rs` medium call sites | T04 (`heat_state.rs` — sequential, or merge shape change there) | M |
| **T18** electric device presets as data | 57p | `electric/src/devices.rs`, `data/electric/devices.ron` (new) | — (Wave A) | S |
| **T19** fluid presets as data | 57p | `fluids/src/pipes/{mod,gas}.rs`, `data/fluids/presets.ron` (new) | fix-audit-fluids | S |

### Execution order

- **Wave A (parallel-safe today):** T01, T05, T08, T09, T16, T18.
  (T05 before T06 only because both touch `kit_law.rs`; if T06 runs first, T05 rebases.)
- **Law chain (strictly sequential):** T06 → T12 → T03 → T14-law-half;
  T06 → T13 → T14; T06 → T07/T11. `law.rs` is touched by T03/T06/T07/T12/T14 —
  never in parallel.
- **Sizing chain (sequential):** T01 → T02 → T03 → T04 → T17 (heat_state tail).
- **Gated:** T02 (peel + w3), T07 (after T02+T06), T10 (hearth), T11 (w3),
  T14 (w3), T19 (fluids fix), T15 (after T07). T05 re-checks metal-moulds/gate-mount
  diffs at start (currently empty branches).

## What this plan deliberately does not do

- No inventory of *values* (researching real bite/flake/repose numbers per material
  is each task's due diligence, recorded in the pack file `sources` and, where the
  physics changes, an ADR-0046 addendum with a Prior work section).
- No save/wire version bumps are pre-decided: T14's stamp and T05's constructor
  changes may force protocol/save revisions — the executing agent raises them per
  the one-place migration rule (`LAWS.md` law 12) and does not improvise.
- Rows marked *unsure* in the audit (18's judgement, 36, 45) keep their task but
  T15 (45) is explicitly deferrable whole; T03/T04 state their criteria on shipped
  rows before coding.
