# ADR-0100: a made gear mounts by measurement and runs at its measured centres

- **Status:** Proposed (step 8 of `docs/research/g3-drafting-jig.md` §4;
  research §1.7, §3.5, §3.6, §3.7; user decisions 2026-12-12 in
  `docs/milestones/g3-plan.md`)
- **Builds on:** ADR-0045 §1 (mount interaction: `MountHost::Entity` +
  coaxial attachment, centre-distance gear discovery), ADR-0046 (one matter
  engine), ADR-0060 (decode-once/revision cache pattern), and the
  crank-slider discovery precedent (ADR-0045 addendum 2026-12-13:
  datum-fitted edges re-discovered from placed matter, nothing stored).

- **Put on and taken off by hand:** ADR-0166.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Research `g3-drafting-jig.md` §1.7/§3.5 | Test-turn and mesh-roll proving; "the solid is the gear, the drivetrain reads measured numbers off it"; honest limits (rigid analytic flanks, fixed backlash datum) | Taken whole: derivation at mount, mesh at measured centres, drawn from cells. This ADR is its §3.5 made concrete. |
| Gear fundamentals (module arithmetic, `m = 2R/N`, pitch circumference; Encyclopaedia Britannica "Gear", surveyed in the research §1.2) | Pitch radius is where tooth thickness is half the circular pitch; addendum/dedendum bound it | Taken as definitions only: pitch = mean of (root+tip)/2 over teeth, as §3.5 states. No involute solver, no ratio calculator (research §3.2 refuses both in the pad; the drivetrain still owns ratios). |
| Kasa algebraic circle fit (1976) | Least-squares circle through points by linear equations | Taken for the bore: bore-wall vertices fit one circle (2x, 2y, 1 normal equations, Cramer's rule); RMS residual is the roundness verdict. |
| Create (auto-mesh at exact centre distances) and Medieval Engineers (surveyed in research §2) | Gears mesh when centres are right; placement is the player's act | Taken: meshing follows the existing centre-distance discovery. Refused: grid snapping — the bearing is moved by hand to the measured centres. |
| ADR-0045 gear discovery (`topology_edges.rs`) | Parallel gears mesh within ±35 mm of `r_a + r_b` | Kept for kit gears (their radius is a palette number placed by eye). A measured radius is known to ~1 mm, so a mesh touching a measured gear is judged to 2 mm (Measured and rejected below). |
| ADR-0060 decode-once cache | Derive once per revision, keyed by revision | Taken: `GearMeasureCache` keyed by (entity, solid revision, bore axis). |

## Decision

**No prebuilt gears in play.** A gear enters a drivetrain only as a made
solid measured at mount; analytic `MechKind::Gear` remains the creative/test
spawner path (the palette), exactly as the user decided 2026-12-12.

### 1. Derivation (`crates/creeer_sim/src/mech_world/gear_measure.rs`)

`measure_gear(solid, bore_axis_local)` — the bore axis is mount geometry
(the shaft axis turned into the solid's frame by its body orientation),
never guessed from a name:

- **Bore:** side faces facing the axis (bore walls) inside the innermost
  radius band give candidate vertices; a Kasa fit through them yields the
  bore centre and radius. Refused (`NoBore`) when fewer than six candidates
  or their angles gap by more than 0.7 rad anywhere; refused
  (`BoreNotRound`) when the RMS residual from one circle exceeds **1 mm**.
- **Outline:** rays from the bore centre in the bore plane (360 directions,
  against the cells with an angular-sector broad phase) give the projected
  contour R(θ). Teeth are its tip lobes above the mid radius between the
  5th-percentile root and 99th-percentile tip; pitch is the mean over lobes
  of (lobe tip + preceding gap-centre root)/2. Refused when amplitude
  ≤ max(2 mm, 3% of tip) (`NoTeeth`), fewer than three lobes
  (`TooFewTeeth`), or the bore exceeds 85% of the tip radius
  (`BoreTooLarge`). Every refusal carries its measured numbers.
- **Mass/inertia:** `mass_properties()` exact; bore-axis inertia by the
  tensor about the centroid plus the parallel-axis shift to the bore line.
  Eccentricity (centroid off the bore axis) is reported, never corrected.
- Stated bands: pitch within 1 mm and bore within 0.5 mm of authored on the
  staged fixtures (tests below).

### 2. Mount (`gear_mount.rs`, server `world/measured_gear.rs`)

- Fit by measurement against the shaft radius, in the **gear material's
  band from its pack law** (`fit_band_for`, LAWS 2 — never one constant for
  all matter): tight side is the across-grain crush strain
  `f_c_perp / E_perp` of the bore radius (spruce C24: 2.5 MPa / 0.37 GPa ≈
  0.68% → 0.21 mm on a 31 mm bore; hardened steel: 2000 MPa / 210 GPa ≈
  0.95% → 0.29 mm, a press fit at its strength — pack `law` rows, EN 338
  and the steel family's stated estimates). Loose side is wedge take-up
  for anisotropic laws (`e_perp/e_par < 0.5`: ten crush strains, ≈2 mm on
  the same spruce bore) and a sliding-fit clearance for isotropic laws
  (0.4% of bore radius ≈ 0.12 mm — a steel gear 1.9 mm loose is refused).
  Factors are order-of-magnitude practice bands with that stated
  uncertainty, clamped sane; laws stating no modulus fall back to a 0.1%
  crush strain. Outside the band the mount is refused with the measured
  reason and the solid stays ordinary matter — no part, no half-mounted
  state. A material with no law refuses loudly (no guessed band).
- Mounting is placing, never teleporting: the measured bore centre must
  already sit at the shaft point (`along`) within **10 mm** (hand
  placement), and a player mount requires the player within reach of that
  point (`REACH + pitch + 1 m`, the crank rule's form). Both refuse with
  the ordinary mount feedback and leave the solid untouched.
- On success the part is an ordinary `MechKind::Gear` at the measured pitch
  and teeth (ratio signs and backlash exactly as ADR-0045; the
  `creeer_mech` solver is untouched), plus a runtime `MeasuredLink`
  (entity, revision, bore frame, phase, measured inertia). Island inertia
  uses the link's exact bore-axis inertia for that part.
- **Measured mesh tolerance 2 mm:** discovery judges a mesh touching a
  measured gear to ±2 mm of measured centres (the derivation band, with
  margin), kit-to-kit at the standing 35 mm. A gear made 5 mm oversize
  therefore does not mesh at nominal centres and does at measured ones —
  proven in tests through the ordinary discovery rule both ways.
- The solid body keeps its entity, cells, SOLI/WRLD persistence and
  replication as ordinary matter. While mounted its collision shapes rest
  (the drivetrain is its constraint, as for every analytic part) and the
  server poses it from the shaft angle each tick (before and after the
  physics step, sleeping). Removal — direct, via its axle, or by host loss
  (an orphan sweep each tick) — rebuilds its loose body at the shaft pose.
- A recut while mounted (solid revision moves) re-derives once per revision
  through the cache (`GearMeasureCache`, ADR-0060 pattern; axis direction is
  part of the key — a flipped remount re-derives with the signed axis — and
  the cache holds one entry per entity, forgotten on unmount) and refreshes
  the part, comparing revisions before any clone; a gear that stops
  measuring or stops fitting comes off loose.
- **Save v32 unchanged, protocol 56** (next free number after 55, taken at
  branch start as the brief's START GATE prescribes): the derivation is
  never stored and `MechWorld`'s save is unchanged — the part saves at its
  measured numbers in the existing Gear fields, the solid saves as ordinary
  matter, and the link is **re-discovered on load** from that matter —
  live bodies and parked islands alike (a gear parked >3 km away at save
  time re-links and re-poses in its island, then rides its shaft again on
  unpark) — under guards all read from the persisted matter: the
  candidate body must be in the mounted state the save preserved
  (collision shapes rested, so a loose solid with its shapes can never
  steal a kit gear's link), single-piece, within a cheap centroid-distance
  prefilter of the part (no derivation runs for far solids), then pitch/
  teeth within 2 mm of the saved part, bore centre within 20 mm, fit
  re-checked — the crank-slider precedent. The wire
  gains exactly what the client cannot otherwise know: `MechCommand::
  MountMeasuredGear` (tag 9) and `MechPartView.measured_solid` (the solid
  entity), so measured numbers ride the existing mount replication and
  `MechKind::Gear`/`MechSpec::Gear` are unchanged.

### 3. Client drawing (LAWS 4)

`mech_view` draws a measured gear from its cells through the existing
`solid_view`/`solid_meshes` path at the driven body pose — never from
`spur_gear_contour`. The server sends the measured numbers (existing Gear
spec) plus the solid entity; the client runs no second derivation. If a
client has not received the solid yet it falls back to the analytic contour
at the measured numbers until the cells arrive (a stated degradation, not a
second truth: the cells replace it whole). Kit gears (creative/test) keep
the analytic path. Entry is the existing mount interaction: Gear tool,
click a loose solid to pick it, click a shaft to mount it.

## Measured and rejected

| Experiment | Outcome |
|---|---|
| Outline from cell vertices (radius vs angle maxima) | Rejected: rim vertices under a tooth are interior matter and split one tooth into two lobes — a 288-sector rim fixture measured **24 teeth for 12** (0.47 ms). Ray-cast contour sampling measures 12; with the sector broad phase the 300-cell derivation is **0.50 ms**. |
| Standing 35 mm mesh tolerance for measured gears | Rejected by measurement: a +5 mm oversize gear meshes happily at nominal centres inside ±35 mm, so "move the bearing and it runs" (research §3.5) would be false. Tightening the global tolerance instead was rejected too — kit gears are placed by eye and existing scenes/tests depend on the placement band; the 2 mm band follows the measurement's own knowledge, touching only meshes that include a measured gear. |
| Persisting the link (entity + bore frame) in the MECH save | Rejected: it would spend a save version on runtime discovery. The solid is already persisted at its shaft pose with its cells; re-discovery from that matter is the g3-gate-mount precedent and keeps save v32. The cost is the stated fallback: a gear whose solid cannot be re-found on load draws analytically at its saved numbers. |
| Client-side derivation from replicated cells | Rejected: duplicates the measure on every client for no gain — the server already sends measured pitch/teeth in the Gear spec; the only missing datum was which entity's cells to draw. |
| Vertex-percentile tip (95th) for the outline band | Rejected on the 300-cell fixture: tip vertices are under 5% of outline vertices there and the amplitude read zero. The contour samples carry the band instead (5th/99th percentiles of R(θ)). |
| Winch on the mate shaft as the drive-test staging (round 0) | The staged rig paid rope out under both crank directions with zero tension through the mesh (load falls faster than the drum winds at that ratio in the test harness's integration). Restaged with the winch on the measured gear's own shaft — the proven single-shaft hoist path — where the lift rises through the measured mesh. Test staging only; no law changed. |
| Through-mesh drive restaging (fix round 1) | The mate-shaft rig now works: the load settles hanging on the braked drum (static stretch, no fall spike through the mesh), then crank −1 winds the mate drum in quasi-statically. Two staging facts measured: rope paid out under crank +1 (wrong side of the mesh), and either direction locks at the rope end-stop (w→0) once wound fully in — the ratio is therefore sampled mid-run. Rise, rope take-in and crank work now ledger against each other in the test (below). |
| `e_perp.is_some()` as the wood/metal discriminator for the fit band | Rejected by measurement: isotropic laws state `e_perp = e_par`, so a steel gear 1.9 mm loose took the wood wedge band and mounted. The discriminator is the anisotropy ratio `e_perp/e_par < 0.5` (spruce ≈0.03, steel 1.0) — law data either way. |
| Relink by pitch/teeth/bore match alone | Rejected: a loose gear solid whose bore lies within 20 mm of a kit gear's centre hijacked its link on load (measured in the round-1 test: `Some(loose)` on the kit part). The persisted mounted state — collision shapes rested in the saved body — is the guard: it is matter data already in the save, no name/id branch. |

## Validation

Sim (`tests_measured_gear.rs`, each seen red first): derivation exactness
(12T, pitch ±1 mm, bore ±0.5 mm, mass/inertia to 1e-9, missing tooth → 11,
slab and toothless disc refused); oversize +5 mm (no mesh at nominal
centres, mesh at measured centres, both through discovery); fit refusals
both ways with no part created; cache (one derivation per revision,
counter-checked; flipped axis re-derives with its sign) and refresh
following a recut; 300-cell derivation 0.51 ms; link pose puts the bore on
the shaft at every angle to 1e-9 m. Duplicate-mesh refusal judged per
pair at its own tolerance, both directions (kit pair at 35 mm, measured
pair at 2 mm).

Drive evidence (fix round 1 restaging): the winch rides the MATE shaft so
power crosses the measured mesh — ratio −2 sampled mid-run, load rises,
rope take-in accounts the rise to 60 mm, and potential-energy gain stays
within crank work input (worst mech tick 0.009 ms over 240 ticks on this
machine; review measured 0.293 ms under its load).

Server (`world/measured_gear_tests{,2}.rs`): mount by measurement with the
solid riding its shaft under crank (bore centre on the shaft to 1e-6 m
while spinning), misfit and slab refusals leaving loose matter with shapes
intact, recut re-measure (12T → 11T through the tick refresh, no
re-derivation on unchanged revisions) and removal restoring the loose
body; bore-off-shaft and out-of-reach refusals (no teleport), steel gear
1.9 mm loose refused under its law's band; a gear parked 4 km away at save
time re-links after `to_save`/`from_save` and rides its shaft again after
unpark, and a loose matching solid cannot hijack a kit gear's link on load.

Client (`mech_view` tests): a measured gear with cells present is not
drawn analytically (kit and not-yet-arrived cases fall back), and the
rendered outline from `solid_to_meshes` matches the cells — present tooth
at tip −1 mm, missing tooth at root +1.5 mm, the two told apart by >20 mm
where the analytic contour would draw a tip at both.

## Limits

- The drivetrain still assumes rigid analytic flanks: backlash is the
  existing fixed datum (0.01 rad), tooth-tooth contact, mesh clicks and
  eccentricity wobble forces are not simulated (research §3.5). Inertia
  about the bore axis is exact per cell; balance forces are not.
- A gear with a tooth missing mounts and meshes at its measured count and
  pitch (mean over present lobes); its asymmetry shows in inertia and
  eccentricity, not in any per-revolution torque ripple.
- While mounted the solid's collision shapes rest, so it cannot be struck
  to recut it in place: remove it (U), work it loose, mount it again.
  The refresh path itself is proven (revision change re-measures through
  the tick), ready for when mounted-matter striking lands.
- Multi-piece (compound) gear solids are refused at mount; built-up
  pegged-cog wheels (research §1.1) are their own later step.
- After a save load, a gear whose solid cannot be re-discovered (its pose
  drifted from the saved part beyond the discovery bands) draws
  analytically at its saved measured numbers until it is next mounted
  from matter.
- A client that has not yet received a mounted gear's solid draws the
  analytic contour at the measured numbers until the cells arrive.

## Addendum 2026-12-29: a cog as a player really cuts it

The gears measured so far were put together from ideal cells. One cut from a square blank by the game's own cuts, each gap a little aslant and not quite as deep as the next, its hole bored last, was refused: "bore is not one circle", by 4 to 8 mm, though the hole was as round as a bit makes it. The hole was told by the corners of the cells round it, and those of a piece much cut meet behind its walls.

- **The hole is felt from the inside** (`gear_bore.rs`): from its middle to where matter begins, all round; three times roughly to find the middle, then by degrees. It must be round to 1 mm as before, with no more than 40 degrees open in one stretch. It may lie up to its own radius off the wheel's centre of mass.
- **A refusal tells** whether there is matter in the middle, how much of the wall is open, or how far it is from round.
- **A shaft may be as thin as 10 mm** (`edit.rs`; a save could always hold one). It was made 40 mm thick at least, whatever was asked for, so nothing went into the hole of the 25 mm bit.

| Measured (twelve and eight teeth, four hands, the hole bored first, last, and by bites) | |
|---|---|
| Teeth | all right |
| A 25 mm hole | 24.94 mm, whenever it was bored; its middle, up to 9 mm off the cog's, within 0.1 mm |
| Pitch radius | within 3 mm of what is drawn, for a hand off by 1 mm and 1.5 degrees |
| Two of them set as far apart as they measure | turn each other as -12 to 8, within 2 % |
| Time for 78 cells, for 300 | 0.6 to 1.0 ms, 3.1 ms |

| Tried | Why not |
|---|---|
| Corners far off the circle left out, and the circle fitted again (a free worker's) | Holds for a hole bored first; bored last there are more false corners than true ones |
| 360 ways each of the four times | 7 ms for 300 cells |

Tests: `measured_gear_tests3.rs`; the realistic cog and the finding are a free worker's (`cog-mount`).
