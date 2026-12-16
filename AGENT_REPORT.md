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
