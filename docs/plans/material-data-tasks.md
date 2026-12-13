# Material behaviour as data — Group C split into safe agent tasks

Scope: audit Group C ("Material law as complete data") from
`docs/audits/audit-special-cases.md` (branch `agent/audit-special-cases`, Groups section):
rows **18, 29, 31, 32, 33, 36, 37, 38, 39, 40, 41, 45, 52, 53, 61**, plus the parts of
**26, 27, 57** that Group C claims. Goal (LAWS law 2): every per-material/per-kind number
now in code becomes a pack-data field; a missing field is a load error, never a
spruce/steel default; the made-up-material test (`crates/creeer_sim/src/law2_tests.rs`,
pack `tests/packs/law2/`) covers it.

Base for all line numbers: **`origin/g3` tip `00eb3026`** (re-checked for this
revision of the plan; the first revision was written against `c24d1d54`). Since then
`g3-peel-species`, `g3-metal-moulds`, `g3-heat-clamp`, `g3-heat-hearth`,
`g3-rotor-flow`, `g3-gate-mount`, `core-joints`, `fix-audit-fluids`,
`fix-audit-save-net-codec` and `fix-audit-client` have merged — what changed for
Group C is re-quoted in the branch table below and in rows 32/41. Only
`agent/w3-crowned-solid` remains unmerged (`git merge-base --is-ancestor` on
`origin/g3`: false). Every constant below was re-grepped on `00eb3026`. Docs only —
no code changes in this plan.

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
   **Required-field changes break the test packs loudly — they are in every affected
   task's touch list:** `tests/packs/law2/invented/{materials,flora,geology,friction}.ron`
   (three invented laws; `testpine` states no `growth`/`form` today) and
   `tests/packs/example/` (`oak.ron` carries the deleted `across:` field and states
   no `growth`/`form`). A task whose new field breaks a pack test without listing
   that pack file is incomplete.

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

- `crates/creeer_sim/src/solid/work/sizing.rs:86`:
  `if solid.grain.is_none() {` → hardness gate `:87-89`
  (`CHIP_HARDNESS_RATIO`, `"too soft to chip this stone"`) and the conchoidal flake plan
  `:97-120` (`FaceSurface::Flaked`). Auger branch also keys on it:
  `sizing.rs:56` `if solid.grain.is_none() && c.hardness_pa < 0.75 * law.hardness`,
  surface tag `:73-77` (`Split` vs `Natural`).
- `crates/creeer_sim/src/making.rs:32`: `if solid.grain.is_some() { return None; }`
  in `edge_of` — a grainless solid is assumed knappable stone.
- `crates/creeer_sim/src/heat_state.rs:242-247`:
  `let shape = if solid.grain.is_some() { Shape::Cylinder(...) } else { Shape::Sphere(...) }`
  for still-air convection.

Target data/fields: **no new pack field required** — the branch must read numbers the
law already carries (`g_split`, `yield_strength`, `elongation`, `e_par`, `grain_size`).
Ductile-vs-brittle criterion (Griffith, first principles), with an explicit branch
for synthesised rocks where Griffith is undefined:
- **Modulus present** (`e_par.is_some()`, every engineering row): a crack runs before
  bulk yield when the fracture stress `σ_f ≈ sqrt(E·G_c / (π·a))` (a = `grain_size`,
  or a stated flaw scale where absent) is below `yield_strength`; yielding first
  means dent/flow. `elongation == 0` with `g_split > 0` is brittle by construction
  on shipped rows — the task must print this criterion on the shipped laws
  (chert/granite brittle, steels/copper ductile, woods fibrous) before coding it,
  and state what an invented isotropic ductile material (law2 pack) must do: dent,
  not flake.
- **Modulus absent** (synthesised terrain rocks: `e_par: None` at
  `crates/creeer_sim/src/items/kit_law.rs:54`): Griffith cannot be formed, and none
  is invented — the verdict is the `elongation` rule alone. Every synthesised rock
  carries `elongation: 0.0` (`kit_law.rs:78`), so synthesised rocks are brittle by
  stated construction; a future rock modulus in `rocks.ron` would move them to the
  Griffith branch without code change beyond reading the field.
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
- Steam's dilute-gas paths (also name-gated at `transport.rs:80-82`):
  `transport.rs:45` `fn steam_viscosity` (IAPWS η₀ fit, coefficients
  `h = [1.67752, 2.20462, 0.6366564, -0.241605]`, reduced temp `t / 647.096`) and
  `transport.rs:57` `fn steam_conductivity` (IAPWS λ₀ fit, five `l` coefficients,
  same reduced temperature). Both are code constants today; neither has a data field.

Target data file: **new `data/chemistry/real.ron`** (sidecar; the generated NASA
`species.ron` — 1798 rows, `creeer_materials/src/species.rs` `SpeciesDef` — is not
hand-edited). Fields per species row, with units stated exactly as the formulas take
them: `critical_t` (K string), `critical_p` (Pa string), `acentric`, `polar_a`,
`polar_b`, `virial: bool`, `rackett_z`, `density_298` (kg/m³),
`lj_sigma_angstrom: f64` (**Ångström**, not metres — the Chapman–Enskog µP formula
at `transport.rs:84` consumes σ in Å: `26.69·√(M·T)/(σ²·Ω)` µP ×1e-7; converting to
metres in data would silently rescale every viscosity by 1e20),
`lj_epsilon_k` (K, ε/k as tabulated), and two concrete-type options replacing the
water special cases:
- `steam_dilute: Option<(Vec<f64>, Vec<f64>)>` — (H coefficients, L coefficients)
  for the IAPWS dilute-steam η₀/λ₀ fits above. The reduced temperature
  `T̄ = T / critical_t` reads the row's own `critical_t` field (647.096 K for water),
  so no critical-temperature literal survives in code.
- `liquid_density_points: Option<Vec<(f64, f64)>>` — (T in K, saturated liquid
  density in kg/m³) points for `real.rs:176` `water_density(t)` (called at
  `real.rs:216`), interpolated linearly in T and held at the ends (the
  `interpolate` convention of `creeer_thermal::fluid`). Rackett + `density_298`
  remain the path for every species stating no points.
An invented species states its own Å σ/ε, critical constants, and (if it needs
non-ideal transport) its own dilute coefficients — no name comparison anywhere.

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

Exact constants today (verified at `origin/g3`):

- `crates/creeer_thermal/src/fluid.rs:23-28`: `pub enum Medium { Air, Water }`
  (module doc `:11-12` admits the species database does not exist yet).
- `fluid.rs:63`: `const AIR: [(f64, f64, f64, f64); 19]` (Incropera A.4:
  T K, μ·10⁷ Pa·s, k·10³ W/(m·K), cp J/(kg·K) — note the table's own scale factors).
- `fluid.rs:86`: `const HOT_AIR_SPECIFIC_HEAT: [(f64, f64); 3]` =
  `[(1000.0, 1141.0), (1500.0, 1210.0), (2000.0, 1250.0)]` (JANAF undissociated air
  cp beyond the table — shipped physics the schema must keep).
- `fluid.rs:93`: `const WATER: [WaterRow; 22]` (Incropera A.6: T, ρ, cp, μ·10⁶,
  k·10³, β·10⁶ — again scaled columns).
- Out-of-table air (`Fluid::air`, `fluid.rs:143-158`): Sutherland extrapolation
  with S = 110.4 K for viscosity and S = 194.0 K for conductivity
  (`fluid.rs:143,148` `sutherland(t, …, 110.4)` / `sutherland(t, …, 194.0)`, fn at
  `:41`), table scale factors μ×1e-7 / k×1e-3 (`:153-154`), water scales
  μ×1e-6 / k×1e-3 / β×1e-6 (`:178-180`). A schema carrying only the two tables
  silently breaks air outside 100–1000 K while claiming parity — the fields below
  exist precisely to prevent that.

Target data file: **new `data/thermal/fluids.ron`** (serde enum on `kind`, every
shipped number and rule named):
- `gas: (molar_mass_kg_mol: f64, points: [(T_K, mu_raw, k_raw, cp)], mu_scale: f64,
  k_scale: f64, sutherland_mu_s_k: f64, sutherland_k_s_k: f64,
  hot_cp_points: [(T_K, cp_J_kgK)])` — air row: scales 1e-7 / 1e-3, S = 110.4 / 194.0,
  `hot_cp_points` = today's `HOT_AIR_SPECIFIC_HEAT`. Density from the ideal-gas law
  with the row's molar mass, as today; beyond-table μ/k by Sutherland from the end
  points, cp beyond the last point from `hot_cp_points` — all four rules in data.
- `liquid: (points: [(T_K, rho, cp, mu_raw, k_raw, beta_raw)], mu_scale: f64,
  k_scale: f64, beta_scale: f64)` — water row: scales 1e-6 / 1e-3 / 1e-6, held at
  the table ends, as today.
A third fluid is a new row stating all of the above; a gas row missing its hot-cp
points or Sutherland S values is a load error, never a silent clamp.

Schema change: `creeer_thermal` gains a `creeer_data` dependency (leaf crate; check
no cycle — `creeer_data` depends on neither) and `FluidTable::from_data`;
`Medium` becomes a table id (`String`/index into the loaded table); `Medium::at`
looks the row up. **Complete `Medium::` call-site list at `origin/g3`** (the first
revision missed `heat.rs`): `crates/creeer_sim/src/heat.rs:127` (`Medium::Air`),
`crates/creeer_sim/src/heat_state.rs:250` (`Medium::Air`),
`crates/creeer_client/src/physics_heat.rs:218,226` (`Medium::Air`, bench),
`crates/creeer_thermal/src/validation.rs:40` (`Medium::Water`), plus thermal's own
tests (`fluid_tests.rs`, `tests.rs`). T17's touch list includes all of them.
Test: pack with a third invented fluid row convects with its stated properties;
shipped air/water numbers bit-identical **including out-of-table air** — assert air
at 50 K and 1500 K (Sutherland + hot-cp branches) against today's values, not only
in-table points (existing thermal tests + two new boundary asserts). Size: **M**.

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

Schema/consumer change — **split into three serialised tasks** (the first revision
hid ~330 call sites inside one "M"; measured at `origin/g3` with
`git grep -c "World::new("` = **193 lines in 79 files** and
`git grep -c "Body::rigid("` = **140 lines in 66 files** — mechanical churn that no
half-day task absorbs alongside logic):
- **T05a (ground data, Wave A):** `rocks.ron` rows gain `surface_modulus` +
  `surface_poisson`; terrain schema + validator require them for ground rocks;
  `Densities::apply_ground`/`ground_surface` extended to stamp `static_surface`
  from the ground row at world build. Constructors unchanged in this task (the
  `CONCRETE` default remains reachable only until T05c — stated interim, production
  worlds are tagged at build). Files: `data/geology/rocks.ron`,
  `terrain/src/geology/rocks.rs`, `sim/src/items/kit_law.rs` (ground half),
  `tests/packs/law2/invented/geology/rocks.ron` (invented rows state the fields).
- **T05b (body surfaces, serialised after Wave A):** `Body::new`/`rigid`/
  `rigid_with`/`structure` require an explicit `Surface` (compile error = the
  untagged-body error, matching friction policy); `Densities::tag` sets
  `body.surface` from the material row. The five `Surface::*` consts leave
  production code (tests construct `Surface::new(210.0e9, 0.3)` explicitly — test
  data, not a default); `STEEL_S235`/`ALUMINIUM_6061_T6` likewise leave production
  (sim builds reference members from the pack; physics tests state literals).
  ~140 `Body::rigid` call lines updated mechanically. Lands **after T06**
  (`kit_law.rs` shared) and before T03 (kit_law chain order, §Tasks).
- **T05c (world surface, serialised after T05b):** `World::new(dt, static_surface)`;
  193 call lines in 79 files updated mechanically (one added argument, value from
  the caller's pack ground row via T05a); `Surface::CONCRETE` default deleted.

**Known limitation (flagged, not solved here):** fixed geometry carries ONE
`static_surface` for the whole world — `crates/creeer_physics/src/world/pass.rs:274`
`b.map_or(self.static_surface, |(b, _)| self.bodies[b].surface)` applies it to every
ground/static contact regardless of which rock is underfoot. T05a–c make that one
value pack-stamped instead of a code constant; per-point ground surface (soil here,
bedrock there) needs a ground-material query in the contact path and is future work
— the executing agent records it in `docs/future-improvements.md` under physics
when T05a lands, so the limitation is tracked, not hidden.

Test: untagged body/world cannot be built in production paths (compile-level, T05b/c);
invented material's E/ν from its pack row drives its contact modulus; ground surface
follows the pack's ground row (change row → contact stiffness changes, T05a).
`agent/core-joints` has since merged (prismatic/fixed joints, `world/joint/*` +
`world/tgs/*` only) — no file overlap with T05a–c either way.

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

Character/ragdoll sub-items are **tasked, not deferred** (the first revision left
`BOOTS` 0.9 / ragdoll 0.8 as permanent literals — Group C's goal for this row):
- **T01** (this task, Wave A): `making.rs` bind pair only, above. Size **S**.
- **T01b (wearables friction, Wave B — after T01):** BOOTS/ragdoll have no material
  ids to pair against today (no sole/garment rows; `docs/future-improvements.md:55`).
  Create them: engineering rows `boot_sole_rubber` + `garment_cloth` in
  `data/materials/engineering.ron` (full law rows — the `Kind` for non-metal/wood/
  stone rows is a stated decider question interacting with T12/row 53: either two
  new `Kind` variants or classification by stated anisotropy; pick one in the commit
  and note it), self pairs + pairs against soil/rock/wood in `data/friction.ron`
  (sole-on-rock 0.9-class dry rubber, cloth-on-cloth 0.8-class — values researched
  and sourced in-file, starting at today's literals). Threading:
  `character::body()` (`character.rs:114-123`) and the walking cap (`:277`,
  already `BOOTS.min(ground)`) take the sole pair value from a `Densities`-sourced
  parameter at their server construct sites; ragdoll segment bodies
  (`ragdoll.rs:226`) take the garment pair the same way. Both literals deleted.
  Test packs: `tests/packs/law2/invented/friction.ron` gains invented pairs (the
  law2 character-friction assert reads them). Files: `data/materials/engineering.ron`,
  `data/friction.ron`, `sim/src/character.rs`, `sim/src/character/ragdoll.rs`,
  server character construct sites, law2 friction pack. Size **M**.

Test (T01): hand-bound hold strength changes when the pack pair changes (making test
with two friction packs); validator still requires self pairs.

### Row 32 — bark peel: law landed (`g3-peel-species` merged); three remainders only

Audit: `solid/work.rs:92`, `sizing.rs:177`, `making.rs:92`, `contact_work.rs:325`.

**What has landed since the first revision** (merged at `00eb3026`, commits
`d1f212d9` + `b377187f`, ADR-0046 round-1 addendum): sizing peels to
`law.bark_thickness` for wedge **and** blunt profiles, energy-metered by
`bark_separation` (`depth = thickness × clamp(W_tang/(g·πr²), 0, 1)`);
`BARK_PEEL_DEPTH` is deleted (zero hits at `origin/g3`); laid strips are the stem
species' `bark_material`, bounded, mass-exact to 1e-9 kg
(`contact_work_peel_tests`, `work_tests5`, law2 invented-bark assert all green).
**T02 as originally written would re-do landed work — its scope is only the three
remainders below.** Do not rewrite the peel tests to pass; they pin landed behaviour.

Exact remainders today (verified at `origin/g3`):

1. **The 0.42 seam still gates entry.** `crates/creeer_sim/src/solid/work/sizing.rs:169`:
   `&& aim.dot(hit.normal).abs() < 0.42` admits the peel branch before the work
   fraction is computed (`:185-195`). A purely work-driven entry (fraction > 0
   decides; a square-on blow has W_tang ≈ 0 hence fraction 0 hence bruise) replaces
   the fixed angle — the seam becomes a consequence, not a constant. Patch radius
   bound `(width * 1.6).clamp(0.10, 0.28)` stays (landed, `d1f212d9` kept it).
2. **Strip width/thickness still global.** `crates/creeer_server/src/world/contact_work.rs:365`:
   `let width = 0.07;` and `:366` `let thick = creeer_sim::making::BARK;` — every
   species' strips lay 0.07 m wide × 1.5 mm thick regardless of the bark law that
   sized the peel (spruce removes 8 mm, strips lie 1.5 mm). Width derives from the
   patch geometry (`SolidCut::Peel` radius at the call site, as length already
   does); thickness is the wood law's `bark_thickness`. Same hunk: the bast-less
   fallback density `.unwrap_or(450.0)` (`contact_work.rs:359`) becomes an error
   upstream (missing densities is a load bug, not a density).
3. **Hand strip still global.** `crates/creeer_sim/src/making.rs:92`:
   `pub const BARK: f64 = 0.0015;` in `strip()` (`:99-120`). Thickness comes from
   the branch material's law (signature gains the value; server caller passes it
   from `Densities::law`), and `making::BARK` is deleted.

Target data: **no new fields** (law pair + `bark_material` all landed and consumed).
Schema change: none. Consumer change: `sizing.rs` entry condition only,
`contact_work.rs` `lay_bark_strips` width/thick lines, `making.rs` `strip()`.
Test: existing peel tests stay green (spruce 8 mm vs oak 20 mm depth, tangential
blunt peels, square blunt bruises, invented-bark law2 assert); new asserts: a
below-seam but work-paying graze peels partially (fraction < 1, no 0.42 cliff), and
laid strip thickness equals the stem law's `bark_thickness` for spruce and oak.
Size: **S**. After `agent/w3-crowned-solid` only (server `contact_work.rs` hunk;
the sizing hunk alone could land sooner but the task is one slice).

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
  Arrhenius pair (fitted so k(773 K)=0.02/s). Consumer (re-quoted at `origin/g3`;
  `g3-heat-clamp`'s `beaa156a` rewrote this file's booking):
  `crates/creeer_sim/src/fuel/step.rs:97`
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
Sizes: **S + S** (two tasks T10/T11). Gates re-checked at `origin/g3`:
`g3-heat-hearth` **and** `g3-heat-clamp` have both merged (hearth step 3 + enclosure
step 4; clamp's `beaa156a` touched `fuel/step.rs` booking) — T10's gate is lifted,
its consumer re-quoted above (`step.rs:97`). T10 still joins the `engineering.ron`
total order (T06 → T03 → T07 → **T10** → T14 → T01b, §Tasks) — no longer parallel
with any of them on that file. T11 stays **after `agent/w3-crowned-solid`**
(unmerged; rewrites `trees.rs`).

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
`Growth::default`, `TreeForm::default`, the thirteen fns.

**Leader counts — designed to meet the bit-identical test** (a single
`leader_count: u8` cannot: the count today depends on girth band). Current logic,
all of it must survive verbatim in outcome:
- Early return: `skeleton_grow.rs:244` `if trunk_top_u >= 0.96` (reached when
  `crown_split >= 0.94` sets `trunk_top_u = 1.0`, `:47-51`) pushes 3 trunk anchors
  and returns **no leaders** — spruce's path (`crown_split: 1.0`, gnarl 0.18).
- Split path count (`skeleton_grow.rs:259-263`):
  `3 if gnarl > 0.5 || band_of(species, dbh) >= 1 else 2`, where
  `band_of` (`skeleton.rs:127-137`) bands by `u = (dbh-dbh.0)/span`:
  band 0 iff `u < 0.30`. Birch (`gnarl 0.35`, `crown_split 0.64`, dbh 0.14–0.56 m)
  therefore grows **2 leaders below dbh 0.266 m** (= 0.14 + 0.30×0.42) and **3 above**;
  pine (gnarl 0.55) and oak (0.80) always 3 on the split path.
New required field: **`TreeForm.leader_count: (u8, u8)`** — (count in band 0, count
in band ≥1), following the `Branching.per_node: (u8, u8)` tuple precedent
(`species.rs:90`). Flora values encoding today's behaviour exactly: spruce (0, 0)
with comment "unused: single-leader early return above", pine (3, 3), birch (2, 3),
oak (3, 3). Generator: early-return branch unchanged (keyed on `trunk_top_u` as
today, **not** on the counts); split path reads
`count = if band_of(...) >= 1 { leader_count.1 } else { leader_count.0 }` and the
`gnarl > 0.5` disjunct is deleted (pine/oak encode it as band-0 count 3; `gnarl`
itself stays — it still drives trunk wiggle). Equal counts ⇒ equal RNG draws ⇒
bit-identical skeletons. Range-checked in `load()` (each ∈ 0..=4; (0,0) only with
`crown_split >= 0.94` — decider states the exact validator rule in the commit).

Test packs are in the touch list (required fields break them loudly — that is the
test working): `tests/packs/example/flora/oak.ron` (states neither `growth` nor
`form` today) and `tests/packs/law2/invented/flora/invented.ron` (`testpine`, same
omissions) gain full `growth`/`form`/`leader_count` values in T13.

Test: species load rejects a species missing `growth`/`form`/`leader_count`
(negative RON tests); **bit-identical leader asserts**: birch skeleton at dbh
0.20 m has 2 `leader_azimuths`, at 0.40 m has 3 (straddling the 0.266 m band
threshold), pine has 3 at both sizes, spruce takes the early return (0 leaders,
3 trunk anchors) at every size; existing skeleton tests green. Size: **M**.
After T06 (`species.rs` shared: across read).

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
- `crates/creeer_fluids/src/pipes/mod.rs:47-48` (re-quoted at `origin/g3` after
  `fix-audit-fluids` merged):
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
Sizes: **S** (electric) + **S** (fluids). Gate lifted: `fix-audit-fluids` merged at
`origin/g3` (`114a5be3`, pipes rewritten) — T19 touches the post-fix `pipes/mod.rs`/
`gas.rs` directly, no ordering constraint remains. Electric half disjoint from
every flagged branch.

### Row 61 — client paint falls back to spruce growth numbers

Audit: `crates/creeer_client/src/solid_view.rs:313`, `solid_paint.rs:116`.

Exact constants today (verified at `origin/g3`):

- `crates/creeer_client/src/solid_view.rs:313-315` (**production** nameless-solid arm):
  `ring_width_m: 0.0018, sapwood_m: 0.09, bark_m: 0.008`; species arm `:254-256`
  reads `species.growth.*`. One production fallback site, not two.
- `crates/creeer_client/src/solid_shared.rs:59-61`: same three literals — but inside
  `#[cfg(test)] mod tests` (`solid_shared.rs:45`): a **test-fixture builder**, not a
  production fallback. The first revision mislabelled it; test-fixture numbers are
  test data and stay (relabelled as fixture values in the task, sourced from a
  fixture species/law where trivial).
- `crates/creeer_client/src/solid_paint.rs:116` doc: "a spruce-like default when the
  solid has no species"; `:140,143,146` fallback roughness 0.92 / 0.78 / 0.86.

Target — **client pack lookup, no wire stamp, no protocol bump** (the first revision
preferred an undecided wire field; the client already has the precedent):
`crates/creeer_client/src/solid_view.rs:353` `species_for_material(material)` resolves
a solid's material id to its `Species` from the client's own pack load
(`content::data()` behind a `OnceLock`). T14 extends that same lookup: when the
material names a species ("the species whose living wood a solid's material names",
`:350-352`), paint growth reads `species.growth` — which the sim loader fills from
the wood's **law** (below). No species ⇒ `None` growth ⇒ existing plain-paints
branch, spruce literals deleted. Nothing crosses the wire that does not already.
(Law2 invented wood resolves the same way: `testpine.wood == "invented_wood"`.)

Law half (unchanged from first revision, still required so the loader has one
source): new `LawDef` fields `ring_width: Option<String>`, `sapwood: Option<String>`
(metres, unit strings), required exactly when `bark_thickness` is stated (extend
the both-or-none match at `law.rs:282-299` to the triple; `engineering.ron` wood
rows take the flora values; `tests/packs/law2/invented/materials/invented.ron` and
`tests/packs/example/materials/oak.ron` state them too — required-field touch list).
Flora `Growth.bark`/`ring_width`/`sapwood` deleted; `species::load` fills
`Species.growth` from the wood's law (loader already resolves the wood row,
`species.rs:228-231`). Roughness/colour literals (0.92/0.78/0.86) are display-only
art constants: **explicitly deferred** (art-style governed, not material behaviour)
— say so in the task commit, do not silently keep them as "data".

Test: invented material solid paints with invented ring width via the
`species_for_material` lookup (client `solid_view_tests.rs` pattern + sim loader
assert that law2 growth resolves from the invented law); validator rejects
bark-without-ring/sapwood rows; production spruce literals gone (grep).
Size: **M**. After T06+T13 (law/flora chain) and **after `agent/w3-crowned-solid`**
(`solid_view.rs`/`tree_view.rs` changed there). `fix-audit-save-net-codec` merged —
irrelevant now: no wire/codec files touched by this design.

---

## Branch-overlap evidence (re-checked at `origin/g3` `00eb3026`)

Method: `git fetch`, merge log `c24d1d54..origin/g3`, per-merge commit stats, and
`git grep` at `origin/g3`. **Every flagged branch except w3-crowned-solid has now
merged** — gates lift, lanes re-quoted:

| Branch | Status at `00eb3026` | What changed for Group C |
|---|---|---|
| `agent/w3-crowned-solid` | **Unmerged** (`merge-base --is-ancestor origin/g3`: false). 86 files: server `trees*.rs`, `felling.rs`, `solids/*`, `contact_work.rs`, `trees.rs`; sim `trees/felled.rs`, `save/trees.rs`; physics `world/detect.rs`, `tgs/*`; net `entity_codec.rs`; client `tree_view.rs`, `solid_view.rs` | Still gates every task touching those files: T02 (server hunk), T07, T11, T13 (`trees.rs` neighbours — re-check at start), T14 |
| `agent/g3-peel-species` | **Merged** (`00eb3026`; `d1f212d9` law-depth peel + `b377187f` energy-metered bounded strips) | Row 32 mostly landed — T02 rewritten to the three remainders (row 32 §). No gate remains; peel tests are green pins, not a contract to implement against |
| `agent/g3-metal-moulds` | **Merged** (`01ec99a1`; `fe81b6ea` solid prism/cavity builder, `9b90e5ed` lumped drain pour) — the first revision's "no commits" claim was wrong | Touches `sim/src/solid/{cavity,shapes,ops,mod}.rs`, `items/pour.rs` — **disjoint** from all Group C tasks (no sizing/work/tools files). Clear, with the correction on record |
| `agent/g3-heat-clamp` | **Merged** (`45c9dc65`; `90e039d1` enclosure registry, `beaa156a` fuel/hearth step-3 minors incl. `fuel/step.rs` booking) | T10 gate lifted (hearth + clamp both in); consumer re-quoted at `fuel/step.rs:97`. T10 joins the `engineering.ron` total order instead |
| `agent/g3-heat-hearth` | **Merged** (`b6c6a211`) | Same lane as clamp — no remaining gate |
| `agent/core-joints` | **Merged** (`825ca96a`; `world/joint/*`, `world/tgs/{joints,joint_pos}.rs`) | Disjoint from T05a–c (`body.rs`/`surface.rs`/`mod.rs`/`section.rs`) — clear |
| `agent/g3-rotor-flow` | **Merged** (`af1dafc1`; `mech_world/{types,work,rotor,validate}.rs`, `save/mech*`) | No Group C file overlap — clear |
| `agent/g3-gate-mount` | **Merged** (`f855c57a`; crank/slider mount, `mech_world` + save renumber) | No Group C file overlap — clear |
| `agent/fix-audit-fluids` | **Merged** (`114a5be3`; `pipes/*` rewritten, `gas.rs`/`mod.rs` presets still code consts at `:24`/`:47`) | T19 gate lifted; T19 edits post-fix pipes directly |
| `agent/fix-audit-save-net-codec` | **Merged** (`242fd82e`; `items/codec.rs` decode bound) | Irrelevant to T14's final design (client pack lookup, no codec files) |
| `agent/fix-audit-client` | **Merged** (`fa13d698`; client app/input/hud) | No Group C overlap identified (`solid_view.rs` untouched by it — verify at T14 start) |

## Agent tasks (each ≤ half a day; parallel waves disjoint; chains sequential)

File lists are the **complete touch list** — a task that needs one more file joins
the chain of that file's owner. "After" = must merge first. Sizes: S ≪ half day,
M ≈ half day.

| Task | Rows | Files touched | After | Size |
|---|---|---|---|---|
| **T01** bind friction from pack | 31 (making only) | `sim/src/making.rs`, `data/friction.ron`, sim making tests, server making call site | — (Wave A; before T02/T04 which share `making.rs`) | S |
| **T01b** wearables sole/garment friction | 31 (character/ragdoll) | `data/materials/engineering.ron`, `data/friction.ron`, `sim/src/character.rs`, `sim/src/character/ragdoll.rs`, server character construct sites, `tests/packs/law2/invented/friction.ron` | T01 (`friction.ron`); `engineering.ron` total order last (below) | M |
| **T02** bark peel remainders (0.42 seam, strip width/thick, hand strip) | 32 | `sim/src/solid/work/sizing.rs`, `sim/src/making.rs`, `server/src/world/contact_work.rs` (peel tests stay green pins) | w3-crowned-solid (server hunk), T01 | S |
| **T03** bite + flake law fields | 33, 36 | `materials/src/law.rs`, `data/materials/engineering.ron`, `data/rocklaw.ron`, `sim/src/items/kit_law.rs`, `sim/src/solid/work/sizing.rs`, `sim/src/solid/work/calibration.rs`, `tests/packs/law2/invented/materials/invented.ron` | T02, T06, T12 (law chain) | M |
| **T04** brittle-vs-ductile branch | 18 | `sim/src/solid/work/sizing.rs`, `sim/src/making.rs`, `sim/src/heat_state.rs` (+ tests) | T03 (sizing), T02 (making) | M |
| **T05a** ground surface data + stamp | 29 (ground) | `data/geology/rocks.ron`, `terrain/src/geology/rocks.rs`, `sim/src/items/kit_law.rs` (ground half only), `tests/packs/law2/invented/geology/rocks.ron` | — (Wave A) | S |
| **T05b** body surface constructors | 29 (bodies) | `physics/src/world/{body,surface}.rs`, `physics/src/structure/section.rs`, `sim/src/items/kit_law.rs` (tag half), ~140 `Body::rigid` sites (66 files, mechanical, measured at `origin/g3`) | T06 (`kit_law.rs`); serialised behind Wave A | M |
| **T05c** world surface constructor | 29 (world) | `physics/src/world/mod.rs`, 193 `World::new` sites (79 files, mechanical, measured at `origin/g3`) | T05b | S/M |
| **T06** delete `across`; rock ratios to pack | 37 | `materials/src/{engineering,law}.rs`, `data/materials/engineering.ron`, `data/rocklaw.ron`, `sim/src/items/kit_law.rs`, `sim/src/items/kit.rs`, `sim/src/trees/species.rs`, `sim/src/law2_tests.rs`, `tests/packs/example/materials/oak.ron`, `tests/packs/law2/invented/materials/invented.ron` | — (head of law/engineering orders) | M |
| **T07** bulk pack/c_p/repose/swell from law | 38 | `materials/src/law.rs`, `data/materials/engineering.ron`, `data/rocklaw.ron`, `sim/src/items/kit_law.rs`, `server/src/world/{contact_work,mech_saw,item_bodies,digging}.rs`, `tests/packs/law2/invented/materials/invented.ron` | T02, T06, T12, T03 (law total order below) | M |
| **T08** soil slip/damping/interaction data | 39 | `building/src/soil.rs`, `physics/src/structure/fastened.rs`, `data/geology/rocks.ron`, `terrain/src/geology/rocks.rs`, `server/src/world/posts.rs` | T05a (`rocks.ron` + terrain schema shared — **not** Wave A) | S/M |
| **T09** tool hold + head dims from recipe | 40 | `sim/src/tools.rs`, `data/tools.ron`, sim tools tests | — (Wave A) | S |
| **T10** pyrolysis pair on Reaction | 41a | `materials/src/reaction.rs`, `data/materials/engineering.ron`, `sim/src/fuel.rs`, `sim/src/fuel/step.rs`, `tests/packs/law2/invented/materials/invented.ron` + fuel tests | `engineering.ron` total order (below); heat-hearth/clamp merged — no branch gate | S |
| **T11** crown drag on Crown | 41b | `sim/src/trees/species.rs`, `data/flora/trees.ron`, `sim/src/trees.rs` | w3-crowned-solid; after T06 (`species.rs`) | S |
| **T12** validator Kind gates from claims | 53 | `materials/src/law.rs`, `materials/src/table.rs`, `materials/src/material_tests.rs` | T06 (law chain) | S |
| **T13** flora growth/form required; leader counts | 52 | `sim/src/trees/species.rs`, `sim/src/trees/form.rs`, `sim/src/trees/skeleton_grow.rs`, `data/flora/trees.ron`, `tests/packs/law2/invented/flora/invented.ron`, `tests/packs/example/flora/oak.ron` | T06 (`species.rs`) | M |
| **T14** growth triple on law → client lookup | 61 | `materials/src/law.rs`, `data/materials/engineering.ron`, `sim/src/trees/species.rs`, `client/src/{solid_view,solid_paint}.rs` (+ `solid_shared.rs` test-fixture relabel), `tests/packs/law2/invented/materials/invented.ron`, `tests/packs/example/materials/oak.ron` | T06, T13, w3-crowned-solid; law total order last | M |
| **T15** dig bite from head; hands from character | 45 | `sim/src/dig.rs`, `server/src/world/digging.rs`, `sim/src/character.rs` | T07 (`digging.rs`), T01b (`character.rs`) | S |
| **T16** chem real-gas/LJ data fields | 26p | `materials/src/species.rs`, `data/chemistry/real.ron` (new), `chem/src/{real,transport}.rs` (+ tests) | — (Wave A) | M |
| **T17** thermal medium as data table | 27p | `thermal/src/fluid.rs`, `data/thermal/fluids.ron` (new), `thermal/Cargo.toml`, `sim/src/heat_state.rs`, `sim/src/heat.rs`, `client/src/physics_heat.rs`, `thermal/src/{validation,fluid_tests,tests}.rs` (Medium sites) | T04 (`heat_state.rs`/`heat.rs` neighbours — sequential) | M |
| **T18** electric device presets as data | 57p | `electric/src/devices.rs`, `data/electric/devices.ron` (new) | — (Wave A) | S |
| **T19** fluid presets as data | 57p | `fluids/src/pipes/{mod,gas}.rs`, `data/fluids/presets.ron` (new) | — (fluids fixes merged; no gate) | S |

### Execution order

- **Wave A (parallel-safe — file sets pairwise disjoint, verified against the
  table above):** T01 (`making.rs`, `friction.ron`), T05a (`rocks.ron`, terrain
  `rocks.rs`, `kit_law.rs` ground half, law2 geology), T09 (`tools.rs`/`tools.ron`),
  T16 (`materials/src/species.rs`, chem `real.rs`/`transport.rs`, new `real.ron`),
  T18 (`electric/devices.rs`, new `devices.ron`). No shared file between any pair;
  T08 is **not** in Wave A (shares `rocks.ron` + terrain schema with T05a).
- **`law.rs` total order (never parallel):** T06 → T12 → T03 → T07 → T14.
  (`kit_law.rs` editors in the same order, with T05b between T06 and T03:
  T06 → T05b → T03 → T07.) T07 is therefore after T12 and T03, not only T02/T06.
- **`engineering.ron` total order (never parallel):** T06 → T03 → T07 → T10 →
  T14 → T01b. T10's reaction rows land after T07's law rows on this file; T01b's
  appended wearables rows land last (append-only, but still serialised).
- **Sizing chain (sequential):** T01 → T02 → T03 → T04 → T17 (heat_state/heat tail).
- **Flora chain (sequential):** T06 → T13 → T14; T11 after T06 + w3-crowned-solid.
- **Serialised behind Wave A:** T05b → T05c (constructor churn), T08 (after T05a),
  T01b (after T01), T15 (after T07 + T01b).
- **Gated only by w3-crowned-solid now:** T02 (server hunk), T07, T11, T13
  (re-check `trees.rs` neighbours at start), T14. Peel/hearth/clamp/fluids/joints/
  moulds/rotor/gate/codec gates are all lifted (merged — see branch table).

## What this plan deliberately does not do

- No inventory of *values* (researching real bite/flake/repose numbers per material
  is each task's due diligence, recorded in the pack file `sources` and, where the
  physics changes, an ADR-0046 addendum with a Prior work section).
- No save/wire version bumps are pre-decided: T05b/T05c's constructor changes may
  force save revisions (world/body construction at load) — the executing agent
  raises them per the one-place migration rule (`LAWS.md` law 12) and does not
  improvise. (T14 needs no wire change: client pack lookup.)
- Rows marked *unsure* in the audit (18's judgement, 36, 45) keep their task but
  T15 (45) is explicitly deferrable whole; T03/T04 state their criteria on shipped
  rows before coding.
