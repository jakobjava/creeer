//! Feeding the fire by hand, and a pot by the coals (`hot_site_takein.rs`, `hot_site_view.rs`).

use super::Smith;
use super::*;

/// Above the heap's top, where a thing let go of comes to lie on it (pad-local m).
const OVER: DVec3 = DVec3::new(0.0, 0.32, 0.05);

impl Smith {
    /// The heap's lumps, and their mass (kg), as the fire knows them.
    fn heap(&self) -> (usize, f64) {
        let bed = self.site.charcoal_bed;
        let entry = (self.w.hot.entries.iter()).find(|e| e.bed == bed);
        let site = &entry.expect("the heap is a fire's bed").site;
        (site.hearth.lumps.len(), site.bed_mass_kg())
    }

    /// Lays `id` on the heap: carried over it, let down, let go.
    fn lay_on(&mut self, id: EntityId, low: f64) {
        self.take(id);
        let turn = self.square(0.0);
        let down = DVec3::new(OVER.x, low, OVER.z);
        self.steer(&[DVec3::new(0.0, 0.40, -0.3), OVER, down], turn, 1.0);
        self.put_down();
        self.wait(1.0);
    }
}

/// Lumps laid on the heap by hand are the heap's: one more each, and not a gram more or less.
#[test]
fn a_lump_laid_on_the_heap_is_one_more_lump_of_it() {
    let mut s = Smith::arrive();
    let bed = s.site.charcoal_bed;
    let (count, before) = s.heap();
    let mut laid = 0.0;
    for (n, id) in s.site.charcoal_lumps.into_iter().enumerate() {
        let kg = s.w.solids.bodies[&id].mass();
        s.lay_on(id, 0.2);
        assert!(
            s.w.index(id).is_none(),
            "lump {n} lies at {:?}",
            s.local(id)
        );
        assert!(!s.w.solids.bodies.contains_key(&id), "gone as a body");
        laid += kg;
        let (now, all) = s.heap();
        assert_eq!(now, count + n + 1);
        assert!((all - before - laid).abs() < 1e-12, "{all} kg");
    }
    assert!((s.bulk(bed).mass - before - laid).abs() < 1e-12);
    let i = s.w.index(bed).expect("a body");
    let weighs = s.w.world.bodies[i].structure.total_mass();
    assert!(
        (weighs - before - laid).abs() < 1e-9,
        "it weighs {weighs} kg"
    );
}

/// A board laid on the coals lies on them: no heap swallows it. Nor what the hands still hold.
#[test]
fn a_board_on_the_heap_stays_a_board() {
    let mut s = Smith::arrive();
    let before = s.heap();
    let board = s.site.plank_b;
    s.lay_on(board, 0.17);
    assert!(s.w.index(board).is_some());
    assert_eq!(s.heap(), before);
    let lump = s.site.charcoal_lumps[0];
    s.take(lump);
    s.wait(1.0);
    assert_eq!(s.w.carried(s.me), Some(lump));
    assert_eq!(s.heap(), before);
}

/// Two minutes of a pot of tin against glowing coals: what it, the coals and the gas gain is what the
/// air brings and the fire gives, less what leaves, to a millionth.
#[test]
fn a_pot_by_the_coals_closes_the_books() {
    let mut s = Smith::arrive();
    let (pot, bed) = (s.site.crucible, s.site.charcoal_bed);
    let target = s.aim(pot);
    s.take(s.site.tin_ingots[0]);
    s.ask(&Command::PutIn(target)).expect("the ingot fits");
    s.wait(0.5);
    s.take(pot);
    let turn = s.square(0.0);
    let (over, coals) = (DVec3::new(-0.23, 0.30, 0.05), DVec3::new(-0.23, 0.09, 0.05));
    s.steer(&[DVec3::new(0.0, 0.45, -0.3), over, coals], turn, 1.0);
    s.put_down();
    // (The rig's part: glowing all through, no need of ten minutes' lighting.)
    let glowing = |e: &&mut super::super::hot_site_registry::Entry| e.bed == bed;
    let entry = (s.w.hot.entries.iter_mut()).find(glowing).expect("a bed");
    for h in &mut entry.site.hearth.lumps {
        while h.lump.temperature_k() < 1000.0 {
            h.lump.add_sensible_j(20.0);
        }
    }
    s.wait(1.0);
    let table = s.w.items.densities.clone().expect("materials");
    let table = table.materials();
    let entry = (s.w.hot.entries.iter_mut()).find(glowing).expect("a bed");
    let site = &mut entry.site;
    assert!(site.stand.is_some(), "the pot stands by it");
    let held = |site: &super::super::hot_site::HotSite| {
        site.hearth.solid_sensible_j()
            + site.hearth.gas_enthalpy_j()
            + site.charge.enthalpy_j(table).expect("tin melts")
    };
    let (start, cold) = (held(site), site.charge_temperature_k());
    let (mut books, mut through, mut lost) = (0.0, 0.0, 0.0);
    for _ in 0..1200 {
        let out = site.step(0.1, table);
        books += out.air_enthalpy_j - out.exhaust_enthalpy_j - out.radiation_j - out.wall_loss_j
            + out.transfer_correction_j
            + out.exchange_j.max(0.0)
            - out.lost_j;
        through += out.contact_j;
        lost += out.lost_j;
    }
    let gained = held(site) - start;
    let warm = site.charge_temperature_k();
    println!("{cold:.0} to {warm:.0} K; {through:.0} J through the lumps, {lost:.0} J to the room");
    assert!(
        (gained - books).abs() < 1e-6 * gained.abs().max(1e4),
        "{gained} J of {books}"
    );
    assert!(warm > cold + 20.0 && lost > 0.0);
}
