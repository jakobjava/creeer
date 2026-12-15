//! G3.2 step 2 (research section 8, step-0/1 review minor): a flake
//! severed from a hot solid carries the solid's heat state, and the
//! mass/enthalpy ledger closes. Beside `contact_work_tests` in its own
//! file (that one is at the 400-line limit).

use super::trees_tests::{put, wait};
use super::*;

#[test]
fn a_flake_severed_from_a_hot_solid_carries_its_heat() {
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);

    // A chert lump (grainless, chips under a hard hammerstone head, the
    // sizing of `solid::work`) holding a hot, wet, part-charred state.
    let hot = creeer_sim::heat_state::SolidHeat {
        surface_k: 900.0,
        core_k: 600.0,
        moisture_dry: 0.2,
        charred: 0.1,
    };
    let mut solid = creeer_sim::solid::SolidBody::from_base(
        creeer_sim::solid::SolidBase::Lump {
            half: DVec3::splat(0.10),
            surface: creeer_sim::solid::FaceSurface::Natural,
        },
        "chert",
        2600.0,
        None,
    );
    solid.heat = hot;
    let mass_before = solid.mass();
    let at = feet + east * 0.5 + up * 0.2;
    let body = super::solids::body_for_solid(
        &solid,
        at,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
    .expect("body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);

    // A basalt hammerstone head (hardness far over the chip gate),
    // 20 J as in the sim sizing tests where chert chips at this blow.
    let hammer = super::locked_head::LockedHead {
        entity: None,
        profile: creeer_sim::items::ContactProfile::Blunt { tip_radius: 0.01 },
        hardness_pa: 7.0e9,
        material: "basalt".into(),
        edge_axis_piece: DVec3::ZERO,
        mark_style: None,
    };
    let removed = w.work_entity(Some(ada), id, (at + up * 0.4, -up), (20.0, 0.0, &hammer));
    assert!(
        removed.is_some_and(|d| d.removed_m3 > 0.0),
        "the hammerstone must chip the chert, got {removed:?} (notes: {:?})",
        w.take_notes()
    );

    let parent = w
        .solids
        .bodies
        .get(&id)
        .expect("the struck core kept")
        .clone();
    let flake_id = *w
        .solids
        .bodies
        .keys()
        .find(|k| **k != id)
        .expect("a flake solid was severed beside the core");
    let flake = w.solids.bodies[&flake_id].clone();

    // Intensive state inherited whole: temperatures and fractions equal,
    // which is what scales the carried enthalpy by the mass share.
    assert_eq!(flake.heat, hot, "the flake carries the parent's heat state");
    assert_eq!(parent.heat, hot, "what remains keeps its heat state");

    // Mass and enthalpy ledgers: parent + flake = the lump before, with
    // enthalpy booked on one reference row (granite's varying cp makes
    // the weighting honest; the equality itself is material-free because
    // both sides book the same intensive state).
    let reference = creeer_materials::MaterialTable::reference()
        .get("granite")
        .expect("granite row")
        .clone();
    let mass_after = parent.mass() + flake.mass();
    let mass_rel = (mass_after - mass_before).abs() / mass_before;
    assert!(
        mass_rel <= 1e-9,
        "mass ledger: {mass_before} -> {mass_after} (rel {mass_rel:e})"
    );
    let before = creeer_sim::heat_state::enthalpy_joules(&reference, mass_before, &hot);
    let after = creeer_sim::heat_state::enthalpy_joules(&reference, parent.mass(), &parent.heat)
        + creeer_sim::heat_state::enthalpy_joules(&reference, flake.mass(), &flake.heat);
    let rel = (after - before).abs() / before.abs().max(1.0);
    println!(
        "flake ledger: mass {mass_before:.6} kg -> parent {:.6} + flake {:.6} \
         (rel {mass_rel:e}); enthalpy rel {rel:e}, flake heat {:?}",
        parent.mass(),
        flake.mass(),
        flake.heat
    );
    assert!(
        rel <= 1e-9,
        "enthalpy ledger: {before} -> {after} (rel {rel:e}); \
         flake {} kg at {:?}, parent {} kg",
        flake.mass(),
        flake.heat,
        parent.mass()
    );
}
