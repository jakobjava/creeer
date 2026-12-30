//! The miss-spill test split from `pour_cmd_tests.rs` for the line limit.

use super::*;
use super::super::super::item_bodies::body_of;
use super::super::super::tests::world;
use super::super::super::trees_tests::{put, wait};
use super::super::super::tools_items_tests3::steer_held_turn;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Command;
use creeer_sim::items::kit::Densities;
use creeer_sim::items::pool::LiquidPool;
use creeer_sim::items::{Bulk, Form, Item, Piece};

#[test]
fn a_miss_spills_onto_the_floor_as_solid_metal() {
    let mut w = world();
    let densities = w.items.densities.clone().expect("densities loaded");
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let charge_kg = 0.50;
    let charge = bronze_bulk(charge_kg, 1400.0, &densities);
    let mould = spawn_hollow(
        &mut w,
        "fired_clay",
        DVec3::new(0.1, 0.05, 0.1),
        0.008,
        feet + east * 0.65 + up * 0.03,
        None,
    );
    let mouldpos = w.world.bodies[w.index(mould).unwrap()].structure.position[0];
    let crucible = spawn_hollow(
        &mut w,
        "fired_clay",
        DVec3::splat(0.09),
        0.008,
        mouldpos + east * 0.005 + up * 0.4,
        Some(charge.clone()),
    );
    hold(&mut w, ada, crucible);
    let idx = w.index(crucible).expect("body");
    let upright0 = w.world.bodies[idx].structure.orientation[0];
    let open0 = upright0 * DVec3::Y;
    let dir = east.normalize();
    let arc = DQuat::from_rotation_arc(open0, dir);
    let tilt_turn = arc * upright0;
    steer_held_turn(&mut w, ada, tilt_turn, 10);
    let dropped_before = w.heat_live.friction.dropped_j;
    let solids_before: Vec<EntityId> = w.solids.bodies.keys().copied().collect();
    let err = w.apply(&Command::Pour { target: mould }, Some(ada));
    assert!(err.is_ok(), "miss pours onto the floor: {err:?}");
    let spilled_ids: Vec<EntityId> = w
        .solids
        .bodies
        .keys()
        .copied()
        .filter(|id| !solids_before.contains(id))
        .collect();
    assert!(!spilled_ids.is_empty(), "the miss stayed as solid metal");
    let spill_mass: f64 = spilled_ids
        .iter()
        .map(|id| w.solids.bodies[id].mass())
        .sum();
    assert!(spill_mass > 0.0, "spilled metal has mass");
    assert!(
        ((contained_mass(&w, crucible) + spill_mass) - charge_kg).abs() < 1e-9,
        "spill mass conserved"
    );
    assert!(
        w.heat_live.friction.dropped_j > dropped_before,
        "the spill lost its heat where it landed"
    );
}
