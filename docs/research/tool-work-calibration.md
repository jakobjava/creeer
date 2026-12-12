# Tool-work calibration: what a real axe, stone axe and bow saw remove per blow

Research for ADR-0048. Every number used by `crates/creeer_sim/src/solid/work.rs`
(`plan_cut`) is pinned here, with its unit, source and confidence.
**M** = measured/reported in the cited source. **E** = estimate or calibrated
combination of measured bounds (the combination is stated). Where no direct
measurement exists — per-blow penetration is the big one — that is said, and
the value is bounded from several independent anchors instead of invented.

Wood conventions: grain directions L (along fibres), R (radial), T
(tangential). `across` in this project is compression across the grain at the
proportional limit (Pa), from the Wood Handbook's green values.

## 1. The swing: energy a blow arrives with

| Quantity | Value | Source / conf. |
|---|---|---|
| Felling-axe head, US single-bit felling | 1.59 kg (3.5 lb; also 1.81, 2.27 kg), 36 in (0.91 m) handle, ≈12.7 cm edge | Council Tool spec [M] |
| Scandinavian forest axe / American felling axe | 1.2 kg / 2.0 kg total, 64 / 80–90 cm handle, edge 11.5 cm | Gränsfors Bruk specs [M] |
| Project catalogue axe (`data/tools.ron`) | 2.1 kg total, 1.6 kg head, 0.80 m handle, 9 cm edge at 25° | in repo; consistent with the specs above |
| Head speed, experienced chopper | 12–22 m/s (no peer-reviewed head-speed dataset for felling was found; derived from swing radius ~1.4 m × angular speed, and from the rod-swinging law below) | [E, medium-low] |
| Kinetic energy per blow, experienced | ≈150–400 J (head only at 1.59 kg: 115–385 J over 12–22 m/s) | [E] from the rows above |
| Project swing law | Cross & Bower (2006): spin ∝ inertia^−0.27 about the handle's end, calibrated on 23.9 m/s mean strikes with a 1 kg, 0.65 m rod (Muggenthaler et al. 2018; Trinh et al. 2018 range 14.0–35.5 m/s). Gives the catalogue axe 17.3 m/s at the edge, 241 J total rotational KE, 218 J as ½·m_eff·v². | `strike.rs` [M law, in repo] |
| Sustainable cadence | 25–35 strokes/min (Glaser, *Unasylva* 8(4), c.1954, via ADR-0031); competition bursts ~1.5–2 swings/s | [M] |

So a game blow of the catalogue axe carries **≈240 J** (the number
`contact_work.rs` passes to `plan_cut`), of which the edge's effective-mass
share is ≈218 J. The model below absorbs that 0.9 ratio, and the rebound and
elastic losses, into one transfer efficiency (§5).

## 2. Species: how much harder oak is than spruce

| Species | Density @12% MC (kg/m³) | Janka side hardness (N) | Green `across` here (MPa) |
|---|---|---|---|
| Spruce (white/red) | 425–450 | ≈2,140 | 1.8 (`spruce_green`, Wood Handbook FPL-GTR-282 Table 5-3a, via `engineering.ron`) |
| Scots/red pine | 515–550 | ≈2,420 | 1.8 (`pine_green`) |
| Paper/silver birch | ≈620 seasoned, 840 green | — | 1.9 (`birch_green`) |
| White oak | ≈720 seasoned, ≈1,000 green | ≈5,990 | 4.6 (`oak_green`, example pack `tests/packs/example/materials/oak.ron`, "about the Wood Handbook's white oak, green") |

Oak/spruce hardness ratio ≈2.8, density ratio ≈1.8, `across` ratio
4.6/1.8 ≈2.6. Any model in which resistance scales with `across` therefore
predicts oak penetration ≈ √(1.8/4.6) ≈0.63× spruce at the same blow.
**Data anomaly (deferred, see `docs/future-improvements.md`):** the base
`oak` tree species in `data/flora/trees.ron` still points at `birch_green`
(`across` 1.9 MPa), so base-forest oak currently chops like birch. Promoting
`oak_green` into the base pack changes the data/world hashes and belongs with
the felling agent's tree work; the tests here use the documented oak value
4.6 MPa. Green wood is also the right state for a standing tree: strengths
are the green (wet) values, density includes the water (spruce green
≈800 kg/m³ fresh here).

## 3. Penetration per blow and blows to fell

This is the least directly measured quantity in the whole calibration. No
peer-reviewed dataset of "axe penetration per blow vs species" was found
(OpenAlex/Crossref and full-text searches; axe-*throwing* kinematics papers
report trunk acceleration, not penetration). The range is bounded by three
independent anchors:

1. **Competition (M times, E blows).** STIHL Timbersports Standing Block
   Chop: a vertically anchored **30 cm** poplar/pine block cut through from
   both sides, top athletes **<13 s** [M, STIHL]. At a burst cadence of
   ~1.5–2 swings/s that is ~20–26 swings for a 300 mm path, i.e. an average
   advance of ~12–15 mm/swing in soft competition wood with a thin racing
   grind — and each chip there, as in real felling, is freed by *two*
   alternating cuts (a sloping cut and a level cut, §4), so a chip is
   ~2 swings.
2. **Forestry felling times (M).** Stone axes fell a 30 cm tree in ~20 min
   (Draved experiments via Moore's synthesis, ADR-0031), steel 2.5–4.4×
   faster, i.e. ~5 min, i.e. ~150 swings at 30/min. That is *all* swings:
   shaping the notch, second cuts, misses, and the thinning advance as the
   notch chord widens. It bounds the *average* advance at ~2 mm/swing over
   the whole job, not the bite of a single well-aimed blow on a fresh face.
3. **Lab cutting forces (M).** Kováč et al. (2024) needed 1.1–59.55 kN to
   push a 30° chipless knife through green spruce/beech/willow ≤60 mm in
   one push — a hand axe never severs a section in one push; it chips
   incrementally, which is why split-ahead (§4) matters more than raw force.

**Pinned target [E]:** one well-aimed blow of the catalogue steel axe
(241 J, 25° edge, 9 cm, 10 µm radius), square into the side of a round log:

| Wood | Penetration (advance of the cut front) |
|---|---|
| Spruce/pine green (`across` 1.8 MPa) | **10–20 mm** (model centre ≈16 mm) |
| Oak green (`across` 4.6 MPa) | **6–13 mm** (model centre ≈10 mm) |

**Blows to fell a 30 cm softwood [E]:** the face notch + back cut path is
~0.9·D ≈270 mm before the remaining hinge fails in bending (ADR-0031's
section tests put failure at 89–90% through, chopping from one side). At
10–20 mm of *chip advance* per chip-liberating blow that is 14–27 perfect
blows in the game, where one `plan_cut` wedge is one liberated chip. Real
swings are roughly twice that (two cuts per chip) plus shaping and misses:
**~30–60 swings for an experienced chopper**, consistent with anchor 1
(elite, soft poplar, ~20–26 swings) at the fast end and anchor 2
(~150 swings, all-in sustaining work at 30/min including pauses the
stroke-rate figure does not count) as the slow bound. The test in
`solid/work_tests.rs` pins the game's perfect-hit estimate (path ÷
penetration) and reports it; when the tree *falls* is the felling agent's
section check, not this calibration's.

Stone vs steel, per blow and per tree [M]: Saraydar & Shimada (1971) —
stone axe over 6× the time and over 5× the energy of steel for the same
work. Townsend (1969), Salisbury (1962), Godelier & Garanger (1973), via
Moore and ADR-0031: steel 2.5–4.4× faster on large trees. Mathieu & Meyer
(1997) review: 2–4.5×. Putz et al. (2023, *Forests* 14:202): on 3.5–5.6 cm
laurel oak, stone needed +75 strokes on average over steel (+150 strokes,
+4.25 min experienced at 5 cm); pre-tensioning cut strokes ~73% for both.
Elburg et al. (2015, *EXARC J.*): a 55 cm oak took <5 h with up to three
people with stone adzes vs ~1 h for one experienced man with steel.
**Pinned ratio [E] for the game's per-blow removed volume, same log:
steel/stone inside the literature spread, ≈2.5–7** — the experiments
above disagree by that much (fresh flake vs used ground stone, skill,
hafting), and the test pins the spread rather than one experiment. It
comes from the stone tool's lower swing energy (a made stone axe's
effective blow energy is 124 J against the steel axe's 218 J in
`trees/tests_cut.rs`), its steeper macro edge angle (knapped core 70°,
flake margin 20–45° measured — `making.rs`; ground stone replicas
~50–70°), shorter edge, and larger effective edge radius after use (§6).
Section 7 decomposes it so it is not a free constant. The calibration
test's used ground-stone tool (60°, 7 cm, 100 µm, 150 J) lands at
≈6.6× removed volume per blow (depth ratio ≈0.48, amplified on a round
log because a shallower bite engages a narrower chord), at the
Saraydar & Shimada end of the spread.

## 4. Why 45° chips a wedge, and why along the grain it cleaves

Wood-cutting types (Franz 1958; McKenzie 1961; Kivimaa 1950; reviewed by
Naylor & Hackney 2013, *BioResources* 8(2):3122–3135, and Wyeth, Goli &
Atkins 2009). McKenzie notation: direction of edge vs grain – direction of
motion vs grain.

- **90–0** (edge across grain, motion along grain): lowest force. Franz
  **Type I**: fibres split ahead of the tool, then fail in bending; large
  chips, quick removal. This is the chip-liberation mechanism an axe uses.
- **0–90** (edge parallel to grain, motion across grain): higher force;
  tensile fibre failure, gaps between fibres; McKenzie's latewood forces
  ≈3× earlywood.
- **90–90** (edge and motion both across grain, i.e. end grain): highest
  force; every fibre must be severed across the edge width.

Measured grain-direction effect on cutting force: max/min ratio ≈3
(Kivimaa, birch, via Goli et al. 2018); ≈2 across vs along in beech LVL
disk milling (Goli et al. 2018, *Materials* 11:2575); 1.34–3.73 across five
species (Curti et al. 2021, *Eur. J. Wood Wood Prod.* 79:667–678); in green
beech orthogonal cutting force rises fast from 10° to 50° to the grain,
plateaus 50–90°, and unfavourable orientations reach ~5× the most
favourable (Curti et al. 2018, *BioResources* 13(3):5491–5503).

A felling notch is the two-cut cycle this produces (Weisgerber 1999,
*An Ax to Grind*, USDA Forest Service — face notch a third to a half in,
cut at 45–50°): a sloping (~45°) cut starts a free surface and a Mode-I
crack runs *ahead* of the edge along the grain (§5) for a few chip
thicknesses; a level cut meets that crack; the prism between them bends
and tears out as one chip. Too steep (→90–90) and every fibre must be
severed — maximum force, millimetre penetration, blade sticks. Too
shallow (→90–0 overdone) and the crack runs too far ahead — the blade
deflects and the trunk can split the wrong way. The game's
`SolidCut::Wedge` with its 45° notch opening (ADR-0031) is the geometric
shadow of this cycle; the calibration here only sizes its depth.

**Along the grain the same wedge cleaves.** With the edge parallel to the
fibres the wedge's opening force is Mode I on the weak longitudinal plane
between fibres — fracture toughness along the grain is one to two orders
of magnitude below across it (§5) — so a straight-grain split runs the
length of a log or board (riving). Ennos & Oliveira (2021, *J. Lithic
Studies* 8(3)) split hazel poles with steel wedges of 7–40° included
angle: energy to split *fell* as the wedge got blunter (bluntest ≈3× more
efficient than sharpest), wider ≈2× thin, smooth ≈2× rough — once a crack
exists, a blunt smooth wedge is a better splitter, while a sharp edge is
what *starts* a cross-grain cut. Modern splitting mauls (30–35°) vs
felling axes make the same point. The calibration therefore uses the
wedge term `(tan(α) + μ)` in the denominator for cross-grain severing
(sharper is cheaper) and a fracture-energy term for cleaving (§5), not one
rule stretched over both.

## 5. Fracture and cutting energies

1 MJ/m³ = 1 J/cm³ = 1 MPa — specific energies below are per volume turned
into chips/dust (kerf volume for saws), **not** per volume of log severed
(the two differ by the kerf fraction, 30–100×; mixing them is the classic
error).

| Quantity | Value | Source / conf. |
|---|---|---|
| Work of fracture **across** grain, pine | ≈9,200 J/m² (≈10⁴ order) | Gordon & Jeronimidis 1974, *Nature* 252:116 [M, via `docs/g2p-plan.md`] |
| Work of fracture **along** grain | 100–300 J/m² spruce green (same source); i.e. ~100× less than across. Modern R-curve picture: initiation G_Ic,0 ≈60–350 J/m² along grain (spruce/pine/oak, plane-dependent), rising with fibre bridging to 0.4–4 kJ/m² steady-state over 5–20 mm of crack growth | Gordon & Jeronimidis 1974; Jeronimidis 1980; Smith, Landis & Gong 2003, *Phil. Trans. R. Soc. A* 361:2183–2201 [M/L] |
| Impact bending (Charpy-style, unnotched, along grain) | spruce 30–55, pine 40–70, oak 60–120 kJ/m² dry; green ~0.7× | Wood Handbook ch.5 family [M] — **not** a G_Ic: it includes whole-specimen elastic energy, crushing at the supports and kinetic energy of the halves, and normalising by ligament area is geometry-dependent. Used here only as an upper bound. |
| Sawing specific energy, cutting stroke only, cross-grain | dry spruce/pine 20–60 MJ/m³; oak 40–100 MJ/m³ | Atack 1961; Kollmann & Côté 1968; Naylor & Hackney 2013 [M-L] |
| Sawing, **gross human input** (incl. return stroke + kerf friction) | spruce/pine 40–150 MJ/m³; oak 80–250 MJ/m³ | [E] from stroke work below |
| Ripping along grain vs crosscut | 0.4–0.8× the cross-grain energy | [M-L] (splitting ahead of the teeth, §4) |
| Bandsaw / circular saw (power, cross-grain) | 5–35 MJ/m³ softwood | [M-L] — power saws are not hand-saw strokes; the game feeds `plan_cut` a hand stroke's energy, so the hand values apply |
| Drilling/boring across grain | power 15–45 MJ/m³ softwood; hand auger gross 30–90 MJ/m³ | [M-L/L] |
| Axe chopping, gross energy per chip volume | 40–150 MJ/m³ softwood (definition-dependent: per volume *severed at the edge* this is the right order; per volume *liberated as chips* it is far lower, because most of a chip is split off along the grain at G≈10² J/m², not severed fibre by fibre) | [L] — the model in §7 uses the penetration integral, not this ratio, precisely to avoid the ambiguity |

Bow-saw stroke anatomy [M-L/E]: one-way travel 0.35–0.65 m on a 0.55–0.90 m
blade; sustained 40–70 cutting strokes/min; average cutting force 30–90 N
in dry softwood Ø20–30 cm (peaks 80–150 N), return stroke 10–40 N; work per
cycle 15–75 J. Worked example from these bounds: a Ø25 cm log, 1.2 mm kerf,
kerf volume ≈59 cm³, at a gross 70 MJ/m³ needs ≈4.1 kJ ≈100–250 strokes.
**Pinned [E]:** specific energy per *gross stroke input* (what
`plan_cut` receives as `tool.energy`) for cross-grain hand sawing,
`u_saw = 60 MJ/m³ × (across / 1.8 MPa)` — 60 MJ/m³ in spruce, ≈155 MJ/m³
in oak (ratio 2.6, inside the oak/spruce bands above), ×0.65 when ripping
along the grain. The project's bow saw (2.2 mm kerf, 8 mm pitch, 607 mm
blade, Bahco 10-24-51 in `tools.ron`) with a 74 J catalogue swing then
removes V = E/u ≈1.2 cm³ per stroke, a kerf-plane patch of V/kerf ≈
5.6×10⁻⁴ m² (characteristic side ≈24 mm), and saws a 30 cm spruce through
in ≈130 strokes — inside the worked-example band.

## 6. Edge angle, edge radius, friction, glancing

**Friction, wood on the tool face:** smooth steel 0.1–0.3 sliding (Koubek &
Dedičová 2014, Linnaeus thesis, varied moisture/pressure/fibre), rough
steel ≈0.7, wood–stone 0.2–0.4 (generic tables); polished/honed axe cheek
working value μ≈0.2–0.35, dry/rough 0.4–0.6, ground stone 0.35–0.55 [E].
Project value: **μ = 0.30** (ADR-0031; middle of the polished-steel band).

**Edge radius (dullness).** McKenzie & Cowling (1971, via Naylor & Hackney
2013): the main wood-cutting force is linear in √edge-radius; wear then
progresses in stages (rapid rise, linear rise from rounding, exponential
failure at a critical radius). With F = A + B√r and A ≈ B√r₀ at a honed
r₀ = 10 µm, F(100 µm)/F(r₀) ≈2.1 and F(1 mm)/F(r₀) ≈5.5; with a larger
friction/fracture intercept the ratios are ~1.3–2× at 100 µm and ~3–6× at
1 mm. Metal FEM (Li & Chang 2022, *Micromachines* 13:211) shows the same
pattern: thrust force grows far faster than cutting force with radius —
a dull edge mainly fails to *penetrate*. **Pinned [E]:** resistance
multiplier `m_r = (1 + √(r/r₀))/2`, r₀ = 10 µm (the catalogue axe's tip;
`tools.ron`). m_r = 1 at 10 µm, 2.1 at 100 µm, 5.5 at 1 mm.
Typical radii: honed steel 5–50 µm, worn steel in hardwood 50–200 µm,
rolled/dull 0.5–1 mm; knapped flint freshest points µm-scale but serrated
along the edge, ground stone ~10–100+ µm (grinding-grit scale). Key et
al. (2018, *J. Archaeol. Sci.* 91:1–11): fresh knapped stone needed 7.1×
the force and 27× the work of a steel razor to initiate a cut in PVC, and
one abrasive blunting stroke raised stone force +38% — stone edges dull
in service, which is why the stone test below uses a *used* ground-stone
radius of 100 µm rather than a fresh knapping number.

**Glancing.** No measured bounce-off angle for axes exists in the
literature found. The physics bound is the friction cone: a blade skates
without biting when tanθ > μ_eff, θ measured from the surface normal,
where μ_eff = μ_face + bite, and "bite" is the tangential resistance of
fibres splitting ahead of a sharp edge (Franz Type I). Pure friction alone
(μ=0.3) would skate at 17° — far below the angles at which real overhead
blows demonstrably bite (a turned-blade cleaving blow in the server tests
lands at ≈64° from the normal and splits the log), so the bite term for a
honed edge must be large: the edge digs in and fibres split ahead of it.
**Pinned [E, fitted]:** glance only near-tangentially — honed θ_crit ≈65°
across grain, ≈70° with grain (bite 1.84 / 2.45 added to μ, chosen to hit
those angles and labelled fitted in ADR-0048), falling as the edge dulls
(a 1 mm edge: ≈32° across, ≈37° with grain, Franz Type III). On bark the
peel band (cosθ < 0.42, θ > 65°) takes precedence at the same angles.
Applied in every blade orientation (cleave included, after peel) on fresh
(bark/natural) surfaces; inside an existing notch the wedge faces are
guided by the notch walls, so no glance check applies there. Below the
threshold the blow's useful energy is its normal component, E·cos²θ (at
30° that is 0.75× — a shallow blow still bites shallower, it does not
teleport its tangential energy into depth).

## 7. The calibrated model (what the code now computes)

All from `tool.energy` (J), the workpiece `across` (Pa), the edge's
included angle θ (rad), length L (m) and radius r (m), and the hit
geometry. Deterministic `f64` throughout.

**Notch (wedge across grain).** Driving a wedge of half-angle α=θ/2 to
depth p against a mean severing pressure σ̄ (Pa) on both faces, with face
friction μ and dullness multiplier m_r, resists with
F(x) = 2·σ̄·m_r·L_eng·x·(tanα + μ) at penetration x (L_eng = engaged edge
length = min(edge length, solid span along the edge)). The work is
W(p) = σ̄·m_r·L_eng·(tanα + μ)·p². Setting W = η·E·cos²θ_n:

```
p = sqrt( η·E·cos²θ_n / ( σ̄ · m_r · L_eng · (tan(θ/2) + μ) ) )     [m]
σ̄ = SEVER_RATIO × across,  SEVER_RATIO = 3.2 (dimensionless)
η (transfer efficiency) = 0.28 (dimensionless)
```

σ̄ ≈5.8 MPa for spruce: `across` (1.8 MPa) is the *proportional-limit*
crushing stress; the mean pressure to crush, densify and sever fibres
ahead of a moving edge is bounded by the green shear/tension-across
strengths (Wood Handbook Table 5-3a class values, ~5–9 MPa), hence a ratio
of ~3 rather than 1. η≈0.28 is the fraction of the supplied blow energy
ending as wedge-driving work — the rest is rebound of the tool, elastic
energy in handle and trunk, sound and chip kinetic energy; 0.2–0.35 is the
defensible band, and p∝√η, so the whole band moves p by only ±12%.
The product η/SEVER_RATIO is the one genuinely calibrated combination; it
is pinned by §3's anchors (p≈16 mm spruce at 241 J), not chosen per tool.
Steel vs stone then *emerges*:
E (241 vs ~150 J), θ (25° vs 60°), L
(90 vs 70 mm) and m_r (1 vs 2.1 at 100 µm) give p_stone/p_steel ≈0.48;
on a round log the shallower stone bite also engages a narrower chord,
so the removed-volume ratio the game applies is ≈6.6 (§3's band, at its
Saraydar & Shimada end), with no stone-specific constant.
**Cleave (wedge along grain).** Fracture energy to run the split:
A_crack = η_f·E/G_Ic, with η_f = 0.45 (**fitted**, see ADR-0048: the
fraction of the blow that becomes fracture work) and
`G_Ic = across × 1.389×10⁻⁴ m` (Pa·m = J/m², from the workpiece's own
data `across`; no reference species in code, LAWS law 2): at spruce's
1.8 MPa this is 250 J/m², oak at 4.6 MPa 639 J/m² — inside §5's
initiation-to-early-bridging range for a wedge-driven split, where
bridging is only partly developed. Crack reach = A_crack / w, w = solid
width across the split plane (m, from the solid's actual bounds,
replacing the old hard-coded 0.22 m), with no minimum reach.

**Saw.** V_stroke = E/u_saw (§5), kerf-plane patch area A = V/kerf
(m²), characteristic reach √A (m) — the existing extent geometry, now
energy-sized by a measured specific energy instead of `across×0.35`.

**Bore.** Depth = E/(πR²·u_bore), u_bore = 8.3 × across (J/m³) ≈
15 MJ/m³ in spruce — §5's power-drilling band, scaled by species.

**Chip (brittle stone).** Depth p = 0.6·(E/σ_c)^(1/3) (σ_c the compressive
strength, Pa), i.e. E ≈ 4.63·σ_c·p³ for a conchoidal chip whose volume
scales as p³. This is exactly the pre-0048 behaviour restored after review
found the first rewrite had inverted the factor (2.76× too deep); a test
pins the recovered depth against the old law recomputed independently.

**Peel.** Unchanged: a grazing blow on bark (cosθ_n < 0.42, i.e. θ>65°)
shaves the bark thickness (4 mm) locally, in every blade orientation;
on non-bark fresh surfaces the same near-tangential band glances (§6).

### What was rejected while calibrating (measured, see ADR-0048)

- Keeping ADR-0031's volumetric `V = k·E/(σ⊥(tan(α/2)+μ))`, k=0.26, as the
  *depth* law: it makes penetration shrink as the notch chord widens
  (constant volume over a growing front), giving ~150 blows for a 30 cm
  spruce in the legacy `trees::chop` path and, through
  `plan_cut`'s fixed cut-width, a 34 mm first bite that fells a 26 cm
  tree in 5 blows in the server tests. Real chip advance is set by the
  wedge-driving integral above, roughly independent of chord once the
  edge is fully engaged.
- `sharpness = 1/(1 + r/1.5 mm)`: at r=1 mm it only halved the volume,
  where §6's √r law and the FEM/thrust data put the force at 3–6×.
- Sizing the saw patch from `across×0.35` (0.63 MJ/m³ in spruce): two
  orders below every measured hand-sawing specific energy; it sawed a
  log through in one stroke.
- A per-tool table (axe ×1.0, stone axe ×0.3 …): violates Principle 14 and
  is unnecessary — §7's ratio emerges from energy, angle, length, radius.

## 8. Addendum 2026-12-12 (G3.1 phase 2 step 0): the cog-slab hand-work check

`docs/research/g3-drafting-jig.md` §1.6/§1.8 proposed repinning the shipped
woods to a hand-saw band of 15–35 MJ/m³ and a bore specific energy near
1.1 MJ/m³ (from `τ ≈ 15 N·m` over ≈2 turns of a Ø62 mm auger). Re-derived
here against §5's bands, neither survives:

- **Saw: gross vs net.** §5 distinguishes the *cutting-stroke* band
  (dry spruce 20–60 MJ/m³) from *gross human input* incl. return stroke
  and kerf friction (40–150), and the 5–35 MJ/m³ band belongs to powered
  band/circular saws at production feeds. The contact layer receives
  gross stroke work (ADR-0048 Limits: the catalogue bow saw's 74 J swing
  figure), so 15–35 would price gross work at a net powered rate and cut
  the §5 worked example (≈100–250 strokes for a Ø25 cm log) down to well
  under its measured floor. The shipped anchors stand: spruce (green)
  60 MJ/m³, oak 113 (inside oak's gross 80–250 band), both by the §7
  across-ratio scaling. Hlásková's circular-saw beech (86–164 MJ/m³,
  via ADR-0062) corroborates that even disc specific energies live in
  this order, not an order below it.
- **Bore: the pitch assumption.** The 1.1 MJ/m³ figure needs a lead-screw
  advance of 20–30 mm/turn. A brace auger's lead screw is a few turns over
  a centimetre of shank — a few mm/turn (estimate, no dataset found; the
  argument needs only that it is not 20–30 mm). At 3 mm/turn a Ø62 × 52 mm
  hole is ≈17 turns, and `u = τ·2π/(πr²·pitch)` with τ = 10–20 N·m gives
  7–14 MJ/m³ — the shipped net band (§5 power drilling 15–45 MJ/m³ at
  the spindle), not 1.1. The pack values stand, with one correction:
- **Seasoned spruce correction.** `spruce_c24` (the slab/timber row,
  `f_c_perp` 2.5 MPa) carried independent estimates (50 / 12 MJ/m³) that
  break the §7 scaling every green row follows (birch 63/16, oak 113/28
  are their across values × the spruce anchors). C24 is now
  `u_saw = (100/3)·2.5 MPa = 83 MJ/m³` and `u_bore = 8.3·2.5 = 21 MJ/m³`,
  pinned by `work_tests4` (`seasoned_spruce_cutting_energies_follow_adr0048_across_scaling`,
  `cog_slab_saw_and_bore_energies_are_in_the_measured_bands`). Measured
  consequences at the new row: the §1.8 outline kerf (1.09×10⁻⁴ m³)
  prices at 9020 J gross — minutes of sawing as pure kerf, which is why
  the real method splits the waste first and saws tooth gaps, not the
  whole outline (the physics rewards it via `g_split` vs `u_saw`); the
  Ø62 bore prices at 3297 J, ≈30 N·m mean torque at a 3 mm pitch —
  heavy work on a 62 mm bit, as in reality.

No code changed (`V = E/u_saw`, `depth = E/(A·u_bore)` unchanged); the
data hash moves with the C24 row. ADR-0048's stroke bands are untouched
(they read `spruce_green`, whose row did not move).

## Sources

1. Council Tool (3.5 lb Jersey axe spec); Gränsfors Bruk (Scandinavian
   Forest Axe 430; American Felling Axe 4341); STIHL Timbersports
   (Standing Block Chop rules/records, competition wood) — manufacturer and
   federation pages, fetched directly.
2. Cross & Bower 2006 (swing-weight law, via `strike.rs`); Muggenthaler
   et al. 2018; Trinh et al. 2018 (volunteer rod strikes).
3. Wood Handbook, FPL-GTR-282 (2021), Table 5-3a (green strengths,
   `across`); USDA Wood Handbook ch. 5 (impact bending); Wood Database
   (densities/Janka, cross-checked).
4. Franz, N.C. (1958) *An Analysis of the Wood-Cutting Process*;
   McKenzie (1961); Kivimaa (1950); Naylor & Hackney (2013)
   *BioResources* 8(2):3122–3135; Wyeth, Goli & Atkins (2009)
   *Holzforschung*; Goli et al. (2018) *Materials* 11:2575; Curti et al.
   (2018) *BioResources* 13(3):5491–5503; Curti et al. (2021) *Eur. J.
   Wood Wood Prod.* 79:667–678.
5. Weisgerber (1999) *An Ax to Grind* (USDA Forest Service) — felling
   notch geometry; Glaser (c.1954) *Unasylva* 8(4) — strokes/min.
6. Gordon & Jeronimidis (1974) *Nature* 252:116; Jeronimidis (1980);
   Smith, Landis & Gong (2003) *Phil. Trans. R. Soc. A* 361:2183–2201;
   Kollmann & Côté (1968) — fracture and cutting energies.
7. Saraydar & Shimada (1971) *American Antiquity* 36:216–217; Mathieu &
   Meyer (1997) *J. Field Archaeology* 24:333–351; Putz, Fletcher &
   Magee (2023) *Forests* 14:202; Elburg et al. (2015) *EXARC J.* 2015/2;
   Ennos & Oliveira (2021) *J. Lithic Studies* 8(3), doi:10.2218/jls.3031.
8. McKenzie & Cowling (1971) (√r law, via [4]); Li & Chang (2022)
   *Micromachines* 13:211; Key, Fisch & Eren (2018) *J. Archaeol. Sci.*
   91:1–11; Atkins (2016) *Interface Focus* 6:20160019 (slice–push).
9. Koubek & Dedičová (2014) *Friction of wood on steel*, Linnaeus Univ.
   thesis (wood–steel μ); Engineering ToolBox friction tables (wood–stone).
10. Kováč et al. (2024) *BioResources* 19(4):8388–8399 — chipless knife
    forces in green spruce/beech/willow.
11. Repo-internal: ADR-0031 (trees, the k=0.26 calibration and its sources),
    `docs/g2p-plan.md` (Gordon & Jeronimidis values), `strike.rs`,
    `trees/chop.rs`, `trees/tests_cut.rs` (steel 218 J / stone 124 J
    effective blow energies), `tests/packs/example/materials/oak.ron`.
