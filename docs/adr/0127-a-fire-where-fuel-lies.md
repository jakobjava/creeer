# ADR-0127: A fire where fuel lies: loose heaps draw air, catch at one side and spread

- **Status:** Accepted
- **Context:** Played by hand from a cold hearth (`forge_play_tests.rs`), the flint and steel lit the tinder, the tinder warmed the charcoal to 915 K, and there it stayed for good: nothing burnt and nothing cooled. A bed was only a fire while a vessel holding a melt stood beside it on the same solid, it got air only from bellows, and heat from an ember warmed all of it at once. A person lights the charcoal first and thinks of the pot later.
- **Builds on:** ADR-0056 (hot sites), ADR-0065 (hearth parcel, embers), ADR-0123 (sleep).

## Prior work

| Source | What it says | Used here |
|---|---|---|
| Ergun, *Fluid flow through packed columns* (1952) | Pressure loss of a packed bed: `150 mu (1-e)^2 v / (e^3 d^2) + 1.75 rho (1-e) v^2 / (e^3 d)` | The resistance a loose heap puts against its own buoyancy |
| Schotte (1960); Zehner and Schluender (1970) and later packed-bed work (measured 350 to 1300 K) | Radiation carries heat between particles as a conductivity `~ 4 F sigma T^3 d`; it dominates in hot beds of large lumps | Lump-to-lump exchange, which spreads a fire through the heap |
| Charcoal in natural-draught grills (Auburn University thesis on charcoal heat transfer) | Emissivity 0.76 to 0.89; briquette surfaces 615 to 845 K without a blower | The order the bed's temperature must come out at |
| Replica bronze casting (EXARC; *Kuml*) | Bronze needs steady double bellows; "best in a pit about 20 cm wide and 20 cm deep"; the mould must be warm | An unblown, open bed must not melt bronze here either |
| Minecraft, Valheim, Vintage Story | A lit fire is a switch with a timer; Vintage Story's forge has a bed temperature raised by bellows | Rejected: here the fire is the matter burning |

## Decision

1. **A bed alone is a site.** Discovery needs a seated bed of fuel; a vessel with something to melt beside it is optional. A vessel set in, filled or lifted out rebuilds the site around the same burning hearth, bit for bit. A charge nothing can melt or reduce (sand) leaves the bed burning alone. One bed is one site; a bed under a shaft is the shaft's.
2. **A heap of lumps has the shape it has** (`creeer_sim::hearth::Heap`). Bulk matter whose bulk density is below its solid density and which has a grain size is a cone at the angle of repose. Its skin radiates (not the whole hearth's top), its foot conducts into the floor, both following the mass left. A bulk recorded as dense as its solid has no gaps: no air passes, and it behaves as before.
3. **It draws its own air.** Buoyancy of the hot gas over the slant path against Ergun's resistance, slab by slab, so a heap lit at one side draws little. Bellows add to it.
4. **It catches where it is lit.** The heap is a row of slabs one lump thick. Sparks and embers heat the first; radiation between slabs (solved implicitly, stable at any step, conserving every joule) carries the fire on. A heap is awake while its hottest lump is.
5. **Whole pieces melt.** Solid pieces of matter that melts, lying in a vessel on a burning bed, become its charge (`hot_site_charge.rs`), as grains of their own size.

Nothing new is saved: shape, draught and spread follow from the lumps' saved state.

## Consequences and limits

- One dimension: a heap is lit from its first slab wherever the ember touches it, and two fires in one heap are not told apart. Gas is one parcel, so hot gas warms far lumps sooner than it should.
- A vessel anywhere on the hearth floor is heated as if it stood in the bed.
- Save and load resume a heap bit for bit until a lump has burnt to ash; after that it resumes from the bed's mass and mean temperature (the ash is not in the saved hearth state; see `docs/future-improvements.md`).
- Whole pieces hold no temperature: they enter the melt at 293 K.

## Measured and rejected

| Tried | Result | Why not |
|---|---|---|
| Ember heat shared over the whole bed, no site without a vessel (as it was) | 0.5 kg reaches 915 K after 7.5 min and stays there for ever, no mass burnt | Neither burns nor cools |
| Free-convection film on the heap's skin (`Nu = 0.15 Ra^(1/3)`) as the only air (worked by hand) | About 64 L/min | Below what the bed loses at burning heat: it goes out |
| The whole hearth top as radiating area (as it was, worked by hand) | 0.31 m2, about 16 kW at 1000 K for 0.5 kg of charcoal | Twice what the draught can feed; the heap's own skin is 0.14 m2 |
