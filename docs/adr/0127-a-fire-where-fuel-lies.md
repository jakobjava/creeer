# ADR-0127: A fire where fuel lies: loose heaps draw air, catch at one side and spread

- **Status:** Accepted
- **Context:** Played by hand from a cold hearth (`forge_play_tests.rs`), the flint and steel lit the tinder, the tinder warmed the charcoal to 915 K, and there it stayed for good: nothing burnt and nothing cooled. A bed was only a fire while a vessel holding a melt stood beside it on the same solid, it got air only from bellows, and heat from an ember warmed all of it at once. A person lights the charcoal first and thinks of the pot later.
- **Builds on:** ADR-0056 (hot sites), ADR-0065 (hearth parcel, embers), ADR-0123 (sleep).

## Prior work

| Source | What it says | Used here |
|---|---|---|
| Ergun, *Fluid flow through packed columns* (1952) | Pressure loss of a packed bed: `150 mu (1-e)^2 v / (e^3 d^2) + 1.75 rho (1-e) v^2 / (e^3 d)` | The resistance a loose heap puts against its own buoyancy |
| Schotte (1960); Zehner and Schluender (1970) and later packed-bed work (measured 350 to 1300 K) | Radiation carries heat between particles as a conductivity `~ 4 F sigma T^3 d`; it dominates in hot beds of large lumps | Lump-to-lump exchange, which spreads a fire through the heap |
| Evans and Emmons, *Combustion of wood charcoal*, Fire Research 1 (1977) 57-66; Thunman, Leckner et al., Combustion and Flame 129 (2002) 30-46 | Wood char's surface burns at `1.715 T exp(-9000/T)` m/s. The constant was read in later packed-bed papers that cite these two (one prints 1.175), not in the originals, which we could not open | The oxidation law of `charcoal_light` |
| FAO, *Simple technologies for charcoal making* (1987) | Lump charcoal stacks at about half its lump density | Half the staged heap is gaps |
| Charcoal in natural-draught grills (Auburn University thesis on charcoal heat transfer) | Emissivity 0.76 to 0.89; briquette surfaces 615 to 845 K without a blower | The order the bed's temperature must come out at |
| Replica bronze casting (EXARC; *Kuml*) | Bronze needs steady double bellows; "best in a pit about 20 cm wide and 20 cm deep"; the mould must be warm | An unblown, open bed must not melt bronze here either |
| Minecraft, Valheim, Vintage Story | A lit fire is a switch with a timer; Vintage Story's forge has a bed temperature raised by bellows | Rejected: here the fire is the matter burning |

## Decision

1. **A bed alone is a site.** Discovery needs a seated bed of fuel; a vessel with something to melt beside it is optional. A vessel set in, filled or lifted out rebuilds the site around the same burning hearth, bit for bit. A charge nothing can melt or reduce (sand) leaves the bed burning alone. One bed is one site; a bed under a shaft is the shaft's.
2. **A heap of lumps has the shape it has** (`creeer_sim::hearth::Heap`). Bulk matter whose bulk density is below its solid density and which has a grain size is a cone at the angle of repose. Its skin radiates (not the whole hearth's top), its foot conducts into the floor, both following the mass left. A bulk recorded as dense as its solid has no gaps: no air passes, and it behaves as before.
3. **It draws its own air, slab by slab.** The heap is a row of upright slabs one lump thick, side by side. In each, the buoyancy of its own hot gas over the slant path works against Ergun's resistance; the air meets the slab's lumps in turn, each taking oxygen from what is left. A heap lit at one side therefore draws little and that air is hot, not mixed with the cold air that seeps through the unlit rest. Bellows add to it.
4. **It catches where it is lit, and spreads.** Sparks and embers heat the first slab; radiation between slabs (solved implicitly, stable at any step, conserving every joule) carries the fire on. A heap is awake while its hottest lump is.
5. **It keeps its heat in.** What shines out comes from the hot inside through the outer lumps: the lump-to-lump radiation resistance over the heap's depth stands in series with the skin's own. The foot radiates onto the floor in series with conduction into it.
6. **Charcoal that burns as measured.** The row `charcoal_wood` had an estimated oxidation rate, about fifteen times slower than the measured one at 900 K. Tests of blown beds are pinned to it, so the measured law is a second row, `charcoal_light`, which the forge scene uses. One row should replace both when those pins are derived anew.
7. **Whole pieces melt.** Solid pieces of matter that melts, lying in a vessel on a burning bed, become its charge (`hot_site_charge.rs`), as grains of their own size.
8. **A pot off the fire is hot** (`hot_site_cast.rs`). A vessel lifted out with its melt is as hot as it, so the melt loses heat only by the vessel's outside (still-air film and radiation), not to a cold mould's face. A mould keeps the time it has been warming while more is poured in. A melt that sets as the last of it arrives is cast like any other. The solute of an alloy family alone (pure tin) is no alloy of 100 %: it is cast by its own row.

Nothing new is saved: shape, draught and spread follow from the lumps' saved state.

## Consequences and limits

- One dimension: a heap is lit from its first slab wherever the ember touches it, and two fires in one heap are not told apart.
- A vessel anywhere on the hearth floor is heated as if it stood in the bed.
- Save and load resume a heap bit for bit until a lump has burnt to ash; after that it resumes from the bed's mass and mean temperature (the ash is not in the saved hearth state; see `docs/future-improvements.md`).
- Whole pieces hold no temperature: they enter the melt at 293 K.
- That a vessel is hot is not saved: loaded with a melt in it, it chills the melt as a cold mould does.
- A casting is born inside its mould's solid box and is pushed out on top of it: it is not lifted or knocked out.

## Measured and rejected

| Tried | Result | Why not |
|---|---|---|
| Ember heat shared over the whole bed, no site without a vessel (as it was) | 0.5 kg reaches 915 K after 7.5 min and stays there for ever, no mass burnt | Neither burns nor cools |
| Free-convection film on the heap's skin (`Nu = 0.15 Ra^(1/3)`) as the only air (worked by hand) | About 64 L/min | Below what the bed loses at burning heat: it goes out |
| The whole hearth top as radiating area (as it was, worked by hand) | 0.31 m2, about 16 kW at 1000 K for 0.5 kg of charcoal | Twice what the draught can feed; the heap's own skin is 0.14 m2 |
| One gas parcel for the whole heap | Gas 380 K; 500 W made against 1.4 kW lost; out when the tinder was spent | Cold air through unlit lumps cooled the fire |
| Slabs side by side, the hot lumps radiating as a bare skin | Lit slab 951 K, 258 W made against 896 W lost; goes out | A heap's skin is cooler than its inside |
| The same with the series resistance, estimated oxidation rate | Lit slab 1130 K while the tinder glows, out 2 minutes after | Real charcoal does not need a blower to stay lit |
| Changing the rate in `charcoal_wood` itself | Five sim tests of blown beds fail (300 L/min peak 1143.5 against 1135 degC, hottest at 900 instead of 300 L/min) | Those pins belong to another milestone; not loosened |
| A pot treated as a mould the moment it leaves the fire (as it was) | 1.38 kg of tin: 0.63 kg frozen in the pot within 6 s of lifting it | The pot is as hot as the tin |
| The mould's contact time begun anew at every pour pulse (as it was) | 0.75 kg set in 4.5 s | A mould that has warmed does not go cold when more is poured |

Played by hand (`forge_play_tests.rs`): tinder caught in 2 blows, 1.38 kg of tin molten 450 s after the pot went on, a bar set 225 s after the pour.

Measured with the decision (`heap_tests.rs`, 0.5 kg, lit by 850 W for 400 s): crosses the heap in about 10 minutes, 1050 to 1110 K, 8.6 kW at most, still burning after 45 minutes, out at 50 with 0.09 kg left. A thirteenth of that heat (850 W for 30 s) does not light it.

## Addendum (2026-12-30): pour physics — the melt leaves over the lowest rim point and lands where it lands

- **Status:** Implemented on branch `track` over the forge-play base (`121af48`), commits
  `275d125` … `f2b6a32`. `Command::Pour` no longer moves melt from hand to target by reach and
  sight; it tips the held vessel, lets the melt leave over the lowest point of its rim, fall freely
  under gravity, and go into whatever open vessel or mould cavity is under that point. Misses spill
  onto the floor or the thing below, lose their heat there and stay as solid metal. Pour suites green
  at writing (7 server pour-filtered tests, 12 `creeer_sim` pour tests). An exit-lean retune
  (`pour_geo.rs`) and the play-bench tilt staging sit uncommitted in the working tree at writing.
- **Context:** the brief's pour row ("Pouring does not ask where the pot is", lifted here): the base
  poured anything molten in the hands into any vessel in reach, beside it or below it alike. The
  player must hold the pot over the mould; nothing snaps and nothing helps from a distance.
- **The stream settles the liquid share.** The pour geometry's charge is the melt's liquid phase
  (`mass·(1−phase_fraction_solid)` m³ in `pour_cmd.rs`): the free surface, head over the lip and
  the spill gate follow the molten part, not a frozen crust riding in the pot.
- **Builds on:** ADR-0127 decision 8 (`hot_site_cast.rs`: a pot off the fire is hot, a mould keeps
  its warming time) and its casting rows; ADR-0056 addendum (G3.2 metal S5: the lumped drain
  `items::pour::drain`, its measured Torricelli numbers) and S6 (the born casting); ADR-0065
  addenda (`heat_state` surface shells, `book_surface_joules`, hot casts step);
  `docs/research/g3-metal-casting.md` §1.8 and §4 S5.

## Prior work

| Source | What it says | Used here |
|---|---|---|
| `docs/research/g3-metal-casting.md` §1.8 Pouring | Exit velocity `v = C_d·√(2·g·h)` (Torricelli; h head above the lip, `C_d` ≈ 0.6–0.9 by lip shape, measured band), mass flow `ṁ = ρ·v·A_lip`; the stream itself is not simulated as fluid; a liquid-metal stream is ballistic for ~1 s; the client draws a stream mesh plus droplets whose width follows ṁ | **Taken.** Exit speed `C_d·√(2gh)` with `C_d = 0.8` (mid-band); ballistic sampling under gravity; stream data in a note for the client; no fluid sim |
| same, §4 S5 moulds and pouring | Pour transfer per tick `ṁ = ρ·C_d·A_lip·√(2g·h)` capped by pool mass; enthalpy travels with mass; slag retained to the last 10 % of pool mass; sealed cavity refuses past a gas-lock fill | **Taken** through the S5 drain: `DrainParams` caller geometry, `retained_fraction = 0.1`, `sealed_fill_fraction = 0.9` |
| ADR-0056 addendum (G3.2 metal S5, 2026-12-13) | The lumped drain `items::pour::drain(source, receptacle, table, params)`: fixed-head step equals the Torricelli value to 0 relative error; 0.5 kg bronze, 0.3 m head, 8 mm lip, `C_d` 0.8 empties in 1.164 s measured against 1.172 s from integrating the shrinking head (0.65 %); partial-drain mass and enthalpy residuals 0 relative, skewed full drain 3.0e-15 | **Taken verbatim** as the matter mover; the pour command states its geometry (lip area, head, gravity, pulse) and reuses the measured drain |
| ADR-0127 decision 8, `hot_site_cast.rs` | A vessel lifted off a fire with its melt is as hot as it; a mould keeps the time it has been warming while more is poured in; the casting is born through the ordinary solid path | **Unchanged receiver side.** The pour feeds the same mould-pool freeze path (`hot_casts_step`); the cached node keeps the mould's contact time across pulses, so more pouring in short pulses warms no less than one long pour |
| ADR-0065 addenda (heat_inward, percussion sparks) | `book_surface_joules` books surface joules into a solid's surface shell through the friction-heat mechanism; `heat_live.friction.dropped_j` counts unbooked shares | **Taken** for the miss quench: the spill's heat above solidus leaves to the thing below when it is a solid with a material row, else to the dropped counter |
| Plane-clipped polyhedron volume | The volume of a box cut by one plane, exact: each face clipped to the plane, capped on it, summed by the divergence form, cap polygon ordered by angle | **Adapted** (`pour_geo::volume_below_plane`), deterministic f64, eps 1e-12; the free surface is its bisection inverse (80 halvings) |
| Free-fall kinematics | `p = lip + v₀·t − up·½·g·t²` | **Taken**; sampled every 0.005 s |

Rejected before this branch: Vintage Story / Minecraft fuel-and-mould GUIs, nugget currencies and
block moulds (research §2.1, already recorded in ADR-0056 S0/S5); nothing new was surveyed away here
beyond them.

## Decision

One generic path for any held hollow block piece (`Form::Block` + `wall > 0`) carrying a partly
molten bulk (`phase_fraction_solid < 1.0`). No vessel IDs, item names or activity words: eligibility
comes from geometry, liquid phase, tilt and what lies under the stream.

**Lip and tilt (`pour_geo.rs`).** The cavity is `size − 2·wall` (m) turned by the body's pose; its
top face (piece +y) is the rim, its four corners in ring order; the lip is the lowest rim corner
along the local up (first in ring order among ties, strict `<` at 1e-15). The settled liquid's free
surface is the plane offset whose below-plane volume equals the liquid's volume `mass / bulk_density`
(m³), by bisection on the exact clipped-box volume; head `h` (m) is that offset minus the lip's
height along up. Spill gate: `h > 0`, else the refusal "the pot is not tilted enough to pour".

**Exit.** Outward is the lip's horizontal direction from the vessel centre, rejected from up
(fallback `DVec3::X` when degenerate); the stream leaves along `normalize(outward·0.135 − up)` at
writing (the lean share retuned during play tuning, see Measured and rejected) with exit speed
`C_d·√(2·g·h)` m/s, `C_d = 0.8`. Gravity `g` is the site planet's acceleration at the vessel's
centre (m/s²), fallback 9.80665 m/s².

**Where it lands (`pour_flow.rs`).** The stream is sampled every `STREAM_DT_S = 0.005` s up to 4 s
of flight: `p = lip + exit_dir·exit_speed·t − up·½·g·t²`. A sample inside another hollow vessel's
cavity box lands there (containers in EntityId order, first match). Otherwise a downward ray from
`p + up·0.02` m over 0.07 m (the source body skipped) finds the first surface: terrain and fixed
geometry land the stream (thing below none); avatars, people and bodies without an item or solid
record are passed through; a hollow vessel's solid box is passed through (phantom skip) so the
stream reaches its cavity or falls past it. Beyond 4 s the fallback landing is the 4 s kinematics
along outward (thing below none).

**The over-mould gate.** The pour proceeds only if some cavity is under the landing point, or the
stream's path passes through some cavity other than the source, or the lip sits horizontally inside
some block piece's x/z footprint at any height (`over_mould`, any `Form::Block` piece); otherwise
"not over the mould". A landing inside the source vessel's own cavity box refuses "cannot pour into
itself". Nothing is snapped and nothing helps from a distance: the target argument of `Command::Pour`
only guards pouring into itself; the melt goes where the stream says.

**The transfer.** One server-authoritative pulse `POUR_PULSE_S = 0.25` s calls the S5 drain with
the vessel's stream geometry: lip area `(min_side·0.15)·(min_side·0.05)` m² (min_side the cavity's
smallest inner edge), `C_d` 0.8, site g, head, dt 0.25 s, the destination cavity's capacity
(x·y·z m³), vented true, sealed fill 0.9 (unused while vented), retained 0.1. The receptacle pool
merges by `LiquidPool::merge`; an empty destination adopts the transferred matter. Source and
destination bulks are written back into their pieces (an emptied bulk is removed at ≤1e-12 kg);
touched bodies' solver masses update and wake. A full destination refuses "the vessel is full"
(occupied volume ≥ capacity − 1e-12 m³) with nothing moved; a zero transfer refuses "nothing poured".
Refusals in plain words, in order: down, nothing in hand to pour from, cannot pour into itself, no
material data loaded, what you hold is not a hollow vessel, what you hold is empty, the melt is
frozen in the pot, what you hold has no valid density, what you hold has no body, the pot is not
tilted enough to pour, not over the mould, no such vessel, the vessel is full, nothing poured, and
the spill's own (the spill has no alloy curve, the spill does not melt, no cell for the spill, no
casting node for the spill, the spill will not cast, no body for the spill).

**Misses (`spill_solid`).** A pour with no receptacle drains into an infinite miss pool (capacity
1e9 m³) and the moved matter spills where it landed. Its heat above solidus
`mass·(h(T) − h(solidus))` J leaves to the thing below when that is a solid with a material row
(`book_surface_joules`); otherwise, and for bare terrain, the dropped counter
(`heat_live.friction.dropped_j`) books it — mass and energy balance exactly in the books either way.
The pool is set to its solidus temperature and born as solid metal where it landed: a cube of volume
`mass / spill density` (m³), half-edge `cbrt(V)/2`, upright on the local up (`rotation arc Y to up`),
resting at `landing + up·half`, through the ordinary solid birth path (`CastingNode::finish` cells,
`body_for_solid`, `add_unlifted`, solids registry). Mass conserved to 1e-9 kg in the miss test.

**What the client needs to draw the stream.** Each successful pulse pushes one note to the holder:
"poured molten matter; stream from (x, y, z) to (x, y, z) w kg at T K" — the lip in world metres to
three decimals (where from), the landing in world metres to three decimals (where to), the mass moved
this pulse in kg to four decimals (how much; the pulse is a fixed 0.25 s server-authoritative step,
so the rate is that mass over 0.25 s), and the source pool's temperature in K to the nearest kelvin
(how hot). Plain words, no percentage, no prediction; the client draws the stream from these fields
without any client-crate change.


### Measured and rejected

| Tried | Result | Why not |
|---|---|---|
| The base pour (reach + sight line into the aimed vessel, beside or below alike) as it was | Anything molten in the hands poured into any vessel in reach | Replaced by stream physics: the brief's pour row, lifted here |
| Stream leaving with a 0.02 lean over the rim (first stream form, before `9b1b8e3`) | The miss test's 0.5 m mould still caught the stream | Lean raised to 0.1 and the miss mould narrowed to 0.1 m together, "so the stream truly misses" (`9b1b8e3`) |
| Exit lean 0.1, as committed | Play tuning still wanted the stream over the rim sooner | Retuned to 0.135 in the working tree at writing, with the play test's tilt staging (`forge_play_tests.rs`, uncommitted) |
| Over-mould gate on the cavity mouth only (inner x/z at the lip, `f685ffe`) | A pot held over a mould blank with no cavity yet refused | Widened to any block piece's x/z footprint at any height (`9f6f932`); the 6 m-away refusal test still refuses |
| The stream stopping on a hollow vessel's solid-box top | The melt landed on the vessel's lid instead of entering its cavity | Phantom skip: hollow vessels are passed through so the cavity or the fall decides (`9f6f932`) |
| Persons, avatars and bodies without item/solid records blocking the stream | The melt stopped on a player between pot and floor | Passed through: the stream lands on terrain, item/solid matter or a cavity, never on a person |
| Spill heat to the thing below only when it is a solid with a material row | An item body or bare terrain below got no receiver | Booked to the dropped counter (`heat_live.friction.dropped_j`), asserted in the miss test (`dropped_j` grows); the books balance exactly either way |

### Validation

- `pour_geo_tests`: box half-cut volumes exact (6.0, 4.0, 8.0, 0.0 m³ at 1e-9); tilted plane
  matches the independent reference to 1e-9 (5.021376461713902 at offset 0.2, 7.992485098169797 at 1.5).
- `pour_cmd_tests` (2) + `pour_cmd_tests2` (1): partial pour mass conserved to 1e-12 and enthalpy to
  1e-6 relative; total pour mass 1e-12; cast mass equals poured mass to 1e-6 relative; refusals
  frozen / not tilted / not over the mould / full with zero mass moved (1e-12); the full cavity
  refuses with mass strictly conserved; the note carries no percentage; the miss spills as solid
  metal with mass conserved to 1e-9 and `dropped_j` grown.
- `hot_site_cast::cast_tests::poured_bronze_freezes_in_the_mould_and_is_born_a_hot_solid` and the
  forge e2e pour/solidify test green; 12 `creeer_sim` pour tests green (Torricelli fixed head,
  shrinking-head full drain, retained tail, sealed vs vented, invented material zero code change).
- Commands at writing: `cargo test -p creeer_server --release pour` → 7 passed, 0 failed;
  `cargo test -p creeer_sim --release pour` → 12 passed, 0 failed.

### Cost

The pour runs on the command, not in the tick: one drain step O(#constituents) plus the stream
sampling, at most 800 sample steps of 4 s at 0.005 s each, each a cavity scan over item bodies and
one short ray — command-time only, no per-tick work added, the 5 ms worst-tick budget untouched by
this slice.

### Limits (also in `docs/future-improvements.md`, Heat)

- The stream is sampled to 4 s of flight; beyond it the fallback landing is the 4 s kinematics
  along outward with nothing below — long falls are clipped, not followed.
- The landing probe is one ray 0.07 m below each sample from 0.02 m above it; thin matter between
  samples, and matter outside the probe band, can be stepped over at high exit speed.
- Persons, avatars and bodies without an item or solid record never stop the stream.
- `over_mould` reads any block piece's x/z footprint at any height and ignores y, so a pot held
  over a solid block's footprint passes the gate even when no cavity is under the stream; the spill
  then runs on the floor.
- Overlapping cavities resolve by EntityId order (first container whose cavity box contains the
  point); the source vessel's own box refuses pouring into itself.
- The lip area is a modelled rectangle, 15 % by 5 % of the cavity's smallest inner edge — not the
  rim's real opening; the pour width share is a constant, not rim geometry.
- The player pour states `vented: true`, so a sealed cavity fills to its full capacity in play; the
  gas-lock fill fraction (0.9) is sim-level only.
- Within one 0.25 s pulse the head is the pulse-start head; the stream geometry is re-derived per
  command, not per pulse substep.
- The spill is born an upright cube on the local up whatever the surface it landed on, at the
  solidus temperature, through `CastingNode::finish` with unit effusivity and ambient mould (the
  freeze book discarded); its porosity is the finish arithmetic's.
- A thing below without a solid record, and bare terrain, take the spill's heat only into the
  dropped counter: they do not warm.
- The note carries lip, landing, pulse mass and source temperature only; exit speed, head and stream
  width are not in it (width follows the rate, research §1.8, client-side).
