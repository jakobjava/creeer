//! Fix-round-1 tests (REVIEW blockers B1/B2 at `16157801`): the
//! reduction pack table builds at world construction (never parsed in
//! the step path, failure cached forever), and the stale compare
//! covers every field the whole-bulk writeback copies — at
//! `ServerWorld` tick level with a real ore charge (none existed).
//! Each test fails on the pre-fix HEAD for its stated reason: B1
//! (table absent before the first step; failure re-parsed per step),
//! B2 (composition-only change reverted by writeback; unbuildable
//! replacement overwritten by the old site).

use super::tests::{crucible, densities, stage};
use super::*;
use creeer_sim::items::{Bulk, Item};

fn bed_bulk() -> Bulk {
    let d = densities();
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let mut bed = Bulk::of(charcoal, 0.2, 950.0);
    bed.grain = 0.03;
    bed
}

/// An ore charge bulk (species-named): malachite + charge carbon.
fn ore_bulk() -> Bulk {
    Bulk {
        mass: 0.75,
        composition: vec![
            ("Cu2CO3(OH)2(cr)".to_string(), 2.0 / 3.0),
            ("C(gr)".to_string(), 1.0 / 3.0),
        ],
        temperature: 293.15,
        specific_heat: 900.0,
        grain: 0.01,
        bulk_density: 2500.0,
        phase_fraction_solid: 1.0,
    }
}

fn charge_of(w: &ServerWorld, crucible_id: EntityId) -> Bulk {
    match &w.items.bodies[&crucible_id] {
        Item::Piece(_, inside) => match &inside[0] {
            Item::Bulk(b) => b.clone(),
            other => panic!("charge bulk expected, got {other:?}"),
        },
        other => panic!("crucible piece expected, got {other:?}"),
    }
}

fn set_charge(w: &mut ServerWorld, crucible_id: EntityId, bulk: Bulk) {
    if let Some(Item::Piece(_, inside)) = w.items.bodies.get_mut(&crucible_id) {
        inside[0] = Item::Bulk(bulk);
    }
}

fn has_species(bulk: &Bulk, name: &str) -> bool {
    bulk.composition.iter().any(|(n, _)| n == name)
}

#[test]
fn reduction_table_is_built_at_construction_not_in_the_first_step() {
    // B1 good pack: the table exists before any step, exactly one
    // build attempt happened (at construction), and stepping parses
    // zero times (counter seam, not wall-clock).
    let mut w = super::super::tests::world();
    assert!(
        matches!(w.hot.reduction, Some(Some(_))),
        "reduction table available before the first step (built at construction)"
    );
    assert_eq!(
        w.hot.reduction_builds.get(),
        1,
        "exactly one build attempt, at construction"
    );
    for _ in 0..6 {
        w.hot_sites_step(0.1);
    }
    assert_eq!(
        w.hot.reduction_builds.get(),
        1,
        "the first steps perform zero table parses"
    );
}

#[test]
fn failed_reduction_pack_is_attempted_once_and_cached_forever() {
    // B1 bad pack: an attempt against an empty material table fails
    // (metal rows missing) and caches its failure; a world carrying
    // that cached failure never re-parses in the step path.
    use creeer_materials::MaterialTable;
    use creeer_materials::species::SpeciesTable;
    let species = SpeciesTable::from_data(&creeer_data::Data::base()).expect("species table loads");
    let empty = MaterialTable::default();
    let mut hot = HotSites::default();
    hot.attempt_reduction(&creeer_data::Data::base(), &species, Some(&empty));
    assert!(
        matches!(hot.reduction, Some(None)),
        "a bad pack caches its failure (no table, no retry state)"
    );
    assert_eq!(
        hot.reduction_builds.get(),
        1,
        "one attempt for the bad pack"
    );
    let mut w = super::super::tests::world();
    w.hot.reduction = Some(None);
    w.hot.reduction_builds.set(1);
    for _ in 0..10 {
        w.hot_sites_step(0.1);
    }
    assert_eq!(
        w.hot.reduction_builds.get(),
        1,
        "the step path never re-parses a cached failure"
    );
}

#[test]
fn ore_charge_site_rebuilds_on_composition_only_change() {
    // B2: an ore site formed through the world tick path; replacing
    // only the charge composition (equal mass/temperature, every
    // other field identical) must rebuild the site on the new matter
    // and the new composition must survive the writeback (it is not
    // silently reverted to the old site's bulk).
    let (mut w, staged) = stage(crucible(vec![Item::Bulk(ore_bulk())]), bed_bulk());
    assert_eq!(w.hot.entries.len(), 1, "the ore charge forms a site");
    assert!(
        has_species(&charge_of(&w, staged.crucible_id), "Cu2CO3(OH)2(cr)"),
        "staged charge is the malachite charge"
    );
    // External composition-only change: same mass, temperature and
    // every other field, different species (a tin charge swapped in).
    let mut replacement = charge_of(&w, staged.crucible_id);
    replacement.composition = vec![
        ("SnO2(cr)".to_string(), 2.0 / 3.0),
        ("C(gr)".to_string(), 1.0 / 3.0),
    ];
    set_charge(&mut w, staged.crucible_id, replacement);
    for _ in 0..12 {
        w.step();
    }
    assert_eq!(
        w.hot.entries.len(),
        1,
        "the site persists on the new charge"
    );
    let site_bulk = w.hot.entries[0].site.charge_bulk().clone();
    assert!(
        has_species(&site_bulk, "SnO2(cr)"),
        "the site rebuilt onto the new composition (site bulk: {:?})",
        site_bulk.composition
    );
    let world_bulk = charge_of(&w, staged.crucible_id);
    assert!(
        has_species(&world_bulk, "SnO2(cr)"),
        "the new composition survives the writeback (world bulk: {:?})",
        world_bulk.composition
    );
}

#[test]
fn unbuildable_replacement_charge_is_not_overwritten_by_old_site() {
    // B2 second arm: replacing the charge with one no site can build
    // (Cu2O(cr): no reduction row, no alloy curve) drops the old site
    // instead of letting it keep writing its old bulk over the new
    // matter.
    let (mut w, staged) = stage(crucible(vec![Item::Bulk(ore_bulk())]), bed_bulk());
    assert_eq!(w.hot.entries.len(), 1, "the ore charge forms a site");
    let mut replacement = charge_of(&w, staged.crucible_id);
    replacement.composition = vec![("Cu2O(cr)".to_string(), 1.0)];
    set_charge(&mut w, staged.crucible_id, replacement);
    for _ in 0..12 {
        w.step();
    }
    assert!(
        w.hot.entries.iter().all(|e| e.crucible.is_none()),
        "the stale site drops when its replacement charge cannot build"
    );
    for _ in 0..12 {
        w.step();
    }
    let world_bulk = charge_of(&w, staged.crucible_id);
    assert!(
        has_species(&world_bulk, "Cu2O(cr)"),
        "the unbuildable replacement survives untouched (world bulk: {:?})",
        world_bulk.composition
    );
}
