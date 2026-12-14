# ADR-00XX: The ground's contact surface comes from pack data (T05a)

- **Status:** Implemented on `agent/mat-ground-surface` (2026-12-13). The lead
  assigns the number at merge (parallel ADRs use the literal `00XX` name).
- **Authority:** `LAWS.md` law 2 (materials are complete data; a missing property
  is a data gap, never a code constant) and law 11 (fast and real together);
  audit row 29 (`docs/audits/audit-special-cases.md`, ground half);
  `docs/plans/material-data-tasks.md` Row 29, task T05a. Body surfaces
  (T05b) and the `World::new` surface argument (T05c) are later tasks; this
  ADR changes no physics constructor.
- **Evidence:** `crates/creeer_physics/src/world/mod.rs:147` (`static_surface:
  Surface::CONCRETE` in `World::new`), `crates/creeer_sim/src/items/kit_law.rs`
  (`apply_ground`/`ground_surface`/`ground_friction`), `data/sound/grounds.ron`
  (ADR-0037), `data/geology/rocks.ron`, `crates/creeer_terrain/src/geology/rocks.rs`.

## Context

A world's fixed geometry carried one contact surface for every ground contact:
`Surface::CONCRETE` (E = 30 GPa, ν = 0.2), a code constant, while its friction
and restitution beside it were already pack-tagged at world build (zero until
tagged, because a missing material property is a validator error, not a silent
default — the crate's own stated policy). The ground underfoot therefore
collided as concrete in every world: a soft-soil world and a bedrock world
were indistinguishable to the contact solver, whatever their packs said.

Per-ground moduli already existed for sound in `data/sound/grounds.ron`
(ADR-0037, from Bowles' table 2-8 bands): soil 20 MPa, mud 5 MPa, gravel
150 MPa, regolith 30 MPa. Sound and contact carried two truths for one
property, and contact used neither.

ADR-0005 had already measured what soft ground does to this solver: terrain
contacts are concrete in every world, and on soil-like ground (E = 30 MPa,
ν = 0.3) a rocking trunk stops sooner but a pole on a narrow hole's rim keeps
moving and fails its rest test. That measurement is the fallout section below.

## Decision

1. **Every geology rock row states its surface.** `data/geology/rocks.ron`
   rows gain two required fields (no `#[serde(default)]`; a missing field is a
   load error through `deny_unknown_fields` parsing):
   - `surface_modulus`: the surface's own Young's modulus (Pa), a unit string
     parsed with `Dimension::PRESSURE` (schema pattern 1 of the material-data
     plan), checked positive and finite.
   - `surface_poisson`: Poisson's ratio ν (bare `f64`, dimensionless share),
     checked `0 < ν < 0.5`.
   The terrain schema (`Rock`, `RockDef`, `from_defs` in
   `crates/creeer_terrain/src/geology/rocks.rs`) carries both as `f64` and
   refuses missing or out-of-range values at load, in the same style as the
   existing strength checks.

2. **Values.** Loose rows are migrated from `data/sound/grounds.ron`
   (the modulus) with typical soil Poisson's ratios (Bowles; Das):
   soil 20 MPa/0.30, mud 5 MPa/0.40 (saturated soft ground, toward the
   undrained end), gravel 150 MPa/0.30, gold placer gravel 150 MPa/0.30
   (its sound row equals gravel's), regolith 30 MPa/0.30.
   Solid rows state typical intact static values from rock-mechanics
   compilations (Goodman 1989; Hoek & Brown 1997), mid-band per class:
   granite 50 GPa/0.25 and basalt 70 GPa/0.25 are tied to their engineering
   rows (E 50/G 20 and E 70/G 28 GPa give ν = E/2G − 1 = 0.25); andesite
   50/0.25, gabbro 70/0.25, peridotite 90/0.25, anorthosite 70/0.25 and
   ilmenite basalt 70/0.25 (mafic band); sandstone and uranium sandstone
   25/0.20, shale 15/0.20 (clastic band); limestone 40/0.25, marble 60/0.25
   (carbonate band); schist 40/0.25, gneiss 50/0.25 (metamorphic band);
   porphyry copper ore 50/0.25 (granitic host), banded iron formation
   60/0.25, nickel sulfide ore 80/0.25 (ultramafic host), tin vein ore
   40/0.25 (quartzose vein), oxide copper ore 10/0.30 and laterite bauxite
   5/0.30 (porous weathered hosts, weak in their own rows), rock salt
   30/0.25, coal 3/0.35 (coal band), chert 70/0.20 (microcrystalline
   quartz), obsidian 65/0.25 (rhyolitic glass). These solid values are
   dormant until per-point ground surfaces land; they are complete-file
   data now so no row needs a code fallback later.
   The invented law-2 rows state their own (invented stone 41 GPa/0.27),
   and the example pack's chromitite 70 GPa/0.25.

3. **Which file wins: geology.** `data/geology/rocks.ron` is the one source
   of truth for a rock's surface modulus. `data/sound/grounds.ron` keeps its
   `modulus` field (sound loads it without a terrain dependency) but its
   header now states the geology row is the source and wins on disagreement;
   a shipped-parity test pins the five named loose rows to the migrated
   numbers. The sound `default` row's 30 GPa stays sound's own fallback for
   a rock with no row there — it is not a rock's value and was not migrated.

4. **Stamp at world build.** `Densities::ground_surface` additionally returns
   the soil row's surface (the same "soil" convention `ground_friction`
   already used for the fixed-geometry pair), via a new
   `Densities::rock_surface(material)` reading any rock row.
   `Densities::apply_ground` stamps `world.static_surface` from it — the one
   tagging path already called at every production world build (server boot,
   sim bubble, client prediction). A pack stating no soil row leaves the
   world's surface as built: the kernel's `Surface::CONCRETE` default,
   reachable only until T05c deletes it (stated interim). No constructor
   changed; no save or protocol bump — `static_surface` is already in the
   `WRLD` save section, and worlds are re-stamped from the pack at build, so
   an old save loads and immediately takes its pack's ground surface.

## Prior work

- Audit row 29 and the T05a/T05b/T05c split in
  `docs/plans/material-data-tasks.md` (the ~330-call-site constructor churn
  is T05b/c's, deliberately not this task's).
- ADR-0005's contact measurements, including the soil-ground rim warning
  quoted in Context.
- ADR-0037 (sound grounds): the Bowles-band moduli migrated here.
- Schema pattern 1 (engineering law rows: unit strings parsed with a
  `Dimension`, bare `f64` only for dimensionless shares, range checks in
  validation) — followed exactly.
- `Surface::of(&Material)` (body half, T05b): derives (E, ν) from a member's
  material; unchanged here.

## Measured and rejected

| Option | Why rejected |
|---|---|
| Sound reads geology directly (drop `modulus` from `grounds.ron`/`Ground`, load `RockTable` in `creeer_audio`) | Needs a `creeer_terrain` dependency in the audio crate and a semantics answer for the `default` row's fallback modulus; the brief sanctions the citation option for T05a. Geology-wins is stated in both files and pinned by test; the dedup is follow-up work, not hidden. |
| One solid value for all solid rocks (the sound `default` 30 GPa) | Granite and coal sharing a surface modulus would re-encode "rock ≈ concrete" as data. Per-class typical bands cost nothing at runtime (build-time data) and say what the pack means. |
| Stamping from each world's actual surface rock | The one-static-surface contact path (`world/pass.rs` applies `static_surface` to every ground contact) cannot answer per-point; that is the known limitation below, future work either way. |
| Bench staging on a feet-plane-fitted frame (no pad) | Measured: the fitted bench lands face-first on all four feet at once and shatters in under 5 settle steps (97 elements → fragments), where the patch-plane bench only severs one bearer end. Sequential edge-first landing is gentler at this stiffness. |
| Keeping the staged holdfast awake by spin (just over the sleep threshold) | Measured: loosens the jam it was meant to preserve (east holding fell 287 N → 107 N, slips at 21 N). Re-jamming a fresh holdfast (`jam_holdfast`) is the honest fixture repair. |

## Measured fallout (2026-12-13, this branch)

The stamp changes production contact physics by design: ground compliance
goes from concrete's (1−0.2²)/30 GPa to soil's (1−0.3²)/20 MPa, about
1500× softer where a body meets fixed ground. Every affected test was
re-run on the base commit `f99f8baf` (changes stashed) and passed there —
all fallout below is this stamp's, none of it a base failure. Resolutions
keep every assertion's criterion (rest speeds, holding force within 2 mm,
cut-through, sleep, mass identity, joint counts); what changed is measured
patience, fixture footing, and one re-measured perf gate, each justified in
a comment at the site (LAWS law 12: a changed expected value needs its
first-principles reason — here: softer ground settles slower, holds less
rigidly, and needs more solver iterations, all measured):

- `world::rim_tests` (30° pole still moving at 0.081 m/s after 4 s — the
  ADR-0005 measurement, reproduced): wait 4 s → 20 s, same rest criteria.
  Measured end speed 0.034 m/s.
- `world::tree_joints_tests` perpendicular pole (fell flat: foot skating
  on soil under the measured 8 rad/s spin): the shared `leant_on` fixture
  now seats the foot in a shallow dug hole and settles 600 ticks (was 120).
  The trunk-contact regression under test is unchanged; whole module green.
- `world::building_tests` axe cut-through: measured 62 blows to sever on
  soil (each blow drives the built pole into compliant ground), allowance
  60 → 120 blows, same severance assertion.
- `world::loose_tests` knapping rest: stones settle to the same sleep in
  7655/1143/0 ticks on soil (was ≤3600 cap); cap 20000, same assertion.
- `play` work gate `log_bridge`: worst tick 129 → 424 Newton iterations at
  tick 391 (collapse debris on compliant ground), ceiling 142 → 470
  (measured × 1.1, the in-file convention). Client gate unaffected.
- Bench staging (`play::cog`, shared by the cog scene and bench tests):
  bare feet sank unevenly through the staging settle (feet gaps measured
  0.4–3.6 mm, range 3.2 mm) — the bench racked, a bearer's end severed
  (staged 48.3791 kg vs assembled 49.4327 kg, the 0.85 kg fragment on the
  ground east of the bench), and the holdfast jam worked loose. The
  staged bench now stands on a basalt pad settled alone first, with the
  bench frame taken from the pad's settled top (a workshop bench's
  footing; bench geometry, placements and heights unchanged). The 100 kg
  proof blocks are set at exact resting height (the 5 mm drop parted a
  joint on the pad, measured 99 → 98 elements). Two rejected staging
  variants are in the table above. NB: the pad is a body in the cog
  scene, so the cog scene's tick-0 hash changes — the lead re-measures it
  with the tools play check at merge.
- Holdfast/hammer test: on the pad the jam sleeps at once and
  `lay_resting` lays it aside as scenery before any tap (on bare soil the
  jam's micro-creep kept it awake by accident — arguably a `lay_resting`
  overreach for jammed items, left for a gameplay task). The test
  re-jams a fresh holdfast via the shared `jam_holdfast` helper when the
  staged one was laid aside; taps and the lift assertion are unchanged
  (measured: 3 taps, blank lifted 0.080 m).

Final state on this branch: `creeer_server` release suite 274 passed /
0 failed / 41 ignored; `creeer_terrain`, `creeer_sim` (incl. law-2 and the
two new stamp tests), `creeer_audio` and every other crate green;
`cargo xtask fast` green (its earlier run on this branch failed only the
9 server tests above, since resolved as recorded here).

## Known limitation

Fixed geometry carries ONE `static_surface` per world
(`crates/creeer_physics/src/world/pass.rs` applies it to every
ground/static contact regardless of the rock underfoot). T05a makes that one
value pack-stamped instead of a code constant; per-point ground surface
(soil here, bedrock there) needs a ground-material query in the contact
path and remains future work (material-data plan Row 29). Recorded here per
the T05a brief; `docs/future-improvements.md` was owned by another agent in
this wave.

## Tests

- `geology::rocks::tests::surface_fields_are_required_and_checked`
  (terrain): a row stating both fields parses with their values; missing
  either field, modulus 0, ν ∈ {0, 0.5, −0.1} all fail to load.
- `items::kit::law_impl::tests::ground_surface_follows_the_packs_ground_row`
  (sim): shipped pack stamps its soil row (20 MPa, ν 0.30) onto a world;
  the invented pack (soil restated 7 MPa/0.41) stamps those instead; an
  invented rock's own surface reads its row (41 GPa/0.27).
- `items::kit::law_impl::tests::shipped_ground_rocks_carry_the_migrated_sound_moduli`
  (sim): the five loose rocks with sound rows carry the migrated moduli.
- Existing suites stay green; the 9 server tests the stamp initially broke
  pass again with the measured patience/fixtures recorded in the fallout
  section (no criterion weakened), and the full `cargo xtask fast` gate is
  green on this branch.
