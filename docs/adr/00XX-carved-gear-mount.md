# ADR-00XX: a made gear mounts by measurement and runs at its measured centres

- **Status:** Proposed (step 8 of `docs/research/g3-drafting-jig.md` §4;
  research §1.7, §3.5, §3.6, §3.7; user decisions 2026-12-12 in
  `docs/milestones/g3-plan.md`)
- **Builds on:** ADR-0045 §1 (mount interaction: `MountHost::Entity` +
  coaxial attachment, centre-distance gear discovery), ADR-0046 (one matter
  engine), ADR-0060 (decode-once/revision cache pattern), and the
  crank-slider discovery precedent (ADR-0045 addendum 2026-12-13:
  datum-fitted edges re-discovered from placed matter, nothing stored).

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

- Fit by measurement against the shaft radius: bore − shaft ∈
  **[−0.5 mm, +2 mm]** (wood crushes a little on a driven fit; past 2 mm
  loose a wooden gear wobbles off its key). Outside, the mount is refused
  with the measured reason and the solid stays ordinary matter — no part,
  no half-mounted state.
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
  through the cache (`GearMeasureCache`, ADR-0060 pattern) and refreshes
  the part; a gear that stops measuring or stops fitting comes off loose.
- **Save v32 unchanged, protocol 56** (next free number after 55, taken at
  branch start as the brief's START GATE prescribes): the derivation is
  never stored and `MechWorld`'s save is unchanged — the part saves at its
  measured numbers in the existing Gear fields, the solid saves as ordinary
  matter, and the link is **re-discovered on load** from that matter
  (pitch/teeth within 2 mm of the saved part, bore centre within 20 mm of
  the part position, fit re-checked), the crank-slider precedent. The wire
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
| Winch on the mate shaft as the drive-test staging | The staged rig paid rope out under both crank directions with zero tension through the mesh (load falls faster than the drum winds at that ratio in the test harness's integration). Restaged with the winch on the measured gear's own shaft — the proven single-shaft hoist path — where the lift rises through the measured mesh. Test staging only; no law changed. |

## Validation

Sim (`tests_measured_gear.rs`, each seen red first): derivation exactness
(12T, pitch ±1 mm, bore ±0.5 mm, mass/inertia to 1e-9, missing tooth → 11,
slab and toothless disc refused); mount+mesh+winch drive (ratio −2 through
the mesh, load rises, worst mech tick 0.03–0.23 ms over 300 ticks against
the 5 ms budget); oversize +5 mm (no mesh at nominal centres, mesh at
measured centres, both through discovery); fit refusals both ways with no
part created; cache (one derivation per revision, counter-checked) and
refresh following a recut; 300-cell derivation 0.50 ms; link pose puts the
bore on the shaft at every angle to 1e-9 m.

Server (`world/measured_gear_tests.rs`): mount by measurement with the
solid riding its shaft under crank (bore centre on the shaft to 1e-6 m
while spinning), misfit and slab refusals leaving loose matter with shapes
intact, recut re-measure (12T → 11T through the tick refresh) and removal
restoring the loose body.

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
