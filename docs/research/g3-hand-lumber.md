# G3.1 phase 4a — breaking down logs by hand: debarking, hewing, splitting, sawing

- **Status:** research only (2026-12-12, branch `research-g3-hand-lumber`). No code changed, nothing compiled.
  This is the brief a later engineering agent implements from. Every file/line reference below was verified by
  reading the tree at this branch tip; every physical number is marked **[M]** measured/reported in the cited
  source, **[E]** estimate bounded from several anchors, or **[F]** fitted in existing code (labelled as fitted
  in `crates/creeer_sim/src/solid/work/calibration.rs`, per ADR-0048).
- **Authority order:** `LAWS.md` > `plan.md` principles > `docs/milestones/g3-plan.md` (G3.1 Phase 4:
  "Deeply methodical (~1–2 min per log/cog by hand) hewing, chalk-line rip-sawing on sawhorses (planks,
  beams, thick cog slabs), and shaving true round shafts") > ADRs 0044/0045/0046/0048/0049/0056/0059/0062.
- **Scope (brief):** debarking; hewing a log square (scoring and juggling with axe/broad axe, chalk/snap
  line, layout marks); splitting along the grain with wedges, maul and froe; rip-sawing planks/beams with
  pit saw / frame saw / two-man saw on trestles or sawhorses; crosscutting to length; thick slabs for cogs.
- **Terminology (LAWS law 7):** the words in the scope line are *outcome names a person uses*, not code.
  Nothing in this plan adds a "debark mode", a "hew mode" or a "sawing mode". Tools are pieces with edges,
  teeth, faces and masses; matter is solids with a grain and a law; the one contact chain decides the rest.
  Proposed identifiers in §4 obey the banned-words check (no activity words in code identifiers).

## 0. Executive summary — five findings the implementer must internalise

1. **The engine already does most of this, generically.** One `apply_contact`
   (`crates/creeer_sim/src/solid/work.rs:99`) sizes five outcomes from profile+grain+angles:
   Wedge→Notch/Cleave/Peel, Toothed→Saw, Blunt→Chip/Bore(via Auger), all from `MatterLaw` pack data
   (ADR-0056). Hewing is Notch+Cleave+`chip_out`; splitting is Cleave; sawing is Saw; debarking is
   Peel. The G3.1 hand work is therefore *mostly data rows (new tools), one shallow-peel fix, one
   grain-angle interpolation, one sustained-force contact mode, and one in-world marking aid* — not new
   subsystems. §3 maps each process to exact code.
2. **Splitting is ~100× cheaper than sawing, and history knew it.** Fracture along the grain costs
   100–300 J/m²; sawing kerf costs 40–150 MJ/m³ gross human input — per board the difference is
   kilojoules vs hundreds of joules (§1.6 arithmetic). That is *why* pre-industrial breakdown hews and
   rives first and saws last, and why the powered sawmill must feel like a payoff (G3 plan Phase 4).
   The game gets this for free from `g_split` vs `u_saw` in data — provided nobody "balances" it away.
3. **Peel is currently wrong in three small, fixable ways:** fixed 4 mm depth regardless of species bark
   (real: 6–20 mm by species in `data/flora/trees.ron`), wedge-only (a spud/drawknife is tangential
   blunt/edge work), and the laid strip is always `spruce_bast` regardless of species
   (`contact_work.rs:316`). All three are data/sizing fixes inside the existing Peel path (§4 L1).
4. **Saw sizing ignores tooth pitch and uses a binary rip/cross switch**
   (`sizing.rs:125,133`): `u_saw` jumps by `saw_rip_factor` at |into·grain|>0.7, pitch/tip are read
   nowhere. Real rip vs cross cutting differs by a factor 0.4–0.8 continuously with grain angle, and
   chip load per tooth (feed × pitch) is what binds/clogs. Interpolating `u(θ)` from the law's own
   Hankinson shape is a small, testable change (§4 L2).
5. **The missing interaction is sustained force, not a new cut kind.** A froe lever, a driven wedge, a
   sawyer's push-stroke and a drawknife pull are *seconds-long force applications*, while today's
   `Contact` is sized by a blow's energy (sizing "reads energy; impulse rides along",
   `work.rs:20,33`). The powered saw already solved the per-tick form of this (energy = power × DT,
   ADR-0062 `mech_saw.rs:271`); hand push/pull contacts need the same treatment with the player's
   hands as the power source (§4 L3). Without it, froe/wedge work either teleports (blow-sized cleave)
   or does nothing (lever force has no energy to spend).

---

## 1. The real thing

Pre-industrial log breakdown is a sequence with a strict economic order: **bark off only as needed →
square or split by fracture (cheap) → saw only what must be true (expensive) → crosscut to length
(cheap, short kerfs)**. Every step below gives tool geometry, forces/energies, rates and failure modes.
Rates marked [E] are bounded from the anchors in §1.7; no hand-sawing rate dataset was found in the
literature searched (see `docs/research/tool-work-calibration.md` §3 — the same gap applies here and is
recorded as an open measurement, not papered over).

### 1.0 Wood is not one material: anisotropy numbers (the whole game in one table)

Wood is orthotropic: L along fibres, R radial, T tangential. The pack already carries the right shape
(`data/materials/engineering.ron`, verified at this tip; green values, Wood Handbook FPL-GTR-282
Table 5-3a):

| Green wood | ρ (kg/m³) | E∥ (GPa) | E⊥ (GPa) | f_t∥ (MPa) | f_t⊥ (MPa) | f_c⊥ = `across` (MPa) | f_v∥ (MPa) | G_split (J/m²) | G_cross (J/m²) | G_shear (J/m²) | u_saw (MJ/m³) | rip | Bark (mm) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Spruce (`spruce_green`) | 800 | 9.2 | 0.9 | 61 | 0.5 | 1.8 | 6.9 | 250 | 9000 | 1400 | 60 | 0.65 | 8 |
| Pine (`pine_green`) | 820 | 8.8 | 0.88 | 56 | 0.5 | 1.8 | 6.2 | 250 | 9200 | 1400 | 60 | 0.65 | 18 |
| Birch (`birch_green`) | 840 | 8.1 | 0.8 | 66 | 0.7 | 1.9 | 7.6 | 250 | 10000 | 1500 | 63 | 0.65 | 6 |
| Oak (`oak_green`) | 1000 | 9.0 | 0.9 | 90 | 0.8 | 3.4 | 10 | 300 | 12000 | 1500 | 113 | 0.65 | 20 |

Bark thickness and ring width are per-species in `data/flora/trees.ron` `growth: (ring_width, sapwood,
bark)` — spruce (1.8 mm, 90 mm, 8 mm), pine (2.2, 25, 18), birch (2.8, 120, 6), oak (1.6, 15, 20) —
but **sizing never reads them** (§3). Strength at grain angle θ is Hankinson's
`P·Q/(P·sinⁿθ + Q·cosⁿθ)`, n≈2 (Wood Handbook §5; `MatterLaw::hankinson`, `law.rs:85`).

Key ratios the player *feels*:

- Tension across the grain is **~100× weaker** than along it (0.5 vs 61 MPa spruce). A crack running
  along the grain opens bonds whose faces are ⊥ grain — they are the weak ones. This is already the bond
  model: `t_peak = tensile_at(angle(normal,grain))`, `g_c` lerps `g_split→g_cross` by `(n·g)²`
  (`bonds.rs:276`). Splitting works because the law says so, not because of a split special case.
- Fracture along the grain initiates at 60–350 J/m² and bridges to 0.4–4 kJ/m² steady-state over
  5–20 mm of crack growth (Gordon & Jeronimidis 1974; Smith, Landis & Gong 2003) [M-L]. Across the
  grain ≈9.2 kJ/m² measured in pine [M]. The pack's `g_split` 250 J/m² sits at initiation/early-bridging
  for a wedge-driven split — right for a *driven* crack, optimistic for a long free rive (bridging
  fibres must be severed as the crack opens; see lever/froe note in §1.3).
- Process-zone tension: the naive cohesive-zone length `E⊥·G_split/t⊥²` for spruce is
  0.9e9 × 250 / (0.5e6)² ≈ 0.9 m — far above the mm–cm scale over which the measured R-curve rises
  (5–20 mm). The pair (`f_t_perp` = 0.5 MPa bulk tension, `g_split` = initiation energy) therefore
  cannot both be the peak/area of one sharp cohesive law; real splitting tractions are fibre-bridging
  stresses well above bulk `f_t_perp` over a short zone. The law validator bounds the zone only to
  [1e-6, 10] m (`law.rs:254`), so 0.9 m passes today. Flagged for the matter-law owner (the pack rows
  already state the stand-in, e.g. `engineering.ron:652`); the hand-work plan uses `g_split` only
  through the existing Cleave sizing, whose fitted `FRACTURE_SHARE` absorbs the gap [F]. If bond
  softening (D4) lands, this pair must be re-derived together — see risk R3.

Failure modes that must remain *possible* in play (they are the gameplay):

- **Run-out / wind-split:** spiral grain or a knot turns the crack out of the intended plane; the board
  is firewood. Needs grain wander — today grain is one vector per solid (§3 gap G5).
- **Barber-chair:** a stem/log splitting vertically ahead of a cut under tension (felling context,
  ADR-0047 Limits). For hand work: a riven bolt that splits past the froe line when levered past the
  split point. Same longitudinal-tear law, deferred with ADR-0047's.
- **Blade bind:** green wood kerf closes behind the blade (drying + springback); pitch too fine for the
  chip load packs the gullets. Real sawyers wax the blade and use set teeth; the game's kerf is a
  clean subtracted slab today — bind would need kerf-closure force, deferred (§6).

### 1.1 Debarking (peeling bark off a felled stem or log)

**When:** bark "slips" when sap rises (spring/early summer for pine/spruce in northern practice):
the cambium is wet and weak, adhesion is low. In winter/frozen bark it must be chopped or adzed off
and will take fibres with it [M craft consensus; timing in Silviculture/handbook practice]. Season is
not simulated in Creëer (no moisture/season adhesion field) — see §6 deferral D2.

**Tools (geometry):**

| Tool | Form | Motion | Energy per pass |
|---|---|---|---|
| Bark spud | flat steel blade ~30–50 mm wide on a 150–300 mm handle, pushed down the stem | tangential push along grain, blade under bark | hand push 50–150 N × travel; separation work is cambium shear, ~1–5 J/m² of bark when slipping [E], an order more frozen |
| Drawknife | blade 200–300 mm long, handles both ends, bevel toward worker | two-hand pull toward body along grain | similar; pull force 100–300 N peak [E] |
| Axe/adze peel | existing axe, grazing blows | tangential chopping | blow-sized; wastes fibres, fastest in frozen bark |
| Ringing + lever (fuelwood) | axe ring cut, spud lever | circumferential notch then peel sheets | — |

**Numbers:** bark mass fraction of a stem is roughly bark-thickness × surface / volume: spruce 8 mm on
Ø300 mm ≈ 10% of volume [E from flora data]. Peeled bark is a useful material (tinder, roofing,
cordage bast) — in game terms a mass-conserved strip of the *species'* bark material (today always
spruce bast; L1 fixes the species). Debarking a 3 m × Ø300 mm spruce by spud when slipping: a few
minutes of pushing/pulling cycles [E extrapolated from hand-work rates; no published time study found].
Debarking is **not** done skillfully for its own sake in most traditions: it is done (a) before hewing
a clean face, (b) for fuelwood seasoning (drying), (c) to harvest bark. For the game loop: peel before
hewing/sawing so the face you work is sapwood, and so chips don't contaminate dust.

**Physics for the engine:** bark/sapwood separation is a Mode-II-ish shear crack along the cambium at
the bark/sapwood interface, energy per area `G_bark` (new law field, green slipping ≈1–20 J/m² [E];
frozen/dry an order higher). A tangential contact (edge or blunt face moving ∥ grain, normal ⊥ surface)
pays `G_bark × patch_area` + friction; removal depth is capped by bark thickness (peeling deeper cuts
sapwood — costs cross-grain severing energy instead, which the wedge path already prices).

### 1.2 Hewing a log square (broad axe / axe + adze)

**Method (historical, e.g. USDA Ax Manual tradition; Weisgerber 1999):**

1. **Lay out.** Debarked log on low trestles/skids, log dogged (spiked) so it cannot roll. On each
   end, scribe the square: find the largest square inside the end circle (for ØD, side ≈0.707·D for
   full square; hewers leave waney corners or cut "cant" smaller), snap a chalk line along the log on
   both faces to be cut (two-opposite-faces first method: score flat spots, roll 180°, score opposite;
   then the other two faces — "score and juggle" is the fast expert variant where the square is
   established by scored flats, not full scribed lines).
2. **Score (juggling cuts).** With the broad axe (or felling axe for small work), chop a series of
   notches *along* the line, each notch a few cm deep, spaced a few cm apart, angled so the chip
   between notches will tear out to the line. "Juggling" = the alternating shallow cuts whose floors
   define the face; the standing fibres between them are the waste.
3. **Hew:** swing along the face, overlapping cuts, each blow taking the ridge between scores; the
   broad axe's flat cheek rides the scored face and steers the edge. Finish with adze or axe slicing
   *with* the grain (90–0 Type I chip, §1.4) to clean the face; check with a straightedge/winding
   sticks and a try square at the ends.
4. **Roll 90°/180°, repeat** for each face. Corners go from round to square; the last face often needs
   the log re-dogged by the worked faces.

**Tool geometry [M]:** broad axe — head 1.5–2.5 kg, edge 200–250 mm long, *single* bevel (one flat
cheek), grind angle ~25–30° total (≈12–15° bevel against the flat cheek) [M/E from tool listings and
Ax Manual tradition]; felling axe edge 90–127 mm at ~25° included (repo: 90 mm, 25°, `tools.ron:28`).
Hewing blows are lighter and more controlled than felling blows: effective energy per blow maybe
60–150 J [E], cadence 25–35/min sustainable (FAO forestry physiology via `strike.rs:33`) [M].

**Physics:** hewing is the two-cut chip cycle of §1.4 repeated along a line: a 45°-ish score notch
starts a Mode-I crack ahead of the edge along the grain; the following blow along the face meets that
crack and the chip tears out at `G_split`, not by severing every fibre. The flat face is where the
crack floors lie — i.e. the face emerges from crack geometry, exactly as `chip_out` already models
locally (`chip_out.rs`: strip between two cuts within 0.25 m along grain splits off at the shallower
floor when the fracture share pays `g_split × length × width`). Hewing to a line is therefore
*already* the notch+chip_out loop played repeatedly with aim following a chalk line; what is missing
is (a) a broad-axe-shaped wedge (long edge, shallow one-sided bevel — data + sizing clamp, §3/L4),
(b) the chalk line itself (§4 L5), (c) enough blows at the right cadence to feel methodical (§5).

**Yield arithmetic [E]:** squaring Ø300 mm to 212 mm square removes the four round segments:
circle area 0.0707 m², square 0.0450 m² → 36% of the log leaves as chips/slabs. Hewing to a 200 mm
cant: 44% loss. This waste is *why* sawing replaced hewing where sawyers were cheap — and why the
game's first beams should be hewn (fast, wasteful) and first true planks sawn (slow, saving wood).
Mass ledger must show chips = removed volume × density, as today (`contact_work.rs:162`).

### 1.3 Splitting along the grain: wedges + maul, froe, glut

**Wedge + maul (fuelwood and turnery bolts, coopering, shingles):** drive an iron or wooden wedge
into the end grain (or side) with a maul (2–4 kg head, hickory) [M listings]. Once a crack exists,
propagation is fracture-limited, not severing-limited: Ennos & Oliveira (2021) split hazel poles with
7–40° steel wedges and found *blunter, wider, smoother* wedges split up to 3× more efficiently once
cracked [M] — the exact qualitative law already in Cleave sizing (no `(tanα+μ)` denominator,
ADR-0048). A straight-grain Ø300 mm × 400 mm bolt: crack area to split lengthwise ≈0.3×0.4=0.12 m² ×
250 J/m² ≈30 J of fracture work; with wedge/friction/impact losses a full maul blow (125–250 J)
splits it in 1–3 blows [E consistent with fuelwood practice]. Knots/spiral grain multiply this several-
fold or fail the split (run-out, §1.0).

**Froe (shingles, laths, staves):** an L-shaped blade (20–30 cm blade, handle at right angles) laid on
the bolt end along the grain, struck once with a mallet to start, then *levered* sideways by the long
handle — sustained force, mechanical advantage ≈ handle length / blade bite ≈3–5× [E from geometry].
The split follows grain wander; the worker steers by eye, twisting the froe to correct drift. This is
the canonical *sustained-force* contact the engine lacks (§0 finding 5): no blow energy exists after
the start tap; work is `∫F·dx` of the lever arc. A shingle bolt (Ø300 × 400 mm) rives into 8–16
shingles in ~1–2 min of levering [E].

**Glut/wedge row (timber riving):** for boards/staves from large bolts, a row of wedges is driven along
a scribed line, then levered in sequence ("drawing" the split) so the crack runs straight. Same
physics: crack area × `g_split`, paid by wedge driving work `Σ F·δ`, δ = wedge advance per blow.

**In engine terms:** maul+wedges-for-fuelwood is Cleave-by-blow today (wedge tool presents the profile;
strike energy sizes crack area). The froe/lever case needs per-tick energy = hand force × hand travel
along the split, i.e. the L3 sustained-contact mode. A *physical wedge-as-intermediate-body* (wedge
solid penetrates, bond tick prices the opening force) is the purest LAWS-5 form but couples the bond
tick to a tool body — deferred behind L3-option-(a) (§4); blow-sized cleave is the honest first step
because it conserves the same ledger (fracture share of supplied work).

### 1.4 Cutting physics primer (why notch vs cleave vs saw differ)

Wood-cutting types (Franz 1958; McKenzie 1961; Kivimaa 1950; reviewed Naylor & Hackney 2013) [M]:

- **90–0** (edge across grain, motion ∥ grain): fibres split ahead (Type I), lowest force — the axe
  chip mechanism: score at ~45°, crack runs ahead along grain, level cut meets it, chip tears out.
- **0–90** (edge ∥ grain, motion ⊥ grain): tensile fibre failure; forces ~2–5× the favourable
  orientation; latewood ~3× earlywood.
- **90–90** (edge and motion ⊥ grain, end grain): highest force; every fibre severed.

Measured grain-direction effect on cutting force: max/min ≈3 (Kivimaa, birch), ≈2 in beech LVL milling
(Goli et al. 2018), 1.34–3.73 across five species (Curti et al. 2021), up to ~5× favourable→unfavourable
in green beech orthogonal cutting (Curti et al. 2018) [M]. The engine's `u_saw` rip factor 0.65 and
notch/cleave split sit inside these bands; L2 makes the saw's angle dependence continuous because the
measurements are.

**Wedge-driving work (notch):** driving a wedge (half-angle α, engaged length `L_eng`) to depth p
against mean severing pressure σ̄ = 3.2·`f_c⊥` [F jointly fitted, ADR-0048], friction μ (pair data,
steel–wood 0.30 [M]) and dullness `m_r=(1+√(r/r₀))/2`, r₀=10 µm [E from McKenzie & Cowling √r law]:
`W(p)=σ̄·m_r·L_eng·(tanα+μ)·p²`; `p=√(η·E_useful/(σ̄·m_r·L_eng·(tan(α)+μ)))`, η=0.28 [F]. Steel axe
241 J → 15.3 mm in spruce, 9.9 mm in oak wood at 4.6 MPa [M-banded, ADR-0048]. This is the hewing/
scoring blow. Note the `max(0.5·45°)` half-angle floor in sizing (`sizing.rs:258`) — a broad axe's
~12° bevel cannot be expressed until L4.

**Cleave:** crack area `A=0.45·E_useful/g_split` [F share], reach = A/split-width. One full steel blow
cleaves a log-length split in spruce — fitted so, and the fit is labelled. For hand riving this is the
right *shape* (energy→area) with a fitted share that L-tests must keep honest against §1.3 arithmetic
(§1.3 says 30 J fracture in a 125–250 J blow → share 0.12–0.24 of *fracture* work; 0.45 includes
wedge/friction losses absorbed — the implementer should re-derive the band when L3 lands sustained
contacts, where the denominator is measured hand work instead of blow energy).

### 1.5 Sawing: pit saw, frame saw, two-man crosscut, bow saw

**Anatomy common to hand saws:** blade thickness ~0.8–1.5 mm historic (pit/frame blades thicker,
~1.5–2.5 mm), tooth *set* (alternating bend) adds 0.3–0.6 mm per side, so **kerf = blade + 2×set ≈
2–4 mm** [M/E from saw-making practice; repo bow saw kerf 2.2 mm, pitch 8 mm `tools.ron:31` ✓].
Tooth pitch: rip ~5–8 mm (4–5 TPI historic pit/frame), crosscut ~3–5 mm (6–8 TPI) [E]; gullets must
clear chips: chip volume per tooth ≈ feed-per-tooth × kerf × depth-of-cut must fit gullet area —
the binding constraint when pitch is wrong for species/depth. Rake angle: rip teeth near-straight
(0–15° rake, cut on push/pull both ways on two-man saws), crosscut teeth hooked (~15–25°) with
knife/variable-tooth geometry [M saw-making]. Stroke: one-way travel 0.35–0.65 m sustained, 40–70
cutting strokes/min, average cutting force 30–90 N in dry softwood Ø200–300 mm (peaks 80–150 N),
return 10–40 N, work per cycle 15–75 J [M-L/E, tool-work-calibration §5].

**Pit saw (rip-sawing boards from a log, the pre-industrial mill):** log dogged horizontally over a
pit (or on high trestles, "sawbuck" frame) at waist-to-chest height; a two-man pit saw blade 1.2–1.8 m
long hangs vertically, top sawyer stands on the log guiding and pushing down, bottom sawyer in the pit
pulling. The top man steers to the chalk line; wedges keep the kerf open on the waste side; the board
falls free when the cut completes. Two men → sustained mechanical power ≈2×75–100 W ≈150–200 W into
the cut [E from human sustainable power, §1.7], minus return-stroke and friction losses.

*Rate check [E]:* rip a 3 m board 250 mm wide: kerf volume = 3.0×0.25×0.0025 = 1.9e-3 m³. At gross
specific energy 39 MJ/m³ (spruce rip = 60×0.65) → 73 kJ → at 120 W net into kerf ≈10 min per board.
At the optimistic power-saw band (5–35 MJ/m³) 1–5 min. Historically a pair of pit sawyers produced on
the order of 100–200 board-feet/day (1 board-foot = 144 in³ = 2.36 L; a 3 m × 250 × 25 mm board =
18.8 L ≈8 bf) → ~15–25 boards/day → **13–25 min/board at a 10-hour day** [E consistent with the
energy arithmetic]. The pit saw is *slow*; that slowness is the progression pressure toward the G3.1
powered mill, and the doc's §5 must not wish it away.

**Frame saw (schnell-/gestell-säge, bow/frame):** H-frame or bow tensioning a 0.55–0.9 m blade, one
man, log on trestles at waist height (sawhorse), cutting strokes 40–70/min. Slower than pit pair
(one man, shorter stroke) but no pit crew. The repo bow saw (607 mm blade, 74 J swing-law energy,
~126 strokes / 24 mm reach per stroke for Ø300 spruce crosscut, ADR-0048) is this family — except its
energy comes from the *swing* law, not a push-stroke law (§3 gap: stroke work at the handle is
15–75 J/cycle [M-L], and L3 replaces swing energy with hand-work energy for push/pull strokes).

**Two-man crosscut (felling/bucking to length):** long blade (1–1.8 m) with handles both ends,
log on a sawbuck/trestle (or stub), men opposite, ~30–50 strokes/min combined [E]. Crosscutting a
Ø300 mm log to length: kerf volume = 0.3×0.3×0.0025≈2.3e-4 m³ × 60 MJ/m³ ≈14 kJ → at ~100 W net ≈
2–3 min [E]. Crosscut is the *cheap* saw cut (short kerf path); rip is the expensive one (long path).
Creëer order-of-operations should therefore be: crosscut bolts to length first (minutes), then hew/rive
or rip (tens of minutes real; compressed in game, §5).

**Sawdust:** mass = kerf volume × density, conserved into one heap (`mech_saw.rs:338` one-heap merge for
powered; hand path `lay_bulk` per strike, `contact_work.rs:242` — many small entities; L6 play-test
should confirm heap merging for hand sawing too, or accept per-stroke entities at ≤1/s).

### 1.6 Energy/time budget per operation (the table G3 targets must respect)

Reference log: Ø300 mm × 3 m spruce green (ρ800): volume 0.212 m³, mass ~170 kg.
Human sustainable mechanical power: ~75–100 W/man over hours, 150–250 W for minutes [M physiology;
FAO forestry work literature]. Blow cadence 25–35/min [M]; saw strokes 40–70/min [M-L].

| Operation | Work to pay (real) | At human power | Repo-model outcome today | G3 feel target |
|---|---|---|---|---|
| Debark 3 m log (spud, slipping) | `G_bark`×area ≈ (1–20 J/m²)×2.8 m² ≈3–56 J + friction (hands do metres of travel) | 1–4 min of push/pull cycles [E] | Peel exists, 4 mm fixed, wedge-grazing only | ~30–60 s with spud |
| Hew Ø300→212 mm square, 3 m | severing integral along ~12 m of scored lines; chips 36% vol | tens of minutes expert [E] | Notch 15 mm/blow + chip_out; no broad axe/chalk yet | 2–4 min (see §5 compression) |
| Rive Ø300×400 mm bolt ×8 with froe | crack 8×0.12 m²×250 ≈240 J fracture + lever travel | 1–2 min [E] | Cleave-by-blow: 1 blow splits log-length (fitted) | 1–2 min |
| Crosscut Ø300 to length | kerf 2.3e-4 m³ ×60 MJ/m³ ≈14 kJ | 2–3 min two-man [E] | Toothed: E/u per stroke; bow saw ~126 strokes/Ø300 | 1–2 min |
| Rip one 3 m board (pit saw pair) | kerf 1.9e-3 m³ ×39 MJ/m³ ≈73 kJ | 10–25 min pair [E] | Toothed rip ×0.65 binary | *deliberately slow* → powered mill payoff; game target 2–4 min (compression knob §5/§6 Q1) |
| Cog slab: crosscut 80 mm slab + saw outline + bore centre | crosscut share + outline kerf (~1.5 m path × 0.08 deep × 0.0025 ≈3e-4 m³ ×60 ≈18 kJ) | 3–6 min [E] | pieces exist (crosscut, Wedge outline, Auger bore) | 1–2 min (G3 plan) |

The honest conclusion: **the G3 "1–2 min per log/cog by hand" target is a compression of roughly
3–10× against pit-saw reality for ripping, and roughly true for crosscutting/riving.** §5 proposes
where the compression lives (stroke cadence + hand-work-per-stroke at the top of measured bands,
two-man cooperation) and §6 puts the remaining factor to the user as a design question, because
LAWS 11 forbids buying the feel by faking the physics silently.

### 1.7 Human power and fatigue (what limits the player, in data)

- Swing law (in repo, `strike.rs`): spin ∝ inertia^-0.27 (Cross & Bower 2006), 23.9 m/s mean on a
  1 kg × 0.65 m rod (Muggenthaler 2018; men 14.0–35.5 m/s, Trinh 2018) [M]. Catalogue axe: 241 J
  rotational, ~218 J effective [repo]. Cycle 2.0 s (30 strokes/min sustained, FAO) [M].
- Push/pull work (sawing, spud, drawknife, froe lever): sustainable ~75 W/man [E]; the carry law's
  spare force (`carry::plan_spare`, used by `raise_time`) is the repo's existing human-force ceiling
  for held loads — L3 should reuse it, not invent a second human.
- Fatigue: no fatigue state exists in the player model today (G9 needs). Hand work therefore cannot
  throttle by tiredness yet; pacing comes from cadence/cycle laws (swing cycle, stroke rate) which are
  *rhythm* limits, not stamina. Recorded as deferral D3; do not add a stamina bar (LAWS 8: no magic HUD
  knowledge — fatigue if modelled must show as slower hands/arms, i.e. through the carry/swing law).

### 1.8 Cog slabs (thick sections for gear teeth — the G3.1 Phase-2/4 bridge)

Windmill/waterwheel cogs are individual teeth (hornbeam/oak, end-grain out) pegged into a rim; each cog
starts as a thick slab/bolt portion: crosscut a 60–100 mm slab, scribe the tooth profile (square +
taper), saw the outline, bore/peg hole. The slab is *end-grain thick* — crosscut energy is the full
`u_saw` (not rip), outline sawing is mixed grain as the blade turns corners (L2's continuous `u(θ)`
pays off here), and the bore is Auger (exists). No cog-specific code: slab = crosscut component,
outline = Toothed strokes + Wedge dressing, peg hole = Bore. The Phase-2 close-up carving jig /
radial-symmetry draft guide (G3 plan) supplies the scribed pattern; the pattern transfer to wood is
the chalk/scribe mark of §4 L5 (in-world aid, player-placed).

---

## 2. Prior work in games, engines and papers

### 2.1 Fracture / cutting science (taken = already in tree, adapted = proposed here)

| Source | What it does | For Creëer |
|---|---|---|
| Franz (1958); McKenzie (1961); Kivimaa (1950); Naylor & Hackney (2013) review; Wyeth/Goli/Atkins (2009) | Chip types by edge/motion vs grain; Type-I split-ahead at 90–0 is the axe mechanism; forces 2–5× by orientation | **Taken.** Sizing's notch/cleave split (ADR-0048); L2 interpolates saw `u(θ)` on the same measurements |
| Gordon & Jeronimidis (1974); Jeronimidis (1980); Smith, Landis & Gong (2003) | Along-grain initiation 60–350 J/m², R-curve bridging to 0.4–4 kJ/m²; across ≈9.2 kJ/m² (pine) | **Taken as data.** Stored `g_split/g_cross/g_shear`, never K-derived (ADR-0056). Bridging steady-state argues for L3's lever work continuing to pay after initiation |
| Ennos & Oliveira (2021, doi:10.2218/jls.3031) | Wedge splitting of hazel: blunter/wider/smoother wedges ~3× more efficient than sharp once cracked | **Taken qualitatively.** Cleave has no `(tanα+μ)` term; maul/wedge tool rows should use blunt wide geometries (§4 L3) |
| Atkins (2009) *The Science and Engineering of Cutting*; Atkins (2016) slice–push | Cutting = shear-plane stress τ + separation work R per area, by grain direction | **Taken as data fields** (`r_*, tau_*` in `MatterLaw`); gross `u_saw` still spends in sizing until leaner law lands (ADR-0056 Limits) |
| Sutherland–Hodgman clipping (1974) via Ericson | Exact convex half-space clip, deterministic f64 | **Taken.** The solid engine's Plane/Wedge/Bore primitives (ADR-0046) |
| Cohesive-zone fracture (Anderson, *Fracture Mechanics*) | Traction–separation: peak `t⁰`, area `G_c`, zone `E·G_c/t²` | **Taken as bond shape** (ADR-0059). Softening branch (partial damage) deferred — the crack-advance programme in §4 L3 is written to survive its arrival |
| BeamNG JBeam (`beamDeform`/`beamStrength`) | Separate permanent-set and break thresholds per beam | **Taken (semantics).** Two thresholds in physics dress; W3-2 shipped break-end (damage 0/1) |
| NVIDIA Blast ExtStress | Pre-fractured chunks + support graph, per-bond tension/shear limits | **Taken (shape).** Bond graph derived from CSG faces instead of pre-fracture (ADR-0059) |
| Orlowski et al. (2022); Hlásková et al. (circular-saw beech/pine specific energies) | Measured sawing specific energies, feed/tooth effects | **Taken for bands.** Supports L2 pitch/feed term as a bounded factor, not a new law |

### 2.2 Games (what works, what is fake, what to copy/avoid)

| Game | How wood breakdown works there | Verdict for Creëer |
|---|---|---|
| **Teardown** (Dennis Gustafsson, 2022) https://store.steampowered.com/app/1167630/Teardown/ | Voxel-brick solids; cutting separates 6-connected islands; unsupported islands fall | **Copy the consequence** (island splitting — already in via bond components, ADR-0046). **Avoid the representation** (voxel blobbiness kills 2.2 mm kerfs/planks; rejected in ADR-0046) |
| **Vintage Story** (Anezka, 2016–) https://www.vintagestory.at/ | Block world; axe/saw are recipe tools with durability; logs→planks by recipe/crafting grid; no grain | **Avoid.** Recipe conversion is exactly the magic LAWS 7/9 bans. Its progression gating (copper→bronze…) is a useful *feel* reference only |
| **Valheim** (Iron Gate, 2021) https://store.steampowered.com/app/892970/Valheim/ | Trees/parts have HP; fallen logs are rolling cylinders you can build on; no directional fracture, no sawing | **Copy:** logs as real rolling/sawable bodies in the world. **Avoid:** HP damage — Creëer's section/bond failure is the honest version |
| **Space Engineers** (Keen, 2013) https://store.steampowered.com/app/244850/Space_Engineers/ ; **Medieval Engineers** (Keen, 2015) | Voxel/block construction; structural integrity graphs; welding/grinding are timed removals on blocks | **Copy:** integrity-graph thinking (support/bond graphs). **Avoid:** timed bar removal (LAWS 8) and block-quantised members |
| **Besiege** (Spiderling, 2020) https://store.steampowered.com/app/346010/Besiege/ | Build from physics parts; saws are spinning discs that cut by contact | **Copy:** tool-as-body contact cutting (its disc is our powered saw's ancestor). **Avoid:** no material law — any disc cuts anything |
| **Stormworks** (Geomand, 2018) https://store.steampowered.com/app/573090/Stormworks/ | Voxel vehicles; resource cutting is scripted/mission-based | **Avoid** for breakdown; irrelevant beyond voxel-building caution |
| **Kenshi** (Lo-Fi, 2018) https://store.steampowered.com/app/233860/Kenshi/ ; **Enshrouded** (Keen, 2024) | No simulated woodworking (Kenshi) / voxel terrain with block trees (Enshrouded) | **Avoid/ignore** — no transferable mechanism |
| **TerraFirmaCraft** (Minecraft mod) | Survival progression with tool tiers, charcoal, knapping minigame | **Avoid** minigame abstraction; **note** its early-game pacing (stone→copper) as a difficulty reference only |
| **Farming/forestry sims** (e.g. Farming Simulator, Lumberjack!/Chainsaw simulators) | Harvester heads: animated cut-to-length, logs spawned perts | **Avoid.** Scripted animation is the anti-pattern LAWS 3/5 exist to prevent; useful only as "what players tired of" evidence |
| **BeamNG.drive** (BeamNG GmbH) | JBeam soft-body fracture by beam strain | **Adapted already** for bond semantics (above); not a woodworking reference per se |

No shipped game was found that simulates grain-direction fracture + kerf sawing + human stroke work
together. The nearest mechanisms (Teardown islands, Besiege contact discs, Blast/JBeam bonds) are each
already adapted in-tree. That absence is recorded per law 12 ("adapt before inventing"): the hand-work
programme invents only the *sustained-force contact* (§4 L3), for which the powered-saw per-tick energy
pattern (ADR-0062) is the in-tree precedent.

### 2.3 Craft/historical sources (the real-thing backbone)

- USDA Forest Service, *Ax Manual* (axe selection, edge care, hewing/felling practice; balance/carry
  datum quoted in `data/tools.ron:8`) — https://www.fs.usda.gov/ (manual title search).
- Weisgerber, *An Ax to Grind* (USDA FS, 1999) — notch geometry, 45–50° face cut.
- Moxon, *Mechanick Exercises* (1703–04) and Roubo, *L'Art du Menuisier* (1769–74) — pit-saw and
  frame-saw practice, sawyer posture, kerf/wedge discipline (primary historical accounts).
- Salaman, *Dictionary of Woodworking Tools* (1975) — froe, glut, pit saw, broad axe dimensions.
- Underhill, *The Woodwright's Shop* (1983) — hewing/sawing bench practice (modern craft synthesis).
- Wood Handbook FPL-GTR-282 (2021) https://www.fpl.fs.usda.gov/documnts/fplgtr/fpl_gtr282.pdf —
  green strengths, Hankinson, specific energies (in-repo row citations).
- FAO forestry physiology via `strike.rs` (Hannover-Münden stroke-rate measurement, 25–35/min).

Note on links: several publisher/agency URLs returned 403/429 to the research fetcher on 2026-12-12
(the Wood Handbook PDF returned 502). Deep links above are the canonical document URLs as cited in-tree;
where a fetch could not confirm a page, the *bibliographic* citation (author/title/year) is the source
of truth and the link is a finder, not evidence. No number in §1 rests on an unfetched URL alone — each
is either [M] from the in-tree research doc `docs/research/tool-work-calibration.md` (which fetched its
sources) or labelled [E]/[F] with its derivation stated.

---

## 3. Mapping onto Creëer (verified in code at this tip)

### 3.1 What exists — per process

| Process | Existing path (file:line) | Law/data it reads | State |
|---|---|---|---|
| Debark (peel) | `sizing.rs:177` grazing Wedge on Bark → `SolidCut::Peel`, depth `BARK_PEEL_DEPTH=0.004` (`work.rs:89`), radius clamp 0.10–0.28 m; `ops.rs:176 apply_peel` shaves Bark faces in box; strip laid `contact_work.rs:316` (always `spruce_bast`) | surface tag only | **Partial.** No species thickness, no blunt/tangential peel, strip species hardcoded |
| Hew square | Wedge→Notch (`sizing.rs:257`, depth integral, §1.4) + `chip_out.rs` strip release between cuts (reach 0.25 m, budget `g_split×L×2W` vs `FRACTURE_SHARE·E`) | `f_c_perp`, `g_split`, Edge | **Works locally.** No broad-axe geometry (half-angle floor, `sizing.rs:258`), no chalk line, score/juggle spacing is player's aim discipline |
| Split (wedges/maul) | Wedge aligned grain>0.72 or end-grain → Cleave Plane, kerf 1.2 mm, `A=FRACTURE_SHARE·E/g_split` (`sizing.rs:205`) | `g_split` | **Works as blow-sized cleave.** No driven-wedge body, no lever (froe) sustained force |
| Rip/cross saw (hand) | Toothed → Saw Plane (`sizing.rs:124`): `V=E/u_saw`, reach `√(V/kerf)`, rip ×0.65 if `|into·grain|>0.7` (binary); pitch/tip ignored | `u_saw`, `saw_rip_factor`, kerf/length | **Works, coarse.** Binary angle, no pitch/feed, swing-law energy not push-stroke work |
| Powered saw/cam | `mech_saw.rs` per-tick `power_w·DT` → same `apply_contact` (ADR-0062); motoring torque constant `14·R` | `u_saw` via shared sizing | **Works.** Hand push-stroke analogue missing (L3) |
| Crosscut to length / cog slab | same Toothed path across grain; Auger bore for peg/axle holes (`sizing.rs:56`) | `u_saw`, `u_bore` | **Works.** Slab outline = successive strokes (player aim) |
| Grain | `SolidBody.grain: Option<DVec3>` one vector (`mod.rs:174`); bonds Hankinson + `(n·g)²` lerp (`bonds.rs:276`); face tags CutWood/Split/Bark (`clip.rs`) | `MatterLaw` | **Good first order.** No wander/knots/spiral (G5) |
| Bonds / separation | derived internal bonds, damage 0/1, `components()` BFS (`bonds.rs:190`); `SolidCut::Sever` message | `t_peak` scatter CoV 25% (ADR-0059) | **Works.** No softening branch; tick prices bond-row stations only |
| Supports/trestles | player-built parts (existing building); friction pairs from `data/friction.ron` (wood self 0.5) | pair table | **Emergent already.** No sawhorse entity needed (LAWS 1) — a trestle is parts+bonds |
| Drafting/staking | Folio 2D sheets, stake+chalk guides, snap (`draft.rs`, ADR-0044) — client-local, not saved/replicated (ADR-0044 Limits) | — | **Exists for structures.** Not a surface-marking aid for a log (L5) |
| Human power | swing law + 2 s cycle (`strike.rs`); carry spare force (`carry.rs::plan_spare`) | Cross&Bower | **Blows covered.** Push/pull stroke work not yet a contact energy source (L3) |
| Save/protocol | `SOLI` shape truth (ADR-0057), `MECH` v16, `SolidCut` messages with revision (rule e) | — | Marks (L5) need one new trailing spec field; everything else is data |

### 3.2 Gaps (numbered for §4)

- **G1 Peel fidelity:** species bark thickness/adhesion not in sizing; depth fixed 4 mm; Blunt tangential
  (spud) refused on wood ("only bruised", `sizing.rs:155`); laid strip species fixed to spruce bast;
  loose-solid tiny removals lay no chips below 1e-4 kg (`contact_work.rs:242`, W3-10 remainder).
- **G2 Saw angle/pitch:** binary rip switch; pitch & tip radius carried in profile but unread;
  kerf closure/bind absent; hand-saw energy is swing-law (74 J) not stroke work (15–75 J [M-L]).
- **G3 Sustained force:** `Contact` energy is per-blow; froe lever, wedge-row drawing, spud push,
  drawknife pull, saw push-stroke and two-man cooperation have no per-tick/per-stroke work source
  except the powered path's.
- **G4 Broad-axe/hewing geometry:** symmetric V-wedge cut + 45° half-angle floor; long-edge (200 mm)
  engaged-length benefit exists via `L_eng` but the flat-cheek referencing (one-sided bevel) does not.
- **G5 Grain field:** uniform vector; no spiral grain, knots, taper divergence, reaction wood.
  Bonds therefore cannot deflect a crack (run-out impossible). Largest realism gap; also largest risk.
- **G6 Chalk/scribe marks:** no in-world surface mark entity exists (client chalk *preview* was deleted
  under LAWS 8, ADR-0053 — correctly, as magic knowledge). A player-drawn mark is allowed (law 8 aid
  test: "a thing in the world that the player put there") but unbuilt.
- **G7 Two-hand tool work:** two-man saw / drawknife need two grips (one blade, two players or two
  hands). Two-handed carry of long parts exists (ADR-0036 Holding); a saw blade held by two players
  pushing in phase is untested. Solo workaround (frame saw on trestles) covers the first slice.

### 3.3 What must stay generic (law 7 guardrails for the implementer)

- No `Hew`, `Rive`, `Debark`, … functions/types/menus. Outcomes are `WorkKind` descriptions of what
  the contact *did* (`work.rs:41`) — display strings only, never branched on.
- New tool rows are data (`data/tools.ron` recipes → `Item::Made` pieces with Edge/WorkingEnd,
  `tools.rs:71`). Broad axe/maul/froe/spud/wedges/pit-saw-blade are recipes, not code.
- New law fields land in `MatterLaw` (`law.rs:17`) with per-row sources + validator ranges, never as
  code constants (the remaining fitted *process* constants stay labelled in `calibration.rs`).
- Trestles/sawhorses/pits are player-built matter (parts, bonds, dug terrain). No "sawbuck" entity.
- Chalk marks affect *aiming only* if they affect anything (client-side snap to a player-placed mark is
  a law-8 aid; the server's `apply_contact` must stay mark-blind, exactly as it is preview-blind).

**The outcome the player sees:** a debarked log on trestles, scored flats and squared faces with chips
coming away at the shallow cut's floor, a riven board past a froe line, a sawn plank parting along a
chalk line with one dust heap — all from swinging, pushing and levering the same few tools.

---

## 4. Implementation plan (ordered, fail-first, one branch per step)

Budget frame for every step: worst server tick ≤5 ms (plan.md Phase B gate; aim 2–3 ms). Contacts are
human-paced (≤~2/s/player swing cycle; saw strokes ≤~1.2/s), each contact is one bounded plane/wedge
clip over ≤48-cell solids (`patch.rs` bounded patches; `chip_out` ≤50 probes). The tick risk is never
the contact itself; it is *bond derivation on commit* O(cells²) at 48 cells — already the standing
cost, gated by wake/near ticking (ADR-0059 validation). Each step states its added per-contact cost;
none adds per-tick work except L3's stroke accumulator (O(1)).

Save/protocol frame: `SOLI` shape-truth (ADR-0057) + `SolidCut` revision messages already carry every
cut; law/tool data ships in packs (no save impact); only L5 marks add a trailing spec field (one
optional section/field, migration in the one SOLI site, fixtures v-next). Protocol bumps ride with the
branch that needs them, once.

### L0 — Data rows: bark in the law, hand-tool recipes (no behaviour change)

- **Files:** `data/materials/engineering.ron` (law rows), `data/flora/trees.ron` (bark stays), `data/tools.ron`, `data/friction.ron` (as needed), `crates/creeer_materials/src/law.rs`, validator in `creeer_tools`/materials tests.
- **Data:** per wood law: `bark_thickness_m` (copy from flora `growth.bark` — single source: move it into the law and have flora read it, or validator-check equality; implementer's choice, one source wins), `bark_separation_j_m2` (slipping green 1–20 J/m² band [E], flagged estimate per row), bark material id per species (e.g. `spruce_bast` exists; add pine/birch/oak bast rows) + density. Tool recipes: broad axe (edge 0.21 m, bevel data), maul (Blunt head 3 kg), froe (Wedge edge 0.25 m + long handle piece), scaling wedge (iron, Wedge 40° blunt), wooden gluts, bark spud (Blunt wide face), drawknife (Wedge 0.25 m, two-grip), frame saw (Toothed kerf 2.8 mm pitch 6 mm length 0.9 m), pit-saw blade (Toothed kerf 3.2 mm pitch 7 mm length 1.5 m, two-grip datum), crosscut saw (pitch 4 mm). All as `Recipe` rows → items sized from law densities (`tools.rs:71`); harness test extended (mass exact, swing within bands as today).
- **Tests (pass immediately — data guards):** validator range checks (bark ≤ stem radius, separation >0); made-up-material test: a test-pack wood with invented bark values peels to its thickness with no code change (LAWS 2 check pattern, `law2_tests`).
- **Perf/save:** none (pack data).

### L1 — Peel to species: thickness-capped, tangential blunt included, species strip

- **Files:** `solid/work/sizing.rs` (peel branch), `solid/work.rs` (`BARK_PEEL_DEPTH` → law read), `solid/ops.rs apply_peel` (depth already parameterised), server `contact_work.rs lay_bark_strip` (species from solid material's bark id), `lay_bulk` threshold alignment for loose solids (the W3-10 remainder: any removal lays its matter).
- **Model:** Peel when (a) Wedge grazing on Bark (existing, cos<0.42) **or** (b) Blunt/Wedge contact with tangential motion on Bark: `|aim·normal| < 0.42` and aim has a grain-parallel component (spud/drawknife pull along grain). Depth = min(bark_thickness, energy-paid depth): paid area `A = η_p·E_useful / G_bark` (η_p process share, fitted band stated; separation work itself is tiny, friction dominates — label honestly), patch radius from contact size as today. Removal never exceeds bark thickness in one pass unless energy pays cross-grain severing — which routes to Notch sizing instead (peel-or-notch decided by depth paid vs thickness; keep the branch order peel→glance→cleave of ADR-0048 review).
- **Tests (fail first):** `a_spud_pass_removes_bark_to_the_species_thickness_and_no_deeper` (spruce 8 mm vs oak 20 mm logs: one pass leaves sapwood intact, mass = strip); `a_tangential_blunt_contact_peels_bark_and_a_square_blunt_blow_only_bruises` (Blunt ⊥ on bark ≠ peel); `peeled_strip_material_matches_the_stem_species` (oak log → oak bast strip, mass to 1e-9 kg); `zero_energy_peels_nothing` (existing zero-energy pin extended).
- **Perf:** same clip; one extra law read. **Save:** none (strip is ordinary item matter).

### L2 — Sawing: continuous grain angle + tooth pitch in specific energy

- **Files:** `solid/work/sizing.rs` (Toothed branch), `law.rs` + pack rows (`u_saw` stays cross-grain; rip factor becomes the θ=0 endpoint), `calibration.rs` (labelled pitch factor).
- **Model:** `u(θ) = u_cross · [rip + (1−rip)·w(θ)]` with `w(θ)=sin²θ` (BK-style blend already used for `g_c`; θ = angle between feed `into` and grain) × pitch factor `f(pitch)= (pitch/pitch_ref)^β` clamped to measured band β∈[0,0.5] [F — fitted to Orlowski/Hlásková bands, stated]. Stroke reach `√(E/(u(θ)·kerf))` as today. This replaces the binary `|into·g|>0.7` switch (`sizing.rs:133`). Endpoint pins must not move: pure rip and pure cross keep today's numbers for spruce (`u_saw` 60, rip 0.65) so ADR-0048/0056 validations stand.
- **Tests (fail first):** `saw_energy_interpolates_with_grain_angle_at_fixed_endpoints` (θ=0/45/90 monotonic, endpoints exact); `a_coarser_pitch_removes_more_per_stroke_at_the_same_energy_within_the_measured_band` (pitch 4→8 mm factor ≤ band top, and a *finer* pitch never beats rip endpoint); made-up-material law test (invented `u_saw`/rip drive both endpoints).
- **Perf:** one `sin` (det trig) per stroke. **Save:** none.

### L3 — Sustained-force contacts (push/pull strokes, froe lever, wedge driving)

The load-bearing step. Design: extend, don't fork. Two options, implement (b) then (a) only if play demands:

- **(b) Hand-work contacts emit per-stroke/per-tick `Contact`s with energy = hand work (recommended first).**
  A held blade/lever/tool in contact accumulates hand travel work `E_tick = F_hand·Δx` where `F_hand` is
  bounded by the existing carry spare force (`carry::plan_spare`) and `Δx` is the tool point's travel
  along its motion in the tick/stroke — the exact analogue of powered saw `power_w·DT` (ADR-0062), with
  the player's arms as the prime mover. Sizing unchanged (Toothed/Wedge/Blunt profiles read energy).
  Stroke cadence emerges from hand speed limits (carry law), not a timer. Two-man saw = sum of two
  players' hand work on one blade (two grips; G7 test with two avatars in test harness, solo frame saw
  is the one-player path). Froe lever: blade in contact along grain, handle travel sideways pays
  Cleave area progressively — crack advances per tick by `ΔA = η·F·Δx/g_split` instead of one blow's
  whole `FRACTURE_SHARE·E` (same ledger, finer grain).
- **(a) Physical wedge body + bond-load tick (deferred refinement).** Wedge solid driven by mallet
  blows (penetration from blow energy vs splitting resistance), opening force priced by `structural_severances`
  (ADR-0059, extended to sustained loads). Purest LAWS-5 form; needs bond softening to avoid pop-in.
  Write (b) so (a) can replace its energy source without touching sizing.

- **Files:** sim contact construction (`strike.rs`/carry-adjacent hand-work accumulator in sim, shared
  client/server like swing law ADR-0055); server contact emission (hand path alongside `apply_contact`
  callers in `contact_work.rs`); sizing: Cleave reach per-tick clamp (no whole-log teleport from one
  tick's lever travel — the patch is bounded by hand travel this tick, which is the anti-teleport).
- **Tests (fail first):** `a_pushed_saw_stroke_removes_kerf_volume_bounded_by_hand_work` (volume ≤
  Σ F·Δx / u_saw(θ) to tolerance; zero hand travel → zero removal, the powered-saw T2 stationary pin
  for hands); `a_levered_blade_advances_a_split_by_hand_travel_not_in_one_tick` (froe: split length
  after N small travels ≪ log length; mass = strips); `two_hands_on_one_blade_pay_twice_one_hands_work`
  (two-player harness); `a_saw_stroke_at_the_sustainable_cadence_crosscuts_a_300mm_spruce_log_in_the_measured_band`
  (pin the §1.6 band, wide, fail if outside by >2×).
- **Perf:** O(1) accumulator per held tool; contacts at stroke rate (≤~70/min/player worst) — trivial
  vs 5 ms. **Save:** none (contacts are messages as today). **Protocol:** none if hand-work stays
  server-derived from replicated motion (client predicts sound/animation only, per ADR-0055 pattern).

### L4 — Hewing to a face: broad-axe geometry + score-line discipline test

- **Files:** `sizing.rs` Wedge branch (half-angle: replace the `max(0.5·45°)` floor with the edge's real
  half-angle clamped to [5°, 45°] *for the cut shape*, with felling-notch regression pins), tool data (L0 broad axe), play scene.
- **Model:** broad axe = Wedge(Edge{angle≈25° total, length 0.21 m, radius 10–20 µm}) presented with
  flat cheek to the scored face. The sizing change is only the angle floor: today
  `half_angle = clamp(θ/2, 0.30, 0.55).max(0.5·π/4)` (`sizing.rs:258`) forces ≥22.5° regardless of edge.
  Letting θ/2 down to ~0.09 rad (5°) for a 25°-included broad axe (θ/2=12.5°=0.22 rad) makes shallow
  slicing cuts possible; the *face* still emerges from successive cuts + `chip_out`, whose floor logic
  (shallower groove governs) is the juggling physics. Felling must be re-pinned: axe θ=25° already
  yields half-angle 12.5° today?? — no: today the floor raises it to 22.5°, and ADR-0048 depths were
  calibrated *with* that geometry. **This is the risk:** changing the floor moves felling. Mitigation:
  keep cut-shape angle for the notch path, allow shallow angle only when edge length ≥0.15 m (broad
  axe data) — i.e. angle floor becomes a function of engaged geometry, stated and tested both ways.
  If regressions bite, defer L4's floor change and ship broad axe as a long-edge felling axe (still
  hews, less true). The test suite decides; the ADR addendum records the measurement either way.
- **Tests (fail first):** `scored_cuts_along_a_line_juggle_to_a_face_within_tolerance` (scripted:
  Ø300×2 m spruce on trestles, score every 40 mm, juggle; face flatness (max deviation from best-fit
  plane over middle 80% of length) ≤3 mm, waste volume within §1.2 band 25–45%, time at sustainable
  cadence within §1.6 band); `felling_still_falls_in_the_pinned_band` (ADR-0048 pins untouched:
  15.3 mm/blow spruce, 16–18 blows/Ø300).
- **Perf:** `chip_out` probes already bounded; hewing is many blows by hand (rate-limited). **Save:** none.

### L5 — Chalk/scribe marks (the in-world aid; precision is technology)

- **Files:** sim solid spec (`solid/mod.rs SolidBody` + `spec_codec.rs`), net solid codec, save `SOLI`
  migration (one site), server mark-laying contact (Blunt tangential on any surface with chalk/scribe
  tool piece → append mark), client rendering of marks on solid faces + optional aim-snap to marks.
- **Model:** a mark is body-local polyline points lying on the surface (projected to nearest face at
  laying time), stored trailing in `SolidSpec` like `external` bonds; rendered as chalk-white line
  geometry in the solid's frame (moves with the solid; cut away when its face is cut — marks whose
  supporting faces are clipped drop out on apply, mass-free). **Zero physics effect.** Server sizing
  must not read marks (LAWS 8: the aid guides the player's eye/hand, not the planner). Client may snap
  the *aim point* to a nearby mark segment while a saw/wedge is held (law-8 aid, like Folio snapping
  ADR-0044) — defer the snap to a follow-up; v1 is visual only.
- **Tests (fail first):** `a_mark_laid_on_a_log_survives_a_save_round_trip_and_a_cut_that_removes_its_face_drops_it`
  (codec/save, spec trailing-field migration v-next fixture); `marks_do_not_change_cut_outcomes` (same
  contact with/without marks → bit-identical `SolidCut`); `a_mark_moves_with_its_solid` (carry/roll).
- **Perf:** marks are O(points) render-only; server stores Vec per solid (cap points per solid in data,
  e.g. 512, oldest drop — state cap in the law/const comment). **Save/protocol:** one trailing optional
  field + fixture; protocol bump in this branch only.

### L6 — Workbench play slice: trestles, crosscut, cog slab end-to-end (proves L0–L5 together)

- **Files:** play scene (`creeer_server` play scenes, scripted player actions only — LAWS 12:
  "tests play the game"), starter trestle Folio/data if needed, art tokens for new tools (Factorio-like,
  smooth, workwear palette per `docs/art-style.md` §7 budgets; tool ≤2k tris LOD0).
- **Slice:** fell→debark (spud)→trestles→crosscut 3 bolts→hew one square→rive one bolt (froe)→rip one
  board (frame saw)→cog slab (crosscut thick, scribe pattern via L5 marks, outline saw, bore centre).
  Assertions are physical outcomes in bands (§1.6), mass conserved bolt→products+chips+dust to 1e-6,
  worst tick in scene ≤5 ms.
- **Tests:** the scene itself is the test (fail-first: write scene assertions before L3/L4 land; red
  until the chain works). Bench: scripted play via `--play-bench` pattern, timing output reported.

### L7 — ADR addendum + future-improvements entries (paperwork step, same branch as L6)

- Addendum to ADR-0046 (preferred over a new number, per rules for parallel ADR numbering) recording:
  sustained-force contacts (L3), peel/saw model changes (L1/L2), broad-axe angle decision (L4 with its
  measurement table), marks (L5). "Measured and rejected" table must carry every variant tried
  (e.g. physical-wedge-first, pitch-factor forms, angle-floor options).
- Rows proposed for `docs/future-improvements.md` (§6 lists them; lead copies at merge to avoid
  parallel-edit conflicts — this research branch does not edit that file).

**Sequencing:** L0 → L1 ∥ L2 → L3 → L4 → L5 → L6 → L7. L1/L2 are independent small branches after L0;
L3 is the long pole (hand-work vs swing-law interplay); L4 depends on L0 data; L5 independent of L3/L4
(visual aid) but its play value lands in L6.

---

## 5. Player experience

**The loop with hands (no menus, no percentages — LAWS 6/8):**

1. *Rest the work.* Build two trestles from poles/boards (existing building), lay the log across, dog it
   with a peg/stake. If you don't, the log rolls when you strike it — the physics teaches the trestle.
2. *Strip the bark.* Spud in your dominant hand, other hand steadies. Push down the stem; bark sheets
   come away under the blade (sound: wet tearing when slipping; dull thuds and fibre-tearing when
   frozen/wrong — audio from contact kind, ADR-0037 pattern). Bark strips lie where they fall, usable.
3. *Mark the square.* Chalk line snapped along the log end-to-end (L5 mark), square checked at the ends
   with a try-square (held tool, by eye). The line is *your* line — off-line hewing is your error, made
   visible, not corrected by the game.
4. *Score and hew.* Broad axe in the dominant hand, log dogged. Score notches along the line (rhythm:
   raise–strike–free, 2 s cycle), roll the log, score opposite, then juggle the ridges down. Chips pop
   between scores with the crack sound. The face appears flat where the crack floors align; winding
   sticks show the twist. Time: methodical minutes; the *sound* changes as the face trues (solid
   thunk vs hollow chip tear) — feedback is acoustic/tactile, never a HUD %.
5. *Split what sawing can't afford.* Froe on a bolt end: mallet tap to start, then lever — the crack
   creeps with your hands, you steer it back to the line by twisting. Run-out (grain wander, G5) ruins
   a shingle; you see it coming in the crack's wander and feather the sting out.
6. *Saw true.* Frame saw on trestles at waist height, chalk line up: push–pull strokes, dust heap
   growing at your feet, blade singing when truly set, squealing/binding (future) when you hurry the
   feed. A board parts and drops the last centimetres onto the trestle — the kerf's own sound.
7. *Cog slab.* Crosscut the thick slab, scribe the tooth pattern (marks), saw the outline, bore the
   peg hole with the auger. The blank goes to the Phase-2 carving jig / gear extrude.

**Timing (honest compression, §1.6):** debark ~1 min, crosscut to length ~1–2 min, froe rive ~1–2 min,
hew square (one face set) ~2–4 min, frame-saw rip one board ~3–5 min solo, pit-pair rip faster with a
second player. The G3 "1–2 min per log/cog" is met for crosscut/rive/cog-slab and deliberately missed
for solo ripping — the miss *is* the motivation for the powered sawmill (Phase 4 payoff). Where the
compression lives: stroke cadence and hand-work at the top of measured bands (L3), not faked specific
energies. If playtest says even that is tedious, the knob to turn is cadence/power in data (human
law), recorded in the ADR — never a silent `u_saw` edit.

**Satisfaction without magic knowledge:** every signal is physical — crack ahead of the edge (visible
split opening before the chip frees), dust heap size (= kerf volume you paid for), strip interlock
between scores (chip_out popping), blade pitch changing with set/feed, the log's roll if undogged.
Breaking a good log by over-juggling (cutting past the line) wastes wood you can see on the ground.

**Art:** Factorio-like per `docs/art-style.md`: smooth broad-axe profile with bevel catching light,
hickory hafts darkening with use, steel heads worn bright at the edge; saws with tensioned frames and
raker-tooth silhouette readable at 64 px; chalk line matte white on bark/sapwood, no glow. New models
via Blender scripts, triangle budgets §7 (tool ≤2,000 tris LOD0).

---

## 6. Risks, open questions for the user, and deferrals

### Open questions (user decides; recommendations stated)

- **Q1 Time compression.** Real pit-saw ripping is 10–25 min/board (§1.6); the plan's feel target needs
  ~3–10× compression there. *Recommended:* keep physics true, compress only via top-of-band human
  cadence/power (data), accept solo ripping at 3–5 min/board as the powered-mill motivator. Alternative:
  a world-setting time factor for hand work (like weathering pace, art-style §6b) — visible, labelled,
  off by default in survival honesty. **Decision needed before L3 numbers pin.**
- **Q2 Two-man saw in v1?** Two-player phased pushing (G7) is the riskiest interaction. *Recommended:*
  ship solo frame saw + pit blade as a one-player-held tool with a ground/trestle rest in the first
  slice; two-player pit saw as follow-up once L3's hand-work model is proven solo.
- **Q3 Marks: visual-only or aim-snapping v1?** *Recommended:* visual-only in L5 v1 (zero physics,
  zero snap controversy); aim-snap to player marks as a separate law-8-reviewed follow-up.
- **Q4 Bark season.** Simulate slipping season (adhesion by date/moisture) now or flat band?
  *Recommended:* flat `bark_separation` per species in data; seasonality rides future moisture sim (D2).
- **Q5 Broad-axe angle floor (L4 risk).** If the shallow-angle allowance moves felling calibration,
  ship broad axe as long-edge axe first. *Recommended:* let the L4 tests decide; record either outcome.

### Risks

- **R1 L3 hand-work vs swing law interaction.** Push/pull strokes share hands with swing/carry laws;
  double-counting or fighting the carry solver is the main bug risk. Mitigation: L3 accumulates from
  *actual* hand/tool travel (post-solve motion), never from intent; stationary-hands pin test first.
- **R2 chip_out cost at hewing rates.** 50 raycast probes per notch blow; at hewing cadence fine, but a
  scripted stress scene (many blowers) could spike commit cost. Mitigation: L4 test includes tick
  measurement; probe budget is already bounded (0.25 m reach).
- **R3 `g_split` bridging honesty.** Long free rives pay steady-state bridging (0.4–4 kJ/m² [M-L]),
  pack value is initiation-scale. Froe lever work (L3) will expose this: splits may run too easily
  over distance. Mitigation: L3 tests pin split-vs-travel bands; if needed, `g_split` grows a
  distance-bridging term in the law (data, with source) — not a code fudge.
- **R4 Grain wander (G5) absence makes splitting too reliable.** Straight bolts always rive true today.
  Accept for G3.1 (deterministic grain is the stated model); knots/spiral grain is D1 below. Do not add
  random crack deflection without a grain-field design — that would be magic.
- **R5 Kerf closure/bind absence.** Green-log sawing will feel frictionless where reality binds.
  Deferred (D4); do not fake with a friction multiplier on strokes.

### Deferrals (proposed `docs/future-improvements.md` rows for the lead to copy at merge)

| # | What | Why deferred | Improves | Size | Recorded in |
|---|---|---|---|---|---|
| D1 | Grain field: spiral grain, knots, taper divergence, reaction wood; crack deflection/run-out | Needs a grain-field design (per-cell grain vs vector field) + bond identity through clips | R,G | Large | This doc §3 G5; ADR-0046 addendum (L7) |
| D2 | Bark adhesion by season/moisture (slipping vs frozen); green-wood kerf closure & blade bind | No moisture/season sim yet | R | Medium | This doc §1.1/§1.5; ADR-0046 addendum |
| D3 | Player fatigue through carry/swing law (slower hands, visible in avatar) | Needs G9 needs model; must not be a HUD bar (LAWS 8) | R,G | Medium | This doc §1.7 |
| D4 | Physical wedge-as-body driving + bond softening (partial damage/slip through clips) | ADR-0059 Limits already track softening; L3(b) bridges until then | R | Large | ADR-0059 Limits; this doc §4 L3 |
| D5 | Two-player pit saw (phased two-grip pushing) | G7; solo frame saw first (Q2) | G | Medium | This doc §4 L3/L6 |
| D6 | Aim-snap to player chalk marks (client aid) | L5 v1 visual-only (Q3) | G | Small | This doc §4 L5 |
| D7 | Measured datasets: per-blow hewing penetration vs species/edge; hand-saw stroke work at handle; bark separation energy by species/season | No direct datasets found (tool-work-calibration §3 gap) | R | Medium (fieldwork) | This doc §6; ADR-0048 Limits |
| D8 | Bridging term for `g_split` over crack distance (R-curve in law data) | R3; only if L3 tests expose it | R | Small | This doc §6 R3 |

### What was not verified

- No compilation or tests were run (research-only brief, machine saturated — `00-readonly.md`).
  All code claims are from reading this tip; line numbers may drift by merge time — re-grep before L1.
- Web fetches for several craft/agency pages returned 403/429/502 on 2026-12-12 (§2.3 note); numbers
  rest on in-tree vetted research + labelled estimates, not on those fetches.
- No human time-study data for spud debarking, froe shingle rates or pit-saw board rates was found;
  §1.6 bands are energy-arithmetic estimates [E] and L-tests pin *game* bands, which playtest must
  confirm against feel (the user's ears/hands are the instrument, as in ADR-0037's validation style).

---

## Sources (selected; full in-tree bibliography in `docs/research/tool-work-calibration.md`)

Wood Handbook FPL-GTR-282 (2021) · Franz (1958) · McKenzie (1961) · Kivimaa (1950) · Naylor & Hackney
(2013) *BioResources* 8(2) · Wyeth, Goli & Atkins (2009) · Goli et al. (2018) *Materials* 11 · Curti et
al. (2018) *BioResources* 13(3); (2021) *Eur. J. Wood Wood Prod.* 79 · Gordon & Jeronimidis (1974)
*Nature* 252 · Jeronimidis (1980) · Smith, Landis & Gong (2003) *Phil. Trans. R. Soc. A* 361 ·
Atkins (2009) Oxford UP; (2016) *Interface Focus* 6 · Ennos & Oliveira (2021) *J. Lithic Studies* 8(3),
doi:10.2218/jls.3031 · McKenzie & Cowling (1971) · Koubek & Dedičová (2014) · Cross & Bower (2006) ·
Muggenthaler et al. (2018) · Trinh et al. (2018) · Weisgerber (1999) USDA FS · USDA FS *Ax Manual* ·
Moxon (1703) · Roubo (1769) · Salaman (1975) · Underhill (1983) · FAO forestry physiology (stroke
rates) · Sutherland & Hodgman (1974) · Anderson, *Fracture Mechanics* (cohesive zone) · in-repo:
ADR-0044/0045/0046/0048/0049/0053/0056/0059/0062, `docs/research/tool-work-calibration.md`,
`docs/research/unified-matter-prior-work.md`, `ARCHITECTURE.md` §1–§2, `LAWS.md`.
