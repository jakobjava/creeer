# Agent report: research task 6, friction work to SolidHeat

Status: VERIFIED NOT PRESENT. Design written. Code not started (context budget).

## Verification (branch g3, head d3f9fafd)
- `crates/creeer_physics/src/world/tgs/contact/friction.rs:12` `solve_friction` applies the Coulomb
  impulse (`imp`, line ~97) and books no energy. Nothing is returned to the caller.
- `crates/creeer_physics/src/world/tgs/mod.rs:214` calls it inside the velocity loop; no energy accumulator.
- Solid heat writes are only in `creeer_sim/src/enclosure/{state,wall}.rs`,
  `creeer_server/src/world/heat_live_enclosure.rs:97` (from enclosure lumps), `building_cut.rs`,
  and `solids.rs:362` (born state). None takes contact work.
- `creeer_sim/src/solid/work.rs` `WorkOutcome` has `removed_m3`, `wear_m3`; no heat output.
- Strike work in `creeer_server/src/world/contact_work.rs` never books heat.

## Design (to implement)
1. Physics: in `solve_friction`, per contact accumulate dissipated work
   `q += -(imp . vrel)` clamped at 0 (vrel = relative velocity before the impulse, impulse
   on the bodies at the arms). Summed over iterations and substeps, this is the friction work
   of the tick. Store as `TgsContact.heat_j`; the world exposes per-pair totals after the step.
   Zero when `jn <= 0` or the slip is zero, so resting contacts book nothing (no extra cost).
2. Split: fraction to each body by thermal effusivity e = sqrt(k * rho * c) from the material
   row (`Material` conductivity, density, specific heat), a = e_a/(e_a+e_b). Documented source:
   effusivity is the standard contact-temperature split (Carslaw & Jaeger). Data only, no constants.
3. Booking: server maps the body pair to EntityId to SolidBody, then adds `q_a` and `q_b` to the
   surface shell via `enthalpy_joules` / `SolidHeat` (surface_k rises by q/(m_shell*cp)).
   Reuse the `heat_state` API; no second heat system. Conduction inward stays with `Lump::step`.
4. Budget: per-contact f64 add in the existing loop; test worst tick <= 5 ms with the
   tick_budget pattern.
5. Tests: block dragged across board (sum of booked heat matches mu*N*slip within float tolerance,
   both bodies heat); resting block gains nothing; heat stays on the surface node, then conducts.
6. No save or protocol change (SolidHeat already saved). Amends ADR-0065 as an addendum.

## Left to do
- Implement steps 1 to 5, add the ADR-0065 addendum, run `cargo xtask fast` (log to target/agent-tmp).
- The unresolved doubt: conduction inward only runs when a Lump is stepped, and solids outside
  enclosures are not stepped each tick. The surface-node-first rule may need a per-solid lump step.

## Status 2026-12-16 (partial implementation)
Done (physics side, heat-agnostic):
- `TgsContact.friction_work_j`: per-contact dissipated work `max(0, -imp·vrel)` in `solve_friction`,
  plus the warm-start friction work in `apply_warm_start` (the warm start delivers most of a steady
  slide; without it the books were 0.03 J against 1836 J lost). Counted only while tangential slip
  exceeds `SLIP_HEAT_MIN` = 0.02 m/s (the solver's own kinetic-slip threshold), so creep at rest books nothing.
- `Contacts.friction_j` filled per step in `tgs::step`; `World` appends it in `step_found` and exposes
  `World::drain_friction_heat()` (buffer reused, drained by the server each world step).
- Tests `world/friction_heat_tests.rs`: a block sliding on a 40 degree plane books the energy it loses
  (within 5%, measured ~1836 J); a block at rest on 20 degrees books nothing after the landing transient.

Not done (next steps):
- Server booking into SolidHeat surface nodes (split by effusivity, sqrt(k rho c)); no code yet.
- Active-heat list and per-solid lump stepping (conduction inward), tolerance in the heat data file.
- Perf test `tick_budget` with 200 resting solids + one sliding pair; ADR-0065 addendum.
- Bit-identical proof: the accumulated values are never written back into body state, so outcomes are
  unchanged by construction; existing physics tests in the gate are the check.
- Doubt: friction work inside the deformable/impact `substep` path in `stepping.rs` is not booked.

## Status 2026-12-16 (step 2 done: server booking)
Done:
- `creeer_sim/src/heat_state/contact.rs`: `effusivity` (sqrt(k rho c) from the material's
  conductivity, density and specific-heat curves at the surface temperature), `contact_share`
  (e_a/(e_a+e_b), Carslaw and Jaeger contact-temperature split), `book_surface_joules` (adds joules
  to the surface shell's enthalpy; one-node solids take them in the whole mass).
- `creeer_server/src/world/friction_heat.rs`: `step` drains `World::drain_friction_heat()` after
  `world.step()` and books each pair's work into the two solids by effusivity. A pair with a body
  that is not a solid with a material row (terrain, ground, avatars) drops its whole share into
  `FrictionHeat::dropped_j`, counted, no crash. Tally: `drained_j`, `booked_j`, `dropped_j`.
- Tests `world/friction_heat_tests.rs`: a granite block sliding on a granite board (2 m/s) closes
  booked + dropped = drained to 1e-9 and both surfaces warm; a block that lands and rests books
  nothing (temperatures and drained work frozen over 300 rest ticks).

Doubts (step 2):
- The board rests on the ground, so the ground's share of that contact is dropped (about 66 J of
  the sliding run). Terrain has no SolidHeat; a real split needs the ground's effusivity.
- A 2 mm drop onto the board books a small landing slip: the block ends about 0.0002 K above
  ambient, so "exactly ambient" is only true after landing (test reflects this).
- Blocks of chert were not in the density table (test uses granite for both).

Left (step 3): inward conduction and the active list (Lump stepping for solids outside enclosures),
the tick_budget perf test (200 resting solids + one sliding pair), ADR-0065 addendum.

## Status 2026-12-16 (forge test: non-finite friction work, root-cause probe)
Test: `a_saved_forge_resumes_bit_exact_and_reforms_its_chamber` fails at `heat_live_tests3.rs:169`
(`Save::from_bytes(...).expect("reads")`): the save breaks after friction heat is booked.

Probe findings (temporary eprintln, reverted; no fix committed):
- First non-finite `q = -imp.dot(vrel)` in `solve_friction` (contact/friction.rs:58) is a PRODUCT overflow:
  imp and vrel are both ~1e198 to 1e199 (jn ~1e200). Body pair e.g. a=6 (inv_mass 0, static) b=4
  (inv_mass 0.152). The accounting itself never writes back, so the runaway is in the solver state.
- Runaway is upstream of accounting. Probe on `apply_impulse` (track_caller): body 4 already has
  |ang| 166 rad/s and |vel| 10 m/s before the first contact warm-start impulse that crosses 20 m/s
  (tgs/contact.rs:260, warm start). Earlier: no probe reached it; the spin is built before that point.
- Accounting (`friction_work_j`, warm start and solve) adds no writes to bodies, so the runaway is not
  caused by step 1/2 accounting. It is a pre-existing solver instability in this scenario that the
  booking exposes: any finite-precision q of ~1e396 overflows to inf and reaches SolidHeat.
- NOT verified: whether the forge test passed before 960daf23 (the same divergence would then have
  been invisible without booking). Inferred from the code, not measured.

Not done: no fix. A `if !finite {0}` guard would hide the solver runaway (forbidden). Next step: find
what gives body 4 its spin (the 166 rad/s before the first 20 m/s impulse), probably a hinge/joint or
an arm lever inconsistency in the forge contacts; then a debug_assert!(q.is_finite()) at the accumulation.

## Status 2026-12-16 (forge non-finite friction work: root cause and fix)
Cause: not a solver runaway in the committed state. A wedged pump board (overlaps 5 mm / 10.7 mm
against two static bodies) builds contact preloads of 1e4 N s; warm start gives 1e3 to 2.5e4 rad/s;
`tgs/joints.rs` centripetal term (quadratic in omega) then diverges to inf within 8 sweeps. `World::step_turned`
(`turn.rs`) redoes that step from saved state, which is why the test passed; the discarded trial's
friction work stayed in `friction_heat` (q = 1e279) and reached SolidHeat and the save.
Fix: omega capped at 1/h in the centripetal term; `turn.rs` drops a redone group's trial friction work;
`debug_assert!(q.is_finite())` at both accumulations. Peak sweep velocity over the test: 3.3e2 (was inf).
Reservoir forge test identical (46.184 mol, 278 L/min mean, 1113 C). Hinge plank tests on
branch af28ca (10 hinge tests) pass with and without the fix at its HEAD 54f2eb73: no shatter seen.
Gate: `cargo xtask fast` stops at 2 creeer_sim rocklaw tests (missing `bite_across` in RockLawDef
test fixture RON, seam from T03, unrelated). creeer_physics 271 and creeer_server 413 lib tests pass
(release); tick_budget alone passes (8 and 1).
