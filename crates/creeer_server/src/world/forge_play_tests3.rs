//! Feeding the fire by hand (`hot_site_takein.rs`).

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
