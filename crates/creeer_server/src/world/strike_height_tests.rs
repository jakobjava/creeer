//! Blows land where they are aimed (the user's play, 2026-12-11: a blow aimed well above a
//! notch widened the notch below instead): wood comes out of the stem at the struck height.

use super::strike_aim_tests::strike_tree_command;
use super::trees_tests::{a_tree, stand, wait};
use super::*;
use creeer_sim::trees::{Standing, Tree};

/// Ada by a standing tree, the steel axe in her hands; the tree, as grown, and its frame's east.
fn ada_by_a_tree() -> (ServerWorld, EntityId, Standing, Tree, DVec3) {
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    super::tools_items_tests::steel_axe(&mut w, ada);
    let (t, tree) = a_tree(&w);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
    (w, ada, t, tree, east)
}

/// The stem's cross-section area (m²) at `z` m up tree `tree`'s stem solid.
fn area_at(w: &ServerWorld, tree: u64, z: f64) -> f64 {
    w.solids.bodies[&w.rooted_of(tree).expect("rooted")]
        .slice_section(DVec3::new(0.0, 0.0, z), DVec3::Z)
        .expect("a section")
        .area
}

/// Blows from where Ada stands at `height` m up the stem, `n` of them.
fn strike_at(w: &mut ServerWorld, ada: EntityId, t: &Standing, tree: &Tree, height: f64, n: u32) {
    for _ in 0..n {
        let strike = strike_tree_command(w, ada, t, tree, height);
        w.apply(&strike, Some(ada)).unwrap();
        wait(w, ada, 120);
    }
}

#[test]
fn a_blow_above_a_notch_cuts_where_it_lands_not_in_the_notch() {
    let (mut w, ada, t, tree, east) = ada_by_a_tree();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    // A notch begun low on the stem, as in the user's picture.
    strike_at(&mut w, ada, &t, &tree, 0.7, 4);
    let (low, high) = (area_at(&w, t.id, 0.7), area_at(&w, t.id, 1.6));
    assert!(w.standing(t.id).is_some(), "it still stands");
    // Then blows 0.9 m higher, at the crosshair.
    strike_at(&mut w, ada, &t, &tree, 1.6, 4);
    let (low_after, high_after) = (area_at(&w, t.id, 0.7), area_at(&w, t.id, 1.6));
    println!(
        "at 0.7 m: {:.0} -> {:.0} cm²; at 1.6 m: {:.0} -> {:.0} cm²",
        low * 1e4,
        low_after * 1e4,
        high * 1e4,
        high_after * 1e4
    );
    assert!(
        high_after < high * 0.99,
        "wood came out where the blows landed: {high} -> {high_after} m²"
    );
    assert!(
        (low_after - low).abs() < 1e-6 * low,
        "the notch below is as it was: {low} -> {low_after} m²"
    );
}

/// Blows aimed a few centimetres apart (as aim wanders) leave no thin slices of wood standing
/// between their grooves (the user's play, 2026-12-11): the strip between two cuts splits off
/// along the grain as a chip, as it does in a real notch.
#[test]
fn blows_a_few_centimetres_apart_leave_no_slices_between_them() {
    let (mut w, ada, t, tree, east) = ada_by_a_tree();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    for height in [0.70, 0.75, 0.65, 0.72, 0.67, 0.70, 0.74, 0.66] {
        strike_at(&mut w, ada, &t, &tree, height, 1);
    }
    assert!(w.standing(t.id).is_some(), "it still stands");
    // The surface's distance from the stem's axis up the stem, on the notch's side:
    // the azimuth from the stem axis toward where Ada stood (her blows' side).
    let (forest, leaned) = {
        let forest = Arc::clone(w.forest().expect("the packs have trees"));
        let species = &forest.species[usize::from(t.species)];
        let leaned =
            creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
        (forest, leaned)
    };
    let _ = &forest;
    let ada_pos = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let local = leaned.conjugate() * (ada_pos - t.base);
    let from_side = (local - tree.centreline_at(0.7)).reject_from(DVec3::Z);
    let azimuth = creeer_math::det::atan2(from_side.y, from_side.x);
    let from = DVec3::new(
        creeer_math::det::cos(azimuth),
        creeer_math::det::sin(azimuth),
        0.0,
    );
    let solid = &w.solids.bodies[&w.rooted_of(t.id).expect("rooted")];
    let out = |z: f64| {
        let origin = DVec3::new(0.0, 0.0, z) + from * (r + 0.3);
        let hit = solid.raycast(origin, -from, 1.0).expect("the stem");
        (r + 0.3) - hit.distance
    };
    let zs: Vec<f64> = (0..=60).map(|k| 0.55 + 0.005 * f64::from(k)).collect();
    let surface: Vec<f64> = zs.iter().map(|&z| out(z)).collect();
    // A slice: wood standing proud by more than 5 mm with deeper cut wood both above and below.
    let mut slices = Vec::new();
    for (k, &d) in surface.iter().enumerate() {
        let below = surface[..k].iter().copied().fold(f64::INFINITY, f64::min);
        let above = surface[k + 1..]
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min);
        if below.max(above) < d - 0.005 {
            slices.push((zs[k], d - below.max(above)));
        }
    }
    let uncut = surface[0].min(surface[surface.len() - 1]);
    let deepest = uncut - surface.iter().copied().fold(f64::INFINITY, f64::min);
    println!(
        "notch {:.0} mm deep; slices (height m, proud mm): {:?}",
        deepest * 1e3,
        slices
            .iter()
            .map(|(z, p)| (format!("{z:.3}"), format!("{:.1}", p * 1e3)))
            .collect::<Vec<_>>()
    );
    assert!(deepest > 0.02, "a notch was cut");
    assert!(slices.is_empty(), "wood left standing between the grooves");
}
