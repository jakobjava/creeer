//! What is molten runs out of what is tipped: into what is under it or beside it, none of it and
//! none of its heat lost.

use super::super::pour_spill::Spill;
use super::super::tests::world;
use super::super::trees_tests::{put, wait};
use super::*;
use creeer_math::glam::DQuat;
use creeer_sim::items::{Form, Piece};

/// So much bronze at `kelvin`.
fn bronze(w: &ServerWorld, kg: f64, kelvin: f64) -> Bulk {
    let d = w.items.densities.as_ref().expect("data");
    let of = |m: &str, share: f64| (m.to_owned(), share * kg);
    LiquidPool::from_element_masses(
        &[of("copper_c11000", 0.9), of("tin_white", 0.1)],
        kelvin,
        d.materials(),
    )
    .expect("bronze")
    .into_bulk()
}

/// A clay vessel, 8 mm in the wall, at a place and so turned, with `melt` in it.
fn hollow(
    w: &mut ServerWorld,
    size: DVec3,
    (at, turn): (DVec3, DQuat),
    melt: Option<Bulk>,
) -> EntityId {
    let d = w.items.densities.clone().expect("data");
    let rho = d.of("fired_clay").expect("clay");
    let mut piece = Piece::solid("fired_clay", rho, Form::Block { size });
    piece.wall = 0.008;
    let item = Item::Piece(piece, melt.map(Item::Bulk).into_iter().collect());
    let mut body = super::super::item_bodies::body_of(&item, at, Some(&d));
    body.structure.orientation[0] = turn;
    body.solver.reset_history(&body.structure);
    let id = w.add_unlifted(body);
    w.items.bodies.insert(id, item);
    id
}

fn clamped(w: &mut ServerWorld, id: EntityId) {
    let i = w.index(id).expect("a body");
    let clamp = creeer_physics::structure::Support::Clamped;
    w.world.bodies[i].structure.set_support(0, clamp);
}

/// How much melt is in vessel `id` (kg), and its heat (J).
fn inside_of(w: &ServerWorld, id: EntityId) -> (f64, f64) {
    let table = w.items.densities.as_ref().expect("data").materials();
    let Item::Piece(_, inside) = &w.items.bodies[&id] else {
        panic!("a vessel");
    };
    let of = |i: &Item| match i {
        Item::Bulk(b) => {
            let heat = LiquidPool::from_bulk(b.clone()).enthalpy_j(table);
            (b.mass, heat.expect("a curve"))
        }
        _ => (0.0, 0.0),
    };
    (inside.iter().map(of)).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1))
}

const POT: DVec3 = DVec3::splat(0.09);
const BAR: DVec3 = DVec3::new(0.30, 0.08, 0.08);

/// A level spot before a player, and east there.
fn spot(w: &mut ServerWorld) -> (DVec3, DVec3, DVec3) {
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(w, ada, feet);
    wait(w, ada, 10);
    let at = w.ground_under(feet + east * 0.8);
    (at, up, east)
}

/// Melt in all vessels, what lies set, and what still runs (kg).
fn all_of_it(w: &ServerWorld, vessels: &[EntityId], before: &[EntityId]) -> f64 {
    let set = (w.solids.bodies.iter()).filter(|(id, _)| !before.contains(id));
    vessels.iter().map(|v| inside_of(w, *v).0).sum::<f64>()
        + set.map(|(_, s)| s.mass()).sum::<f64>()
        + (w.items.laid.values())
            .map(|(i, _, _)| if let Item::Bulk(b) = i { b.mass } else { 0.0 })
            .sum::<f64>()
        + w.spilling.iter().map(Spill::mass).sum::<f64>()
}

/// A pot clamped `tilt` (rad) over toward `east`, 25 cm up, its lowest corner over `at`.
fn tilted(
    w: &mut ServerWorld,
    (at, up, east): (DVec3, DVec3, DVec3),
    tilt: f64,
    melt: Bulk,
) -> EntityId {
    let half = POT * 0.5;
    let corners: Vec<DVec3> = (box_corners(DVec3::ZERO, DQuat::IDENTITY, half)).to_vec();
    let upright = super::super::upright(at);
    let (middle, turn) =
        crate::client::tipped(&corners, upright, (at + up * 0.09, up), east, tilt).expect("a pot");
    let pot = hollow(w, POT, (middle, turn), Some(melt));
    clamped(w, pot);
    pot
}

/// One tick, the pot tipped by `tilt` at that; whether anything ran.
fn tip(
    w: &mut ServerWorld,
    pot: EntityId,
    (at, up, east): (DVec3, DVec3, DVec3),
    tilt: f64,
) -> bool {
    let corners = box_corners(DVec3::ZERO, DQuat::IDENTITY, POT * 0.5);
    let upright = crate::things::upright(at);
    let to = crate::client::tipped(&corners, upright, (at + up * 0.09, up), east, tilt);
    let (middle, turn) = to.expect("a pot");
    let i = w.index(pot).expect("a body");
    let s = &mut w.world.bodies[i].structure;
    (s.position[0], s.orientation[0]) = (middle, turn);
    w.pours_step();
    w.tick += 1;
    !w.streams().is_empty()
}

/// Tipped over a mould the bronze runs into it, all of it and all its heat, and sets there.
#[test]
fn bronze_tipped_over_a_mould_runs_into_it_and_sets() {
    let mut w = world();
    let (at, up, east) = spot(&mut w);
    let north = up.cross(east);
    let turn = super::super::upright(at);
    let turn = DQuat::from_rotation_arc((turn * DVec3::X).normalize(), north) * turn;
    let mould = hollow(&mut w, BAR, (at + up * 0.045, turn), None);
    clamped(&mut w, mould);
    let before: Vec<EntityId> = w.solids.bodies.keys().copied().collect();
    let pot = {
        let melt = bronze(&w, 0.5, 1400.0);
        tilted(&mut w, (at, up, east), 0.0, melt)
    };
    let heat = inside_of(&w, pot).1;
    let ran = (0..260).filter(|k| tip(&mut w, pot, (at, up, east), f64::from(*k) * 0.01));
    let longest = ran.count();
    let ((left, h_left), (in_it, h_in)) = (inside_of(&w, pot), inside_of(&w, mould));
    println!("{in_it:.4} kg in the mould, {left:.4} left, in {longest} ticks");
    assert!((left + in_it - 0.5).abs() < 1e-9 && in_it > 0.48);
    assert!(
        (h_left + h_in - heat).abs() < 1e-6 * heat,
        "{h_in} + {h_left} of {heat} J"
    );
    assert!(
        (60..240).contains(&longest),
        "it takes its time: {longest} ticks"
    );
    assert!(w.casting_member(mould));
    let set = (0..6000).find(|_| {
        w.hot_casts_step(0.1);
        w.tick += 6;
        w.solids.bodies.keys().any(|id| !before.contains(id))
    });
    assert!(set.is_some(), "it sets");
    let bar = w.solids.bodies.iter().find(|(id, _)| !before.contains(id));
    let bar = bar.expect("a bar").1;
    assert!((bar.mass() - in_it).abs() < 1e-6, "{} kg", bar.mass());
}

/// Upright, or set in the pot, nothing runs; with little in it, not before it is far over.
#[test]
fn nothing_runs_out_of_an_upright_pot_or_of_a_cold_one() {
    for (tilt, kelvin, runs) in [
        (0.0, 1400.0, false),
        (0.7, 1400.0, false),
        (2.0, 293.15, false),
        (2.0, 1400.0, true),
    ] {
        let mut w = world();
        let spot = spot(&mut w);
        let melt = bronze(&w, 0.4, kelvin);
        tilted(&mut w, spot, tilt, melt);
        w.pours_step();
        assert_eq!(!w.streams().is_empty(), runs, "{tilt} rad, {kelvin} K");
    }
}

/// Beside every mould it runs out on the ground, one round puddle, and is set metal there: as
/// much as ran out, and the heat it gave up is booked.
#[test]
fn what_misses_sets_as_one_puddle_where_it_landed() {
    let mut w = world();
    let spot = spot(&mut w);
    let before: Vec<EntityId> = w.solids.bodies.keys().copied().collect();
    let melt = bronze(&w, 0.5, 1400.0);
    let pot = tilted(&mut w, spot, 0.0, melt.clone());
    let dropped = w.heat_live.friction.dropped_j;
    for k in 0..300 {
        tip(&mut w, pot, spot, f64::from(k.min(240)) * 0.01);
        let now = all_of_it(&w, &[pot], &before);
        assert!((now - 0.5).abs() < 1e-6, "{now} kg");
    }
    let set: Vec<_> = (w.solids.bodies.iter())
        .filter(|(id, _)| !before.contains(id))
        .map(|(id, s)| (*id, s.mass()))
        .collect();
    assert_eq!(set.len(), 1, "{set:?}");
    let (id, kg) = set[0];
    assert!(kg > 0.48, "{kg} kg");
    let lies = w.pose(id).expect("it lies there").0;
    let beside = (lies - spot.0).reject_from(spot.1).length();
    assert!(beside < 0.06, "{beside} m from where it was aimed");
    // From 1400 K to where it is solid, on bronze's own curve.
    let d = w.items.densities.clone().expect("data");
    let pool = LiquidPool::from_bulk(Bulk { mass: kg, ..melt });
    let curve = creeer_sim::items::casting::alloy_curve(&pool, d.materials(), d.alloys());
    let solidus = curve.expect("a curve").melting().expect("it melts").0;
    let mut cold = pool.clone();
    cold.set_temperature_k(d.materials(), solidus)
        .expect("a curve");
    let gave = pool.enthalpy_j(d.materials()).unwrap() - cold.enthalpy_j(d.materials()).unwrap();
    let booked = w.heat_live.friction.dropped_j - dropped;
    assert!((booked - gave).abs() < 1e-3 * gave, "{booked} of {gave} J");
}

/// A mould that is full takes no more: the rest runs over, and all of it is still there.
#[test]
fn a_full_mould_runs_over() {
    let mut w = world();
    let (at, up, east) = spot(&mut w);
    let small = hollow(
        &mut w,
        DVec3::new(0.09, 0.03, 0.09),
        (at + up * 0.02, super::super::upright(at)),
        None,
    );
    clamped(&mut w, small);
    let before: Vec<EntityId> = w.solids.bodies.keys().copied().collect();
    let pot = {
        let melt = bronze(&w, 1.2, 1400.0);
        tilted(&mut w, (at, up, east), 0.0, melt)
    };
    for k in 0..300 {
        tip(&mut w, pot, (at, up, east), f64::from(k.min(240)) * 0.01);
    }
    let (kg, _) = inside_of(&w, small);
    let brim = 0.074 * 0.074 * 0.014 * 8_800.0;
    assert!((0.9..1.05).contains(&(kg / brim)), "{kg} kg of {brim}");
    let all = all_of_it(&w, &[pot, small], &before);
    assert!((all - 1.2).abs() < 1e-6, "{all} kg");
}

/// Let go of on its side, a pot runs out by itself: nobody pours.
#[test]
fn a_pot_that_falls_over_runs_out() {
    let mut w = world();
    let (at, up, east) = spot(&mut w);
    let before: Vec<EntityId> = w.solids.bodies.keys().copied().collect();
    let turn = DQuat::from_axis_angle(up.cross(east), 1.45) * super::super::upright(at);
    let melt = bronze(&w, 1.5, 1450.0);
    let pot = hollow(&mut w, POT, (at + up * 0.06, turn), Some(melt));
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 180);
    let left = inside_of(&w, pot).0;
    assert!(left < 0.9, "{left} kg stay in it");
    let all = all_of_it(&w, &[pot], &before);
    assert!((all - 1.5).abs() < 1e-6, "{all} kg");
}
