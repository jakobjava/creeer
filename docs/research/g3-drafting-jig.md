# G3.1 phase 2 research: radial-symmetry pen on paper and the close-up workbench jig

- **Status:** research only (2026-12-12). Nothing here is built; a later
  engineering agent implements from §4, one branch per step.
- **Scope:** `docs/milestones/g3-plan.md` G3.1 phase 2 — the radial `N`-fold
  symmetry pen and gear/cam layout guides on the white drafting paper
  (ADR-0044), transferring a paper pattern onto a clamped slab (scribe, prick
  marks, pattern), and a close-up workbench mode in which the player saws,
  pares and bores a real gear/cam from the clamped slab through the one
  contact path (`apply_contact`, ADR-0046/0062).
- **Authority:** `LAWS.md` (one matter model; activities are outcomes, law 7;
  aids the player put in the world may guide, law 8; precision is technology,
  `plan.md` principle 13; interactions are fundamental, principle 14).

## 0. What is already in the tree (verified by reading, 2026-12-12)

The paper half of phase 2 is **partially built and unwired**. Any plan that
assumes a blank slate will duplicate or fight it.

| Piece | Where | State |
|---|---|---|
| Radial-symmetry pen data: `CarvePattern { symmetry, pitch_radius, bore_radius, thickness, sector_points }`, `gear_guide/cam_guide/wheel_guide`, `add_radial_point`, `full_contour`, `outer_radius` | `crates/creeer_building/src/carve_pattern.rs:27-189` | Exists. One test (`:196-204`). **Not serialised anywhere**: it is a `DraftPad` field (`crates/creeer_client/src/draft_ui/mod.rs:57,84`), not part of `Folio`/`Sheet` (`crates/creeer_building/src/draft.rs:157-166`), so a saved folio loses the pattern. |
| Paper rendering: compass circles, `N` spokes, mirrored ink silhouette, bore + crosshairs, live mirrored hover preview with `r cm · N×` readout | `crates/creeer_client/src/draft_ui/carve_draw.rs:14-125`, tool dispatch `canvas.rs:106-156`, strip controls `bars.rs:66-111` | Exists and is drawn live. |
| Symmetry stepper bug | `bars.rs:89-96` sets only `symmetry`; sector points stay canonical for the old fold | **Confirmed bug** (`docs/audits/bug-hunt/drafting.md` #15): change fold after drawing and the contour self-intersects. Wrap-aware dedup also missing (`carve_pattern.rs:136-144`). |
| Pattern → part conversion | — | **Does not exist.** `docs/audits/g3-architecture-audit.md:54,133`: "no conversion `CarvePattern`→part found". The old `CarveWorkpiece` sim (`creeer_building/src/carve.rs`) was deleted as dead code in W3-3 (ADR-0046 addendum). Paper pattern, solid engine and mech gear are three disconnected things today. |
| Mech gear | `MechKind::Gear { radius, teeth }` (`crates/creeer_sim/src/mech_world/types.rs:23`), auto-mesh at centre distance `r_a+r_b ± 0.03 m` (`topology.rs:155-188`), drawn analytically via `spur_gear_contour` + `extrude_polygon` (`crates/creeer_client/src/mech_meshes.rs:34-35`, `crates/creeer_render/src/extrude.rs:20`, `extrude_shapes.rs:10`) | Analytic only. A gear built from pack numbers, not measured matter. Its drawn shape is the analytic contour, so a hand-cut gear mounted this way would violate LAWS 4 unless drawn from its cells. |
| Solid engine | `SolidBody { Shape::Recipe\|Cells, material, density, grain, pith, revision, external }`, `SolidCut::{Wedge,Plane,Peel,Bore,Sever}` (`crates/creeer_sim/src/solid/mod.rs:62-137`); `apply_contact` with `Contact { profile, hardness_pa, friction, aim_dir, edge_dir, energy_j, impulse_n_s }` (`solid/work.rs:22-36,99-125`); sizing for Auger/Chip/Toothed/Wedge→Notch/Cleave/Peel (`solid/work/sizing.rs:27-291`); cells capped soft at `MAX_VISUAL_CELLS = 48`, physics hulls ≤ 8 (`mod.rs:46-48`) | The one contact path exists and is the only cut planner. There is **no drag-stroke contact**: every hand cut today is a discrete swing-strike (`crates/creeer_sim/src/strike.rs:148-163`, 2 s cycle, `CYCLE:37`). A bow saw's catalogue swing is ≈74 J at ≈26 m/s tip speed (computed from `data/tools.ron:31` through `swing_of`; `docs/future-improvements.md` "Tool work, closer" records the same 74 J and flags it). |
| Contact profiles (how a tool is asked what touches matter) | `ContactProfile::{Blunt,Wedge(Edge),Toothed{kerf,pitch,length},Auger{radius,pitch}}`, derived from a piece's `Edge`/`WorkingEnd` with no tool-name branch (`crates/creeer_sim/src/items/contact.rs:31-72`) | A chisel/adze (Wedge), a bow/hand saw (Toothed), an auger (Auger) and a scribe/awl (Point→Blunt, or a fine Wedge) are all *data* on made items. No new profile enum member is needed for phase 2. |
| Material law (pack data) | `MatterLaw` (`crates/creeer_materials/src/law.rs:17-65`); spruce C24: `u_saw 50 MJ/m³`, `u_bore 12 MJ/m³`, `g_split 200 J/m²`, `hardness 24 MPa` (`data/materials/engineering.ron:282-289`) | All cutting numbers are data (LAWS 2). §1.6 shows two of them are not yet consistent with hand-tool work; that is a data-calibration step, not new code. |
| Drafting/staking | `Folio/Sheet/Guide/PlannedMember/WorldSlot` (`draft.rs`), white-paper pad (`draft_ui/`), staking + snap (`draft_site.rs`, `draft_snap.rs`) | Client-local only: not replicated, not in `.creeer` saves (ADR-0044 Limits). Snapping to a staked folio already exists and is the LAWS-8-allowed kind of aid. |
| Camera | First person at the eyes (following the drawn stooping head, `crates/creeer_client/src/planet_camera.rs:47-69,88-114`); third-person boom 4.5 m behind / 1.2 m above, pulled in to a 0.2 m margin, own body hidden inside 0.7 m (`planet_camera.rs:27-38,145-168`) | There is no close-work camera. The boom's minimum and the eye-follow stoop are the raw material for one (§3.4, §4 step 4). |
| Hands / holding | One grip carry, hands' strength 575 N (`crates/creeer_sim/src/carry.rs:24,275`), `reach::ARM = 0.75 m` (`reach.rs:61`), held tools in the right hand (`data/tools.ron:3`) | One held load/tool at a time. Two-tool work (mallet in one hand, chisel in the other; paper held while scribing) is beyond the current hands model — see §6. |
| Marks on solids | — | **Does not exist.** Recorded as deferred work: "Marks the player makes: chalk or a scribe as a held tool… Needs a held marking tool and marks on solids" (`docs/future-improvements.md`, Precise building rows). Phase 2 needs this row lifted. |
| Bench / clamp / holdfast | — | **Does not exist** as content or code. No bench in `data/kit.ron`, no holdfast item. But benches need no new *system*: a bench is nailed timbers (`JointLaw` fasteners, `data/fasteners.ron`), a clamp is contact + friction + geometry, a slab stop is a nailed batten. §1.5, §4 step 3. |
| Sound | Sounds synthesised from materials/velocities/breaks (ADR-0037), blow sound timed by the shared swing law | Saw/chisel/bore feedback exists at the strike level; drag-stroke sound needs the stroke event (§4 step 6). |

**Bottom line:** phase 2 as briefed is not "add a radial pen" (the pen exists);
it is (a) finish and persist the pen, (b) build the missing *transfer* (paper →
marks on a real slab), (c) build the missing *holding* (bench + clamp as
ordinary bodies/bonds), (d) add the missing *hand-work contacts* (dragged
saw strokes, rotary auger turns) onto the existing `apply_contact`, and
(e) connect a finished solid gear to `creeer_mech` by measuring it, not by
spawning an analytic one. Steps (b)–(d) are generic systems that also serve
G3.1 phase 4 (hewing, chalk-line rip sawing) and G3.2 pattern work; none of
them may be gear-shaped code (LAWS 7, principle 14).

---

## 1. The real thing: laying out a cog on paper and on wood

### 1.1 What the part is

A wooden spur cog of the kind a millwright or wheelwright made before cast
iron was cheap is usually **not** a solid slab with teeth cut in it. The
classic mill gear is built up: rim segments (felloes) or a solid web,
spokes/arms, a hub, and teeth (**cogs**) of a hard, straight-grained wood
(hornbeam, apple, oak) pegged into mortises around the rim, each cog
replaceable when worn. Lantern pinions (two discs joined by round bars) mate
with them. A solid carved gear — the Phase-2 artefact in `g3-plan.md` — is
real craft (it is how small gears, cams and wheel blanks were roughed out,
and how a smith's/bodger's pole-lathe work starts), but its teeth are weak
across the grain: a tooth cut across the grain snaps at roughly the
tension-perpendicular strength of the wood (spruce C24 `f_t_perp = 0.5 MPa`,
`engineering.ron:284`), against 14 MPa along it. Grain direction in the slab
is therefore a design decision the player must make visible in play: slab
grain radial (each tooth weak), tangential (two teeth end-grain), or — the
built-up answer — teeth as separate pegged solids. Phase 2 should let the
slab's grain land however the player felled and converted their log (the
solid already carries `grain`), and let weak teeth actually break in the
bond graph. §6 raises the built-up cog as the follow-on the user may want
more than the slab.

### 1.2 Laying out on paper (the loft)

The wheelwright/millwright sequence, full-size lofting first:

1. **Centre.** Find and prick the centre of the blank/disc: fold-and-crease
   on paper, or diagonals on the wood blank; on a round blank, step the
   radius round the circumference with dividers from a trial centre until
   the six steps close (the classic "try centre" = equal-chord closure
   test, §1.3). The centre prick is the datum for everything after; every
   later error is measured from it.
2. **Pitch circle.** Beam compasses or dividers set to the pitch radius
   scribe the pitch circle. Module arithmetic is modern shorthand for what
   smiths did by rule: pitch circumference `C = π·d`; circular pitch
   `p = π·m` where the module `m = d/N` (d = pitch diameter, N = teeth);
   tooth thickness at the pitch circle ≈ `p/2`. For wooden cogs the rule
   was coarser and forgiving: teeth are pegs or straight flanks with
   generous clearance (backlash), because a wooden pair runs wet/dry and
   wears in. Involute flanks are a metal-gear refinement; wooden gearing
   historically used straight or cycloidal-ish flanks whose virtue is that
   they can be laid out with a straightedge and a cog template (§1.4).
   (Gear fundamentals: Encyclopaedia Britannica, "Gear",
   https://www.britannica.com/technology/gear — verified fetched.)
3. **Dividing the circle into N.** Three real methods, in increasing
   instrument order:
   - *Stepping off*: set dividers to the chord
     `s = 2R·sin(π/N)` and step round the pitch circle, pricking each step.
     E.g. R = 120 mm, N = 12: `s = 2·120·sin15° = 62.1 mm`. Divider-point
     placement by eye is good to about ±0.25–0.5 mm per step; errors
     partially random-walk (≈0.3·√N mm ≈ 1 mm at N = 12) plus a systematic
     component if the chord is set wrong (0.1 mm short × 12 = 1.2 mm at
     closure). The closure gap is the check: adjust the dividers by
     gap/N and re-step. This self-correcting loop is *the* pre-industrial
     dividing method and it is also a perfect game loop (§3.2).
   - *Bisection*: halve repeatedly with compass arcs for N = 2ᵏ; combine
     thirds/quadrants constructions for N = 3·2ᵏa (e.g. divide into three
     by the half-radius perpendicular construction — a worked example is
     Popular Woodworking, "Dividing a Circle into Three Without a Compass
     or Protractor", https://www.popularwoodworking.com/editors-blog/dividing-a-circle-into-three-without-a-protractor/ — verified fetched).
   - *Dividing plate/engine*: for repeat work, a cranked index plate with
     change wheels (the gear-cutting dividing head) — machine-age, deferred
     in Creëer's ladder (G3.6/G6) and out of phase-2 scope.
4. **Tooth profile.** One tooth is drawn/profiled (root circle, tip circle,
   flanks), then rotated/stepped N times. On paper this is exactly the
   sector-replication the existing pen does (§0); on wood it is a template
   (§1.4) or dividers stepping the *points*.

### 1.3 Laying out on the wood blank

The blank is prepared first: a slab/flitch sawn or riven oversize, seasoned,
its faces planed flat enough to take a line, grain direction chosen (§1.1).
Then, in order:

1. **Prick the centre** with an awl (a dot that survives handling; a pencil
   cross does not). Centre first, circles second, divisions third — the
   order matters and is the craft.
2. **Scribe the circles** with dividers/beam compass: needle in the centre
   prick, pencil/knife leg at the radius. Knife-scribed lines in wood are
   ~0.2–0.5 mm wide and, crucially, the knife *severs surface fibres* so the
   line is also a shallow groove the saw can start in. Scribe lines are cut
   on the **waste side** of the intended surface, so planing/sawing to the
   line leaves the line just visible until the last pass — the woodworker's
   universal "leave the line" rule.
3. **Step the divisions** with dividers on the pitch circle, pricking each
   point; check closure; correct and re-step (§1.2). Rule spokes from
   centre to each prick with a straightedge and knife.
4. **Draw one tooth** (root/tip arcs + flanks) with a template or by setting
   off tooth thickness (half the circular pitch at the pitch circle) at
   each division; step/rotate it round. For a cam, draw the lift curve
   directly (rise arc, dwell computed from the follower geometry) — no
   symmetry, which is why the pen's N = 1 case matters.
5. **Bore the centre hole** (awl enlargement, auger, or spoon bit) — bored
   *before* fine paring in much real practice, because boring a finished
   toothed blank tears teeth; and the bored hole is then the datum for
   test-turning the blank (§1.7). The `g3-plan.md` order ("saw & chisel
   along the outline, and bore the centre axle hole") is the player's
   choice in-game, not a forced order — another reason transfer must not
   hard-code a sequence.

### 1.4 Templates and patterns

- **Paper/pattern transfer**: the full-size drawing on paper, parchment or
  thin board is pinned or lightly glued to the blank, and the outline is
  either pricked through (awl pricks at every vertex/intersection, then the
  paper comes off and the pricks are joined with a knife/straightedge) or
  scribed directly around the paper edge. Pricking is the key-points
  method: it transfers *points*, not lines, so the woodworker re-draws the
  lines in wood with their own straightedge — accuracy is carried by the
  pricks (±0.3 mm class), style by the hand.
- **Stick/board templates**: a thin board (zinc, sheet metal, or scrap wood)
  cut once to one tooth profile, used as a repeating jig: place at each
  division, knife round it, step on. One good tooth, N times, is how
  uniformity was achieved without a dividing engine. Templates are *made
  things* in the world — in Creëer terms, a thin solid piece whose edge
  guides the knife (contact), with its own wear.
- **Profile sticks / story poles** for repeated parts across a build, same
  idea.

In game terms all three are the same generic capability: **marks on a solid
plus straight template edges on a solid**, applied by held point/wedge
tools. §3.3 maps this; §4 steps 1 and 5 build it. No "pattern mode" may
exist (LAWS 7/8): the paper is a physical sheet, the pricks are marks, the
template is a thin body.

### 1.5 Holding the work: bench, hook, holdfast, clamp

Real bench holding for sawing/par­ing a slab, strongest first (all are
ordinary bodies, bonds and friction — no bench-specific code):

- **Bench hook / bench stop**: an L-shaped batten nailed or hooked to the
  bench top edge; the work is pushed *against* the stop, so sawing forces
  (which push the work away from the sawyer) are taken by the stop in
  compression, not by friction. For paring with a chisel the stop takes the
  ~20–50 N push (§1.6).
- **Holdfast**: a steel bar with a hooked jaw, shank jammed at a slight
  angle (≈10–15° from vertical) in a round dog hole in the bench top; the
  jaw hooks over the work edge and the jam converts downward force into
  clamping. Holding power is hundreds of newtons (a well-set holdfast will
  lift a bench corner) — far beyond sawing loads, and it releases with a
  tap. Geometry does the work: shank in a hole slightly smaller than the
  shank, angled so load wedges it tighter.
- **Screw clamp / hand screw / G-clamp**: screw threads are outside Creëer's
  current fastener set (`data/fasteners.ron`: nail, peg, lashing kinds);
  a clamp in-game is a wedge/lashing/pegged jaw until threads arrive.
  A nailed batten across the slab (work nailed to a sacrificial batten
  screwed/nailed to the bench) is the pre-industrial equivalent and uses
  existing JointLaw bonds directly.
- **The player's other hand / a mate's hand**: friction only, ≈250–300 N
  along a pole for two hands in-game (`docs/future-improvements.md`,
  "Two hands pull along a pole…"). Sawing forces (~20–80 N) are within a
  firm hand; chisel pushes are too, *if* the hand can also be the striking
  hand — it cannot (one tool hand, §0), which is why the bench stop matters.

Bench itself: top slabs on legs, dog holes (a top built from parallel slabs
with gaps reads as dog holes with zero new systems), front vice deferred
(threaded). A starter bench belongs in kit/starter-folio data (§4 step 3).

### 1.6 Removing the waste: saw, then pare, then bore

**Sawing.** A frame/bow saw (0.607 m blade, 2.2 mm kerf in-pack,
`data/tools.ron:31`) or a hand/panel saw cuts the outline *outside* the
line ("leave the line"), waste-side. Cut direction matters in wood: cross
grain is slower and rougher than ripping; kerfs wander if rushed. Numbers
used in §1.8: hand-sawing sustained mechanical power ≈25–75 W (a working
craftsman's sustainable output; the in-game hand crank peaks at 180 W /
stalls at 40 N·m, ADR-0045 — same human engine). Specific cutting energies
for wood from the calibration survey: power-saw bands 5–35 MJ/m³ softwood
cross-grain (`docs/research/tool-work-calibration.md`); the in-pack
`u_saw = 50 MJ/m³` for spruce C24 sits above that band and needs the
step-0 check in §4.

**Paring.** After sawing to ≈1–3 mm outside the line, the outline is pared
to the scribed line with a chisel (bevel-down as a slicing guide, pushed by
hand for finishing, tapped with a mallet for bulk) or an adze/gouge for
curves. A chisel is a *wedge* tool: in Creëer it is already
`ContactProfile::Wedge(Edge)` (`items/contact.rs:35`) and
`apply_contact` sizes its bite from edge radius, angle, friction and grain
(`sizing.rs:154-291`) — paring should emerge from that, including splitting
ahead of the edge when pared across end grain. Mallet taps are ≈2–5 J
(0.4–0.6 kg mallet at 3–4 m/s); hand-pushed paring is a sustained ≈10–30 W
drag. The two-tool problem (chisel in left hand, mallet in right) is real
craft but beyond today's hands (§6); phase 2 pares with the chisel as a
directly driven wedge, as a bodger pares with a drawknife/adze in both
hands — one tool, two-handed grip, which the carry law approximates.

**Boring.** A brace auger: lead screw pulls the bit in at its pitch
(≈20–30 mm per turn for a coarse wood auger — a Ø62 mm axle hole through a
52 mm slab is only ≈2 turns of the screw, the work is torque, not turns).
Two-handed brace torque is ≈10–20 N·m; energy ≈ torque × angle ≈
15 N·m × 12 rad ≈ 180 J for the hole. Divide by the removed volume
(π·0.031²·0.052 ≈ 1.6×10⁻⁴ m³) and the *effective* specific energy is
≈1.1 MJ/m³ — an order of magnitude below the pack's `u_bore = 12 MJ/m³`.
Either the pack value bundles powered-boring losses (chip evacuation,
friction in a deep hole) that do not apply to a shallow hand bore, or it is
simply mis-sized for hand work. §4 step 0 measures and corrects the *data*;
the code path (Auger profile → `SolidCut::Bore`, `sizing.rs:56-81`) already
exists and its depth-per-energy formula `depth = E/(A·u_bore)` will then
give ≈5–10 mm of depth per brace-turn's worth of energy — boring in a
handful of turns, as in reality.

**Waste strategy (the satisfying real method).** Nobody saws the whole
waste away as kerf. Corners and big waste are **split/hewn off first**
(wedge along the grain: fracture energy `g_split = 200 J/m²` for spruce —
a 0.05 m² split is ≈10 J of fracture work), the saw only cuts the last
centimetres near the line where splitting would run into finished work, and
the chisel pares. A 300×300×52 mm slab roughed to a Ø290 mm blank by
splitting the corners away costs maybe 20–40 wedge blows; sawing the same
waste as pure kerf (path ≈0.9 m × kerf 2.2 mm × 52 mm ≈ 1.0×10⁻⁴ m³) costs
≈5 kJ at the pack value — minutes of sawing for what splitting does in
seconds. The game must let the player choose, and the physics must reward
the real method (it already does, via `g_split` vs `u_saw`). This staging
is also the G3.1 phase-4 loop (hewing → chalk-line sawing) arriving early —
one more reason the transfer/marks system must be generic.

### 1.7 Proving the gear

- **Test-turn on its own axle**: the bored blank on a shaft or even a peg,
  spun by hand. Eccentricity shows as wobble; a tooth high spot shows as a
  catch. This is the craftsman's balance/runout check and needs no numbers
  shown to the player — the wobble is *seen* (LAWS 8).
- **Mesh test**: roll it against its mate by hand (or against the intended
  pinion) through a full turn. Tight spots, clicking teeth and backlash are
  felt/heard. In Creëer this emerges if the mating distance is set by the
  shafts' real placement and the drawn teeth are the real cells (§3.5);
  the drivetrain's analytic mesh (§0) cannot show it, which is the honest
  limit recorded in §6.
- **Marking the high tooth**: chalk/rubbing on the tight tooth, pare a
  shaving, re-test. The loop (turn → mark → pare) is the finish work and
  needs nothing but marks (§4 step 1) and a turnable mount (a peg through
  the bore in a bench-top hole is enough).

### 1.8 Time and energy budget for one 12-tooth cog (the plan's 1–2 min test)

Worked example (the existing pen's default, `gear_guide(12)`:
pitch R = 0.12 m, bore R = 31 mm, thickness 52 mm, tip R ≈ 0.137 m;
slab 300×300×52 mm):

| Operation | Volume / work | Energy (method) | Time at human power |
|---|---|---|---|
| Split/hew corners to Ø290 blank | 4 splits × ≈0.02–0.05 m² at `g_split` 200 J/m² + wedge driving | ≈50–150 J (wedge sizing) | 30–60 s with repositioning |
| Saw outline ≈3 mm outside line (path ≈0.95 m) | kerf V ≈ 0.95×0.0022×0.052 ≈ 1.1×10⁻⁴ m³ | 1.1×10⁻⁴ × u_saw: 5.5 kJ @ pack 50 MJ/m³; 1.6–3.8 kJ @ research band 15–35 MJ/m³ | @30 W drag-sawing: 55–185 s |
| Bore Ø62 × 52 mm | V ≈ 1.6×10⁻⁴ m³ | ≈180 J (torque×angle, §1.6) | 15–30 s (≈2–3 turns + clearing) |
| Pare 48 tooth flanks to line (≈1.5 mm × 18 mm × 52 mm each) | V ≈ 6.7×10⁻⁵ m³ total | wedge penetration, not u-based; ≈200–500 mallet taps ≈2 J or hand-push ≈15 W | 60–180 s |

Total by the real method: **≈3–6 min at pack values, ≈2–4 min if `u_saw`
lands mid-band**. The plan wants "methodical, ~1–2 min per log/cog by hand"
(`g3-plan.md` phase 4). That target is reachable only with (a) waste mostly
split/hewn (no kerf volume), (b) a recalibrated `u_saw`, and (c) paring by
hand-push rather than mallet taps. §4 step 0 is therefore a *measurement*
step (re-derive `u_saw`/`u_bore` from published bands + torque arithmetic,
change data, re-run the ADR-0048 stroke tests), not a tuning fudge. If the
numbers still land at 3+ min, the honest lever is slab size (a smaller
first cog: 8 teeth, R = 0.08 m halves every path length) — the starter
content choice, §5.

---

## 2. Prior work in games, engines and papers

| Source | How it does close-up making | What transfers to Creëer / what to refuse |
|---|---|---|
| **Vintage Story knapping & clay forming** (wiki verified fetched: https://wiki.vintagestory.at/Knapping , https://wiki.vintagestory.at/Clay_Forming) | A flat 10×10 voxel grid appears on a surface in the world; orange-highlighted voxels must be removed (knapping) or green filled / orange removed (clay), click or hold to work at your own pace, sit (G) to get closer, free mouse with Alt/dialog. Mistakes that would destroy required voxels are prevented by the game. Layers appear on completion; the finished item jumps to inventory. | **Take**: in-world placement (grid on a real surface, not a menu), sit/lean-to-get-closer as a body pose, work-at-your-own-pace holding. **Refuse**: the fixed template grid, the "prevented mistakes", the inventory pop-in, and the hidden recipe. Creëer's outcome must be the cells that remain after real contacts, mistakes included (a tooth pared too far is a shorter tooth, forever). |
| **Kingdom Come: Deliverance smithing** | Close over-shoulder camera at the anvil; strike rhythm drives heat/quality; a minigame feel with timing windows. | **Take**: camera framing that keeps hands, tool and workpiece in one readable shot; rhythm you can hear. **Refuse**: timing-window quality scoring (hidden knowledge, LAWS 8) and any "quality %" outcome. In Creëer the steel's response is the simulation's temperature/strain, not a score. |
| **Car Mechanic Simulator / House Flipper** (workshop "interaction mode") | Camera cuts to a close, often scripted-angle view of the bolt/part; click sequences assemble. | **Take**: the idea that fine work deserves a different framing, reached by aiming at the work. **Refuse**: teleporting the camera to a canned angle that breaks the one aim path, and click-sequence assembly with no forces. Creëer's close camera must remain the player's own eyes/boom (§3.4). |
| **Hardspace: Shipbreaker** (publisher page verified fetched: https://www.blackbirdinteractive.com/shipbreaker) | First-person salvage with tether physics; cutting tool severs structures along aim; pieces separate by real joints/bonds. | **Take**: one tool whose effect is "where you cut is what separates", judgement by eye, pieces behaving once free. Creëer already has this shape (`apply_contact` + bond severance). **Refuse**: the cutter's preview lines/targeting aids that show the cut before it happens (LAWS 8 removed exactly this in ADR-0053). |
| **Teardown** | Fully destructible voxel matter; every tool is a volume removing matter; no modes. | **Take**: proof that "one removal path, emergent outcomes" is playable and fun at scale. **Refuse**: voxel resolution as truth (Creëer is compound-convex cells, ADR-0046; a 2.2 mm kerf at voxel scale is not representable the same way) and the absence of material law (grain, `g_split`). |
| **Medieval Engineers / Space Engineers (G-blocks, keens)** | Grid-snapped block assembly; rotors/hinges as placed blocks. | Mostly a counter-example for the *mounting* step: Creëer's gear must mount by its measured bore/radius onto a real shaft (§3.5), not snap to a grid. Useful only for "players expect a gear to just mesh when centres are right" — which Creëer satisfies through `topology.rs` centre-distance rule, with the carved gear's real radius as the input. |
| **Besiege / KSP** | Part assembly with symmetry tools (KSP radial symmetry is the direct ancestor of the N-fold pen). | **Take**: radial symmetry as a *drawing aid* (KSP's symmetry stage in the editor ≈ Creëer's paper pen). **Refuse**: symmetry as a physics guarantee — in KSP the mirrored parts are identical by construction; in Creëer the paper is symmetric but the wood is not, and the player cuts each tooth by hand. The pen promises a symmetric *drawing*, never a symmetric part. |
| **Factorio** (art reference, `docs/art-style.md`) | Even close-up machine work reads as chunky, bevelled, worn solids. | Art direction for bench/holdfast/tools: timber, steel, leather; no glowing guides. The scribed line is a dark thin groove in wood, the kerf is `wood_cut` bright (existing token), sawdust is `Bulk`. |
| **Atkins, *The Science and Engineering of Cutting* (1990); USDA Wood Handbook (FPL-GTR-113)** | Specific cutting energy by grain angle and tool geometry; wood strength/fracture by direction (the Hankinson/MatterLaw basis already in pack data, ADR-0056). | The physics basis for step 0 calibration (§4) and for why `u(θ)` with grain angle, already in `sizing.rs`, is the right shape. Wood Handbook values (spruce f_t,0 ≈ 14 MPa class) cross-check the pack row in §1.8. |
| **Compound-convex cutting literature** (surveyed in `docs/research/unified-matter-prior-work.md`) | Half-space clipping of convex cells by swept tool volumes; bond severance on cut faces. | Already Creëer's engine (ADR-0046). Relevant limit for phase 2: a gear sawn tooth-by-tooth is the cell-count worst case (§3.6) — the prior-work field's answer is coplanar coalescing, which `shapes.rs` already does soft-capped. |

**Pattern across the survey:** every shipped game that players love for
close work does one of two things — it either (a) replaces the world with a
grid/template minigame (Vintage Story, KCD timing, CMS clicks), which LAWS
6–8 and principle 14 forbid, or (b) keeps the world and moves the camera
(Hardspace, Teardown), which is Creëer's path. The research question is
therefore narrow: **how close does the existing first/third-person camera
system get, with the avatar's own stoop and the boom's pull-in, before it
stops being readable — and is that enough?** §3.4 answers from the code.

---

## 3. Mapping onto Creëer

### 3.1 The one path, restated for this topic

Everything phase 2 adds must reduce to: **a held thing (tool, paper, template,
slab) contacts matter; `apply_contact` (or a mark-only contact) sizes the
change from the workpiece's `MatterLaw`; bonds and gravity decide the rest**
(ARCHITECTURE §2). Concretely, per operation:

| Operation | Contact today | Missing piece |
|---|---|---|
| Scribe a line | — (no marks) | Mark contact: a Point/Wedge tip dragged on a surface lays a body-local segment in the solid's marks list. No volume removed (or a ≤0.1 mm scratch via the existing Peel machinery). Generic: chalk, charcoal, knife, awl all lay marks; the mark's colour/width are tool data. |
| Prick a point | — | Same system, zero-length mark (dot). Through paper: the ray hits the paper sheet solid first, then the slab — server already raycasts layered solids for aim; the prick marks the *slab* (and optionally dents the paper). |
| Saw along the line | Swing-strike `Toothed` contact (`sizing.rs:125-152`) | A **drag-stroke contact**: toothed edge already engaged in a kerf, moving along its length. Energy per step = resisting force × travel, sourced from the hand's motion (see §4 step 6 for the two implementation options). The powered saw's per-tick contacts (`mech_saw.rs`, ADR-0062) are the template: a motion source emitting `Contact`s. |
| Pare a tooth | Swing-strike `Wedge` (`sizing.rs:154-291`) | Exists. Tuning only: a chisel's `Edge` (angle ≈25–30°, radius ≈10–30 µm honed) as pack/tool data; hand-push paring may need the drag treatment too (step 6, same mechanism, Wedge profile). |
| Bore the centre | Swing-strike `Auger` (`sizing.rs:56-81`) | A **rotary contact**: energy = torque × angle per turn, emitted while the brace turns. The hand crank (`MechKind::Crank`, Hill curve in ADR-0045) is the human-power model to reuse. Interim: strike-path boring works today (§6). |
| Hold the slab | Grip carry (575 N), friction | Bench stop + holdfast as bodies/bonds (§1.5). No code: starter bench content + a hold-escalation test. |
| Prove the tooth | — | Test-turn: bore on a peg, rotate by hand (existing grab/turn of a held body, or shaft crank). Mark high tooth (marks), pare, repeat. |

### 3.2 The radial pen, finished (paper only — no physics)

The pen is a *drawing* tool; finishing it touches no simulation. Required
fixes and additions, all in `creeer_building::carve_pattern` +
`draft_ui/{carve_draw,canvas,bars}.rs`:

1. **Persist the pattern on the sheet** (today it evaporates, §0). Add
   `outlines: Vec<CarvePattern>` (serde-default) to `Sheet`, move the pad's
   active pattern to point into the active sheet's outline list. Old RON
   loads unchanged (default empty). This is shared-file format, not save or
   protocol format — folios are local RON today (ADR-0044), so no version
   bump anywhere else.
2. **Fix symmetry change** (bug #15): on fold change, re-canonicalise every
   sector point into the new sector (`angle mod new_step`), wrap-aware
   dedup (`min(|a−b|, step−|a−b|) < eps`), re-sort. Test from the bug hunt:
   points drawn at 12×, set 36×, assert canonical + no duplicate neighbours.
3. **Eraser by proximity, not by pop order**: right-click currently pops
   the last-added sector point (`canvas.rs:116`); replace with nearest-point
   hit-test in sector space (same 14 px/zoom radius as other snaps).
4. **Layout guides as pencil construction geometry** (never ink, never
   buildable — the existing `Guide` contract, `draft.rs:57-62`):
   bore circle, pitch circle, root circle, tip circle, N spokes, and —
   the craftsman's aid — **chord-step ticks**: the N division points on the
   pitch circle drawn as short prick-crosses, so the player sees exactly
   what stepping off (§1.2) will produce on wood. All derived from the
   pattern's radii; all in the graphite layer (`carve_draw.rs` already
   draws bore/pitch/outer circles and spokes — add root circle + ticks).
5. **Honest gear guide**: replace the fractional trapezoid
   (`carve_pattern.rs:54-59`: root at `pitch−1.05m`, tip at `pitch+0.85m`)
   with named module geometry — `m = 2R/N`, addendum `1.0m`, dedendum
   `1.25m`, tooth thickness `πm/2` at pitch — with a comment citing the
   wooden-gear clearance rationale (§1.2). This is a *guide generator*
   (data the player then edits by hand), not a part definition; the
   distinction must stay obvious in code structure (guides live in
   `creeer_building`, parts are solids).
6. **Validate the contour**: `full_contour` must be a simple (non-self-
   intersecting) polygon before it can be transferred; the pen refuses/warns
   in paper when sector points cross (check at draw time, cheap for
   ≤36×8 points). Also reject non-finite/out-of-range radii at RON load
   (same boundary validation the bug hunt asked for folios generally,
   `drafting.md` #3 — do it for patterns in this step, note the folio-wide
   fix as follow-on).

What the pen must **not** grow: an involute solver, a gear-ratio/mesh
calculator, or a "will it mesh?" preview (LAWS 8: no predictions; meshing is
proven by rolling real gears, §1.7). KSP's CoM overlay stays deferred to CAD.

### 3.3 Transfer: paper → slab (the marks system)

The lawful transfer (§1.4) needs exactly one new generic capability:
**marks stored on a solid**.

- **Representation**: `marks: Vec<Mark>` on `SolidBody` (body-local),
  `Mark { a: DVec3, b: DVec3, kind: u8/tool-data-index }` — a segment on a
  face (a == b for a prick). Carried in `SolidSpec` (codec + save `SOLI`
  section, ARCHITECTURE §4), replicated like cells, rendered as thin dark
  lines/dots slightly offset from the surface (face-tagged like
  `FaceSurface`, so a mark drawn on the grain side reads correctly after
  the solid is turned). Marks are *data on matter*, saved with it, visible
  to everyone — the multiplayer-honest version of the drafting pad's
  client-local staking.
- **Laying marks**: a held tool whose working end is a Point (scribe, awl,
  chalk — all `WorkingEnd::Point` data, §0) in contact with a solid face
  lays segments along its tip path. The contact is server-judged like any
  strike (aim locked at press, tip path from the tool's held pose); the
  *stored* result is only the mark — no volume, no energy bookkeeping
  beyond a sub-mm scratch if the tool is a knife-scribe (Peel at trivial
  depth, charged to `apply_contact` normally when the player bears down).
  Dragging is the new input shape (§4 step 6 covers the streamed-aim
  question once, for saw, chisel and scribe together).
- **Pricking through paper**: the paper pattern is a physical thin sheet
  (a `Piece`/`SolidBody` from the folio's outline — a flat Box solid with
  the contour drawn as marks on it, made when the player "prints" the
  pattern: a hand action, not a menu-to-inventory). Laid on the slab and
  held/pinned (hand, holdfast, or a nail through a corner — existing bonds),
  awl pricks through it mark the slab (§3.1). The paper's own contour
  marks are how the player aligns it: by eye against slab edges/centre
  prick, with the existing two-handed hold. No snap is needed or wanted at
  this scale: paper is light, hands are strong, and misaligned paper is a
  recoverable craft error (lift, re-lay).
- **Joining pricks**: scribe/knife + straightedge. The straightedge is a
  plain batten held against two pricks; the knife tip rides its edge by
  contact. Emergent, no code.
- **Direct layout (no paper)**: centre prick → compass circles → stepped
  divisions → spokes (§1.3) uses the same marks + a dividers tool (two
  Point legs; placing = two aim contacts; radius carried by the tool's
  opened angle, set by hand against the paper pattern or a rule). The
  dividers/stepping interaction is specified in §4 step 5; it is the most
  novel input and the easiest to simplify wrongly, so it gets its own step
  and playtest gate.

### 3.4 The close-up jig: bench (real) + camera (client only)

**Bench/jig = ordinary matter.** Starter content (data + a starter folio):
bench from kit timbers (top slabs with dog-hole gaps, legs, stretchers,
nailed — existing building), a bench hook batten, one holdfast (bent steel
bar: two cylinders + jaw as one made item, §4 step 3), slabs from the kit.
The jig claim "clamps the slab" is then *tested*, not asserted: pendulum/
pull test — lateral force to slip the slab ≥ 200 N (sawing ≈20–80 N,
paring push ≈50 N, with margin), lift-off needs the holdfast tapped loose.
If friction + hook + holdfast cannot reach it with today's contact law,
that is a physics finding to record, not a mode to add.

**Camera = client view only, no new player action** (LAWS 6: the action
list is fixed; adding one needs the user's approval). Proposal, in order of
preference:

1. **Lean-in by standing close + Fine aim.** First person already stoops
   to low work and the eyes follow the drawn head (`planet_camera.rs:88-114`);
   third person already pulls the boom in to 0.2 m before obstacles
   (`:145-168`). At a 0.9 m bench with hands at ARM 0.75 m, the workpiece
   is 0.5–0.8 m from the eyes — a 300 mm gear subtends ~25° — readable, if
   the drawn hands/tool don't occlude it. Reuse `Action::Fine` (Ctrl,
   existing "finer & lock angle" while holding) to scale look rate down
   while aiming within ARM of held-tool work: pure client sensitivity, the
   same class of assist as the drafting pad's zoom. No protocol, no new
   action, no sim knowledge.
2. **Boom assist while Fine**: while Fine is held and the aim is within
   ARM of a solid, pull the third-person boom target from 4.5 m toward
   ~1.2 m (still ≥ own-body 0.7 m hide threshold logic), releasing gently
   (the existing `BACK_OUT` easing). This is the KCD-framing equivalent
   without a cutscene camera.
3. **What not to do**: no orbited "work mode" camera detached from the
   avatar (breaks the one aim path and eye-occlusion rule, ARCHITECTURE
   §2), no time slowdown, no cursor-freeze. If playtest shows the avatar's
   own drawn body occluding the work in first person, the fix is the
   existing first-person body rules (`people.rs` headless outfit), not a
   new view.

Aim at close range has one known hazard already in the tree: the server
casts some aims along azimuth only (standing-tree fix-aim,
`docs/future-improvements.md` "A standing-tree blow is cast along the
look's azimuth"). For bench work at pitch-down angles the pen/saw aim must
be judged as seen (the general rule); the step-4 playtest must include a
pitched-down cut-line accuracy check (scribe a line, verify server marks
land on the client's aim within a few mm at 0.6 m).

### 3.5 From carved solid to machine part (measure, don't spawn)

The gap (§0): `MechKind::Gear{radius, teeth}` is analytic; a carved gear is
a `SolidBody`. Lawful connection (LAWS 1, 4): **the solid is the gear; the
drivetrain reads measured numbers off it.**

- At mount time (existing mount interaction, `MountHost::Entity` +
  coaxial attachment, ADR-0045 §1), derive from the solid's cells in its
  bore frame: pitch radius = (root+tip)/2 mean over teeth, teeth = count
  of tip lobes in the projected contour, bore radius from the bore cells,
  mass/inertia from `mass_properties()` (already exact per cell). All
  deterministic `f64`, computed identically server-side; the *client*
  draws the gear from its cells (`solid_meshes.rs` path), never from
  `spur_gear_contour`, when the mounted part is a solid. LAWS 4 holds:
  drawn = simulated = the cells.
- Meshing then follows the existing centre-distance rule with the *measured*
  radius: a gear carved 5 mm oversize simply won't auto-mesh at the
  analytic centres — the player moves the bearing (real placement, real
  consequence), exactly the §1.7 mesh test.
- Honest limits (record in ADR + future-improvements): the 1-D drivetrain
  still assumes rigid analytic flanks (backlash fixed 0.01 in
  `Element::Gear`); tooth-tooth contact sound/wobble from eccentricity is
  not simulated (inertia is exact, wobble torque is not); a gear carved
  with a tooth missing still reports its measured teeth count. Phase 2
  delivers "carved gear runs in a drivetrain at its measured size", not
  tooth-contact simulation.

### 3.6 Performance shape (worst server tick ≤ 5 ms)

- One `apply_contact` = one clip of ≤~200 convex cells + bond re-derivation
  (bbox-rejected pairs) + commit. ADR-0059 measured ≈0.45 ms at 48 cells
  including the structural sweep; a gear mid-carving (100–300 cells after
  coalescing refuses nonconvex merges) is the worst case — §4 step 6
  benches it explicitly with a tick gate, and step 2's "rough by splitting"
  workflow keeps cell counts low early (few big planes) vs sawing the whole
  outline (many small kerfs). If a tick breaches 5 ms, the lawful fixes are
  coalescing quality and bond-derivation culling — never a coarser cut.
- Drag strokes emit contacts per simulation step while engaged — bounded by
  the same one-contact-per-step rule as the powered saw today; a bench
  scene (`--play-bench` style, new "cog" scene in step 6) gates it.
- Client re-mesh per cut revision reuses ADR-0060's decode-once cache;
  marks render as one batched line set per solid (10² segments ≪ 0.1 ms).
- Paper pad changes are client-frame only; the O(n²) hover intersections
  (`tools.rs:244-264`, bug hunt #11) must be cached by folio revision before
  outlines grow the member count — folded into step 2.

### 3.7 Save / protocol impact (summary; per-step detail in §4)

| Change | Save | Protocol |
|---|---|---|
| Pattern on `Sheet` (`outlines`) | None (folios are local RON; serde-default keeps old files) | None |
| Marks on `SolidBody` | In `SolidSpec` → `SOLI` section rides along; old saves = empty marks | `SolidSpec` grows by the marks vec (small; version bump with the branch) |
| Scribe/awl/saw/chisel/auger tool items | None (made items already save) | None (profile/hardness ride existing item replication) |
| Drag-stroke streamed aim (§4 step 6) | None | **New command traffic** (aim stream while Use held) — the one real protocol decision; flagged for the lead in §6 |
| Bench/holdfast starter content | None (ordinary bodies/bonds) | None |
| Carved-gear mount derivation | Derived from cells at load (not stored) | `MechKind::Gear` unchanged on the wire; derivation is server-side from the replicated solid |

---

## 4. Implementation plan (ordered, one branch per step)

Discipline for every step (LAWS 12): tests written first and seen failing,
shared path built, old path deleted in the same branch, `cargo xtask fast`
green, bench numbers in the ADR addendum. Steps 0–2 are independent of the
current W3 spine; steps 5–8 assume marks (1) and pattern persistence (2).

### Step 0 — Calibration: make the hand-work numbers honest (data only)

- **Files/data**: `data/materials/engineering.ron` (`u_saw`, `u_bore` for
  spruce rows; check oak rows the same way), `docs/research/tool-work-calibration.md`
  addendum table; ADR-0048 addendum justifying new numbers from first
  principles (§1.6 arithmetic: auger torque×angle ≈1 MJ/m³ class; hand-saw
  band 15–35 MJ/m³ cross-grain, rip factor already data).
- **Model**: unchanged code (`depth = E/(A·u_bore)`, kerf `V = E/u_saw`).
- **Tests first**: existing ADR-0048 stroke-count bands re-run against the
  new data — they must be *re-justified*, not loosened: e.g. "a Ø62 mm hand
  bore through 52 mm spruce completes in 2–4 brace-turns' energy
  (150–250 J)"; "sawing the §1.8 outline kerf (≈1.1×10⁻⁴ m³) costs
  1.6–3.8 kJ". A test that only passes because the number moved without the
  derivation in the comment fails review.
- **Perf**: none. **Save/protocol**: none (data hash changes; goldens regen).

### Step 1 — Marks on solids + scribe/awl as made items (the generic keystone)

- **Files**: `crates/creeer_sim/src/solid/mod.rs` (`marks` field, spec
  codec), `solid/spec_codec.rs`, `solid/codec.rs` (tag/version), server
  save `SOLI` path, client `solid_meshes.rs` (mark rendering),
  `data/tools.ron` + making recipes (scribe: steel point in a haft;
  awl: point; chalk: soft lump — all `Point`/`Wedge` piece data, drawn
  procedurally like other made tools).
- **Model**: `Mark { a, b, style: u8 }` body-local; laid by a mark-contact
  (tip on surface, §3.3). A dragged tip lays a segment per network step
  (coalesce collinear consecutive segments within tolerance to bound count).
  Cap per solid by area (marks are data; a scribbled-solid DoS is bounded
  by the same decode limits as cuts).
- **Tests first**: (a) scribe drag across a slab face → marks exist in spec,
  round-trip save/load bit-identical, rendered offset from surface;
  (b) awl tap → dot mark, no volume change (mass ledger exact to 1e-9);
  (c) made-up-material test: marks work on an invented material with no
  code change (LAWS 2 check); (d) knife-scribe bearing down → Peel scratch
  + mark, mass conserved into chips.
- **Perf**: marks are append-only vec ops; rendering batched. Budget:
  contact tick unchanged (<0.1 ms added).
- **Save/protocol**: `SolidSpec` + marks (bump with branch); `SOLI` section
  carries them (missing = empty for old saves).

### Step 2 — Finish the radial pen (persist, fix, guide)

- **Files**: `crates/creeer_building/src/carve_pattern.rs`,
  `draft.rs` (`Sheet.outlines`), `crates/creeer_client/src/draft_ui/{mod,canvas,bars,carve_draw,tools}.rs`
  (revision-cached intersections per bug #11; wrap-aware dedup; symmetry
  re-canonicalisation; nearest-point eraser; root circle + step ticks;
  module-named gear guide; simple-polygon + finiteness validation).
- **Tests first**: bug-hunt #15 cases; RON round-trip with an outline;
  old-RON load (no `outlines` field); self-intersecting sector refused at
  transfer time, drawable-with-warning on paper; 2 000-member sheet hover
  does not recompute intersections per frame (revision cache counter).
- **Perf**: client frame only. **Save/protocol**: none (§3.7).

### Step 3 — Bench, hook, holdfast (content + one made item, no new systems)

- **Files/data**: starter bench folio (`draft_starters.rs` pattern +
  `data/` kit additions if slab sizes need them), holdfast as a made item
  (steel bar pieces; recipe in making data), `--bench cog` scene staging
  (bench + slab + holdfast) in play-bench harness.
- **Tests first**: slab clamped by hook+holdfast resists 200 N lateral /
  100 N lift in the physics tick (force applied through a held tool push,
  player-action style per LAWS 12); holdfast releases by tap; bench
  survives proof load (existing structure tests).
- **Perf**: static bodies sleep; tick cost ≈0. **Save/protocol**: none.

### Step 4 — Close-up camera assist (client only)

- **Files**: `crates/creeer_client/src/planet_camera.rs` (Fine boom
  assist + look-rate scaling), bindings unchanged (`Action::Fine` exists),
  prompts text unchanged in substance.
- **Model**: while Fine held and aim within `reach::ARM` of a solid:
  look sensitivity ×0.35 (smoothstep in/out over 0.15 s), third-person boom
  target 4.5 m → 1.4 m with existing pull-in/back-out easing; first-person
  unchanged (eyes already at the drawn head). Server sees identical inputs.
- **Tests first**: unit tests on the boom/sensitivity law (smooth in/out,
  never nearer than own-body threshold, release restores 4.5 m); playtest
  gate: scribed-line aim accuracy pitched down at 0.6 m (client aim vs
  server mark ≤ 5 mm median) in the step-6 scene.
- **Perf**: client only. **Save/protocol**: none. No new player action
  (LAWS 6 preserved; if the lead wants a dedicated lean key instead, that
  is a §6 decision).

### Step 5 — Pattern transfer + direct layout (paper, pricks, dividers)

- **Files**: client paper-sheet placement (reuse holding/staking paths —
  pattern sheet as a held piece, no new carry law), server mark contacts
  for prick-through-paper and divider placement, `carve_pattern` →
  sheet-piece conversion (contour as marks on the paper body, §3.3),
  dividers as a made item (two Point legs; open angle set by aiming leg
  tips at two marks/paper points and closing the grip — specify in-branch
  with a playtest).
- **Tests first**: prick through laid paper marks the slab at the aim
  (server-judged, through-slab impossible: paper overhanging the slab edge
  pricks air); dividers stepped N times on a pitch circle close within
  1 mm after one correction pass (the §1.2 loop as a test); paper sheet
  mass conserved (paper is matter: offcuts are the sheet, trimmed by the
  same saw/chisel path if the player trims it).
- **Perf**: marks only. **Save/protocol**: marks already in spec (step 1);
  paper piece is an ordinary item.

### Step 6 — Hand-work contacts: dragged saw stroke + pushed chisel (the core physics step)

- **Design**: streamed aim while `Use` is held with a Toothed/Wedge tool
  engaged in matter. Server, per tick: blade patch vs solid cells (same
  patch maths as `sizing.rs`/powered saw), travel along `edge_dir` since
  last tick → stroke energy `E = F_resist · travel` with
  `F_resist = u_saw · kerf · depth_engaged` (power balance: hand power in =
  `u·dV/dt` out; the player's arm speed comes from the existing hands/carry
  law and caps at strength, so feed rate emerges). Emit one `Contact` per
  tick into `apply_contact` exactly as `mech_saw.rs` does for the powered
  blade. Client predicts *sound/kerf dust only* (ADR-0053: never predict
  the cut); server corrections are the cells themselves.
- **Protocol decision** (lead, §6): streamed aim = new command traffic
  (per-tick while held, delta-compressed like avatar input). Fallback if
  rejected: one stroke event per press-drag-release (start+end aims locked,
  server integrates travel) — coarser, same physics, no stream. Recommend
  the stream; it is also what chalk/scribe dragging (step 1) and auger
  turning (step 7) want, so build the transport once.
- **Files**: `crates/creeer_sim/src/solid/work.rs` (stroke sizing entry —
  reuse `plan`, add travel-energy path), server `world/contact_work.rs` +
  new drag session state, client held-tool aim streaming, `mech_saw.rs`
  pattern shared (delete the duplication: one "motion source emits
  contacts" helper used by powered saw, hand drag and auger).
- **Tests first**: (a) dragging a bow saw 0.4 m through 52 mm spruce at
  hand speed kerfs depth = `E/u_saw` band, dust = kerf volume, mass exact;
  (b) dragging *backwards* (teeth reversed) cuts at the same law (real saws
  cut one way — teeth geometry is tool data; if modelled, return feed is
  free: test asserts it); (c) wandering off the scribed line cuts where
  aimed (no line attraction — the line is a mark, not a rail); (d) worst
  tick in the cog scene ≤5 ms with a mid-carve gear (≥150 cells).
- **Perf**: §3.6 budget; bench-gated. **Save/protocol**: cuts already
  replicate/save; only the aim stream is new.

### Step 7 — Rotary hand boring (brace auger turns)

- **Design**: Auger tool engaged at a centre prick; circular hand motion
  (mouse orbit in close-up, or held-tool rotation via the existing turn
  control) streams angle → per-tick `Contact{ Auger, energy = τ·Δθ }`,
  τ from handle radius × hand force (tool/making data; Hill-curve cap like
  the crank). Lead-screw advance is *not* modelled as a constraint: depth
  emerges from `u_bore` (step 0) — if the player turns without bearing
  down, torque is low and the bit skates (chip-out at the hole mouth comes
  from the Bore cut geometry, existing).
- **Tests first**: Ø62 bore through 52 mm spruce in 2–4 turns at realistic
  torque; bore centred on prick ±1 mm; boring off-centre (no prick) wanders
  by the same law (no hidden centring).
- **Perf/save/protocol**: rides step 6's stream; Bore cuts already save.

### Step 8 — Carved gear → drivetrain (measure and mount)

- **Files**: `crates/creeer_sim/src/mech_world/` (derivation from a solid's
  cells in bore frame: pitch radius, teeth lobes, bore; mount accepts a
  solid-backed gear), server mount validation (bore fits shaft radius by
  *measurement*, not by name), client `mech_meshes.rs` (draw solid-backed
  gears from cells via `solid_meshes`, analytic only for spawned kit).
- **Tests first**: carved 12T gear (cells from a scripted carve sequence)
  mounts, meshes with a mate at measured centres (ratio = teeth ratio),
  drives a winch lift; oversize-by-5 mm gear does not mesh at nominal
  centres and does at measured centres; drawn mesh == cell mesh (LAWS 4
  test: rendered outline vs simulated cells tolerance).
- **Perf**: derivation once per mount/revision-change (cache by solid
  revision, ADR-0060 pattern). **Save/protocol**: derivation not stored;
  `MechWorld` save (v16) unchanged; wire `MechKind::Gear` unchanged.

**Sequencing**: 0→1→2 parallel-ish (1 and 2 touch different crates);
3 content-only anytime; 4 client-only anytime; 5 needs 1+2; 6 needs 1
(marks to aim at) and is the long pole; 7 needs 6's stream; 8 needs a
carveable gear (6) but its derivation can be tested on scripted cell
gears before 6 lands. Each step is sized for one agent branch; steps 5
and 6 are the two that need a playtest gate before proceeding (dividers
input; drag-stroke feel).

---

## 5. Player experience

**The minute-by-minute (12T cog, §1.8 numbers, after step 0):**

1. *Paper (1 min).* `N` opens the pad. Gear guide or hand-drawn sector:
   clicks place sector points, every click mirrors 12× live (existing
   behaviour, `carve_draw.rs:98-124`), step-ticks show the divisions the
   wood will get. Save folio. No numbers needed beyond the pad's existing
   red-pencil dimensions (drawings may show numbers — they are the player's
   own, LAWS 8).
2. *Bench (1 min).* Bench already built (starter) or built from the kit.
   Slab laid on the hook, holdfast tapped in. Paper sheet laid on the slab,
   held down by the free hand / a nail. Awl pricks through the paper at
   centre + division ticks + tooth corners (≈45 pricks, each a tap).
   Paper off. Compass/dividers: centre prick → pitch/root/tip circles
   scribed; step divisions with dividers on the pitch circle, check
   closure, correct once (the satisfying craft loop). Knife joins pricks
   along the straightedge; one tooth templated round (template cut earlier
   from card/wood offcut — player-made, §1.4).
3. *Rough out (1–2 min).* Corners split off with the axe/adze along grain
   (chips flying, splits running ahead of the wedge — `chip_out` already
   does this), blank turned octagon→round by paring. Saw follows the
   outside line, kerf dust heaping (mass-conserved `Bulk`, existing).
4. *Teeth (2–3 min).* Saw tooth gaps at 2–3 mm outside the line, chisel
   pares flanks to the scribe line (line disappears pass by pass — the
   visual finish condition, no percentage). Test-turn on a peg: wobble
   seen, high tooth chalked, one paring shaving, re-turn.
5. *Bore + prove (30 s).* Brace auger on the centre prick, two turns,
   clearings shake out. Gear on its shaft between bearings, hand-cranked
   into its mate: rolls, clicks once at the tight tooth, pare, rolls clean.
   Mount in the drivetrain (§3.5); it drives because its cells say so.

**Controls (all existing actions; nothing new to learn):**

| Action (existing binding) | At the bench |
|---|---|
| `N` drafting pad, `L` stake folio, `M` tape (existing) | Design + site layout as today; pattern printed/laid per §3.3 |
| Move/look (mouse) | Stand at bench, lean in; `Ctrl`(Fine) slows look + pulls boom close (step 4) |
| `Use` (LMB) | Tap/swing for strike work (axe, mallet-less chisel taps); **hold + move** = saw stroke / chisel push / scribe drag / auger turn (step 6 stream) |
| `G` grab/hold, `Q` turn held, wheel slide, `R` stand/lay, `Z` roll (existing Holding set) | Lay/turn slab and paper; turn the gear on its peg for test-turning |
| `H` brace (existing) | Hold slab/paper still by hand where no holdfast |
| `F`? — *not proposed*; tool selection stays the existing held-item flow | Scribe/awl/dividers/saw/chisel/auger are items in hand, like every tool |

**Feedback without magic numbers (LAWS 8 audit):** scribed line vanishing
under the saw (progress you can see), kerf widening and dust heap growing,
saw sound pitch with engagement (ADR-0037 driver sounds), chisel bite
changing with grain angle (feel via particle/chip size + sound), split
running ahead (visible crack), auger clearing rhythm, test-turn wobble,
mesh click disappearing. HUD shows only what the pad/drawings show. No
"gear quality", no "% carved", no predicted outline on the wood beyond the
player's own marks — the exact line ADR-0053 deleted must not return as a
"pattern ghost": the transfer marks *are* the guide, and they are gone
once cut away.

---

## 6. Risks, open questions for the user, and deferrals

**Risks (technical):**

1. **Cell explosion mid-carve** (§3.6): a tooth-by-tooth sawn gear is the
   worst case for coalescing + bond derivation. Mitigation is workflow
   (split rough, saw late) + bench gate in step 6; if 5 ms breaches, the
   fix is in `shapes.rs` coalescing, recorded as its own finding — not a
   carve-specific cap.
2. **Drag-stroke aim transport** (step 6) is the one protocol addition and
   the largest interaction risk: streamed aims at close range vs the
   hands' replicated pose must agree to ~mm or strokes feel drunk. The
   fallback (stroke events) is specified; decide before step 6 starts.
3. **Two-tool work** (mallet+chisel, paper-hold+scribe) exceeds the current
   one-load hands model. Phase 2 routes around it (chisel as driven wedge;
   paper pinned/nailed, not hand-held while pricking). True two-tool is a
   hands-model project (also the solo-knapping limit,
   `docs/future-improvements.md`) — defer, do not fake.
4. **Auger/dividers input** in first person may simply be miserable;
   step 5/7 each carry a playtest gate with authority to simplify (e.g.
   dividers set by two aim-taps instead of continuous handling).

**Open questions for the user (design decisions, short list):**

1. Stroke transport: per-tick aim stream (step 6 as specified) or
   press-drag-release stroke events? (Affects protocol + feel.)
2. Close-up assist: Fine-key boom/sensitivity (step 4, no new action) or a
   dedicated lean action (needs LAWS-6 list approval)?
3. Slab cog vs built-up cog gear: is the phase-2 deliverable the carved
   slab gear (weak teeth, §1.1) with built-up pegged cogs as the follow-on,
   or should phase 2 target the built-up gear directly (more systems:
   mortise/peg joints in the rim)?
4. Starter content size: 8T Ø160 mm first cog (hits 1–2 min honestly) or
   12T Ø240 mm (the pen's current default, nearer 3 min)?

**Defer (record in `docs/future-improvements.md` at implementation time):**

- Tooth-contact mesh simulation (phase 2 uses measured analytic mesh, §3.5).
- Two-tool/two-hand tool work; threaded clamps/vice; dividing engine.
- Involute flanks, gear-ratio calculators, mesh prediction in the pad.
- Lathe-turned gears (G3.6 shaping) and metal cogs (G3.2 casting).
- Folio replication/save-in-world (pattern sharing between players) —
  marks replicate; folios remain local RON until that work is scheduled.

**ADR guidance for the implementer:** addendum to ADR-0044 (pen completion,
steps 2/5) and to ADR-0045 (carved-gear mounting, step 8); new `00XX` ADR
only for marks-on-solids + drag-stroke contacts (steps 1/6), with this
document cited as prior work and the §1.8 calibration as its first
"Measured" table. Numbers clash note: name it `docs/adr/00XX-<slug>.md`
per the common brief; the lead assigns the number at merge.

---

## Sources

Verified fetched this session:

- Vintage Story Wiki, "Knapping" — https://wiki.vintagestory.at/Knapping
- Vintage Story Wiki, "Clay Forming" — https://wiki.vintagestory.at/Clay_Forming
- Popular Woodworking, "Dividing a Circle into Three Without a Compass or
  Protractor" — https://www.popularwoodworking.com/editors-blog/dividing-a-circle-into-three-without-a-protractor/
- Encyclopaedia Britannica, "Gear" — https://www.britannica.com/technology/gear
- Blackbird Interactive (Hardspace: Shipbreaker publisher) —
  https://www.blackbirdinteractive.com/shipbreaker

Cited from the repo (read this session): `LAWS.md`, `plan.md`,
`ARCHITECTURE.md`, `docs/milestones/g3-plan.md`, `docs/art-style.md`,
`docs/future-improvements.md`, ADR-0044/0045/0046/0048/0053/0056/0059/0062,
`docs/research/tool-work-calibration.md`, `docs/research/unified-matter-prior-work.md`,
`docs/audits/bug-hunt/drafting.md`, `docs/audits/g3-architecture-audit.md`,
and the code files cited inline by path:line.

Cited from knowledge (standard references; no URL asserted):
USDA Forest Products Laboratory, *Wood Handbook: Wood as an Engineering
Material* (FPL-GTR-113); A. G. Atkins, *The Science and Engineering of
Cutting* (Cambridge, 1990).
