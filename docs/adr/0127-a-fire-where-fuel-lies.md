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

## Addendum (2026-12-31): fuel laid on the heap joins it, and a vessel is heated where it stands

- **Status:** Built (first by an agent, `codex/prime-forge-fuel`; reworked on review, below).
- **Prior work:** the view factor from a small face to a surface, summed over patches (Incropera, *Fundamentals of Heat and Mass Transfer*, Eq. 13.2), reciprocity (13.3) and the exchange of two grey surfaces (13.4.2, `creeer_thermal::grey_exchange`); a packed bed's conductivity with radiation between its lumps (Schotte 1960, as decision 4).
- **Fuel (`hot_site_takein.rs`):** a loose piece of the heap's own fuel that lies in it becomes one more of its lumps, with its mass, heat, water and char; the heap weighs that much more. It lies in the heap if it touches it, its middle is over the heap's foot and above the heap's own middle, and it is no longer than the heap is high. Everything else stays the body it is: another matter, a board, a glowing ember, what a hand holds.
- **Heat (`hot_site_view.rs`):** each face of the vessel takes radiation by how much of the glowing slope it sees, at most all of its view. A face within a lump of the slope also takes heat by conduction over one lump; one among the lumps, by the bed's own conductivity. What a face does not see of the heap it sees of the room, and loses to it and the air as a vessel lifted off the fire does (`hot_vessel_loss_w`).
- **The books** of a pot by glowing coals close to a millionth over two minutes, contact and loss included (`a_pot_by_the_coals_closes_the_books`).
- **Limits:** a heap knows one fuel, so wood laid on charcoal lies on it and does not burn with it. A bed as dense as its solid takes nothing in and heats as the closed cavity it was. The pot's own wall holds no heat of its own. Hot gas rising past the pot gives it nothing.

**What the review changed**

| As handed in | Why not |
|---|---|
| Any matter that burns joined any heap | The heap is saved as one fuel: wood would have come back as charcoal (law 3) |
| Of any size | A whole board touching the coals vanished into them |
| A face's view of the heap as summed | Close by, the sum over patches goes over 1, and the pot took more than the fire has; now at most 1 |
| No loss to the room | A pot 40 cm off came to the fire's own heat, only later |
| Contact heat by the step's first temperatures | Could pass the point where both are level; now implicit in both |
| Contact heat booked with no lumps left | Heat from nothing; now none flows |

**Measured and rejected (by the agent):** the vessel's wall as a heat node between bed and charge (what it stores was in no book); the heap's whole foot as the glowing face (too much for a pot 40 cm off); contact only while the bodies touch (a pot leaning on the slope flickers in and out of touch).
