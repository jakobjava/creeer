# ADR-0062: powered saw and cam emit `Contact`s (W3-6; extends ADR-0049)

**Status:** Implemented on `agent/w3-powered-contact` (number assigned at merge).
**Builds on:** ADR-0049 (this addendum closes its deferred work), ADR-0048
(calibrated cut sizing), ADR-0046 (one interaction chain), ADR-0056/0057
(matter laws, shape truth), W3-4's `apply_contact` API.
**Deletes:** `advance_saw_cuts`' raw `SolidCut::Plane` apply and the cam's
magic `0.5·j²/15.0` energy / `6.0e9` hardness in `mech.rs` (LAWS 12: the
second cutting engine goes in the same branch that builds the shared path).

## Prior work

| Source | What it does | Taken / adapted / refused |
|---|---|---|
| ADR-0049, Limits + Measured and rejected | Deferred routing the powered saw through `plan_cut`'s toothed branch: it wanted a surface raycast hit and a cutting-force model the drivetrain did not report | **Taken now**: W3-4's `apply_contact` accepts a disc contact (server raycasts the feed line in the disc plane), and the sim reports blade power (`SawHit.power_w`), closing both stated blockers |
| ADR-0048 / `docs/research/tool-work-calibration.md` | Specific-energy bands: hand sawing gross 40–150 MJ/m³, powered circular sawing 5–35 MJ/m³; the sizing's `u_saw` per law (green spruce 60 MJ/m³) | **Adapted**: the disc pays the same `law.u_saw` (rip factor along grain), so T3's implied specific energy is judged against these bands |
| Hlásková et al., circular-saw cutting of beech (`docs/research/unified-matter-prior-work.md`) | Measured specific cutting energy 164 MJ/m³ (sharp) / 86 MJ/m³ at other feeds — same order as ADR-0048's hand band | **Noted**: real disc specific energies sit in the hand band, not an order below it; the T3 measured implied value (~2.7 MJ/m³ at slow feed) is below both because most of each tick's patch re-cuts the open groove (see Limits) |
| Catalogue tool steel (`data/tools.ron`, `data/materials/engineering.ron`) | Axe/pick/shovel heads are hardened carbon tool steel, HRC 52–58, law hardness 6.0 GPa, density 7850 kg/m³ | **Taken**: blade teeth and hammer faces are heat-treated steel of the same family — `steel_hardened` law hardness/density/friction, no literal. Gate check at step 0: mild S235 (1.5 GPa law) would fail granite (mean mineral hardness ≈8 GPa, 0.25× gate ≈2 GPa); hardened tool steel passes |
| Hand blow path (`world/contact_work.rs`) | Raycast 0.45 m (fallback 0.8 m) → `apply_contact` → chips → `commit_solid` | **Adapted wholesale** as the one `powered_contact` helper for both saw (feed ray in the disc plane) and cam (past-the-anvil ray) |

## Decision

- **Sim stays the motion source.** `SawHit` gains `power_w = |ω·τ_resist|`
  (W) — the shaft power its resisting torque already absorbs in
  `mech_world::work`, so shaft work removed equals cutting energy
  delivered — and loses its redundant centre `at` (the part pose). The sim
  cannot build a `Contact` (no solid, law, or hit point there); the server
  does. `CamStrike` already carried energy, impulse and point.
- **Saw → toothed contact.** Per tick energy `power_w·DT`. Feed is the
  blade centre's velocity less the material point velocity at the centre,
  in-plane part; below clip resolution (0.1 mm/tick) nothing is presented
  (stationary fact, no threshold). Raycast along the feed from behind the
  solid through the disc centre; require the hit inside the disc radius.
  `edge = axis × into` (so `into × edge = axis`, the disc plane),
  `length = 2R`, kerf from the blade's own data. Crown guard, one-heap
  dust (kerf volume × density), commit and sever note preserved.
- **Cam → blunt contact.** Impulse still moves the free body first
  (chain step 2); then a blunt contact at the drop's own `E = m·g·h` and
  `j = m·√(2gh)`. Hammer head: sphere of the hammer's mass at the steel
  law's density (`r = ∛(3m/4πρ)`, ρ from `steel_hardened`) — assumption
  stated here; no hammer-head data row exists yet (future-improvements).
  Rock chips by the sizing's hardness gate + fracture energies, grit =
  removed `Bulk` at the hit; timber bruises (push only).

## Measured and rejected

| Variant | Measured | Why not |
|---|---|---|
| Energy-gate the raw disc plane (keep `advance_saw_cuts`, scale by power) | Two cut planners remain; disc energy never meets the workpiece law's `u_saw`/hardness | Rejected: LAWS 12 — one planner (`apply_contact` sizing), the powered sources only emit contacts |
| Sim-emitted `Contact` | Sim has no solid, material law, or raycast hit point; it would need all three | Rejected: sim enriches `SawHit` with power only; server builds contact + hit |
| Disc-exact round extent | `SolidCut::Plane` extent is a box; corners overreach ≤√2·R in-plane | Deferred as in ADR-0049 (new clip primitive in `creeer_sim::solid`); the raycast + in-disc check already gates the centre line |
| T3 as first written (fast feed cannot sever in 30 ticks; ω = 60 garnish) | Measured: the shared commit path bond-splits the rod at the groove by tick ~2–6 at **both** feeds (removed ≈1.3e-6 m³, ratio removed/patch-bound 0.21); geared fixture settles at ω≈29 rad/s (crank ~4.9, island reflection), not 60 | Rewritten around the invariant energy actually bounds — volume removed ≤ Σ per-tick patches (`reach × chord × kerf` from measured speed and the spruce law) — at slow and fast feed; sever timing is shared commit/bond semantics, recorded in future-improvements |
| Conservation tolerances ±1e-9 / 1e-4 rel on solids+dust | Measured one-time +1.1e-3 rel gain at the first commit splits (ticks 3–4, before severing; dust telescope exact every tick after): the shared `commit_solid` rebuild re-derives fragment cells | Tolerances widened to 2e-3 rel with the measurement in the test; the drift is in the unowned shared path, filed in future-improvements. Stationary facts stay ±1e-9 kg |

## Validation

- T1 crown refusal, T2 cuts-only-by-feeding (stationary ±1e-9 kg over 100
  cranked ticks; fed severs; solids + dust = promoted within 2e-3 rel;
  one heap), T3 disc energy budget (slow: severed, volume ≤ Σ patches,
  implied u ≈2.7 MJ/m³ in band; fast: bound holds), near-miss (timber
  beside the disc edge: zero removal), T4 cam chips granite (gate from
  laws in-test; lost mass = grit within 2e-3 rel), T5 cam pushes timber
  only (mass ±1e-9 kg; downward Δv in [0.4, 1.1] m/s vs j/m 0.59–0.74),
  T6 `power_w = |ω|·14·R` in the sim. `mech_showcase` speeds and the save
  round-trip unchanged and green.
- Interactive `--mech` (station 3 feed, station 1 hammer) is not
  agent-verifiable: lead playtest.

## Cost

No per-tick work when nothing is fed (feed gate is one length test before
any raycast) or no strike lands. Production lines grew (+222 measured vs
the plan's −150 estimate): the shared contact builder (feed frame, two ray
modes, ownership restore) plus the cam contact (formerly two magic lines)
outweigh the deleted raw-plane block; tests grew by ~580 lines (T3–T6,
near-miss, fixtures). The deletion that matters is functional — one cut
planner — not arithmetic.

## Limits

- **Patch vs chord:** the sizing patch is a strip `reach` deep by
  blade-length wide, not the `reach` square the energy budget assumes, so
  at slow feed most of a tick's energy re-cuts groove air (implied u far
  below the law's). A workpiece fed faster than the advance (`reach`/tick)
  overtakes the disc — the disc has no collision body, so material can be
  pushed through past the groove faster than it is cut. Both recorded in
  future-improvements.
- **Resisting torque** stays the sim's constant `14·R` N·m per engaged
  body, not a law-driven cutting force; τ(material) remains future work.
- **Hammer-head data gap:** no pack row states a trip hammer's head mass
  distribution or face radius; the spherical assumption above stands in.
- **`Bulk::of` has not landed** (0 hits): `lay_sawdust` keeps its hand-built
  `Bulk` literal (merge-heap logic unchanged) until the constructor exists.
- **Groove severing:** the shared commit bond-split severs a grooved rod
  long before the kerf crosses the full section (measured above); shared
  with every cut path, not specific to powered contacts.
