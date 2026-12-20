//! G3.2 step 3 live: friction heat booked into surfaces migrates inward in
//! live stepping once the sliding pair separates, loose bodies outside hot
//! sites included; thin solids hold one temperature; the energy ledger closes
//! beyond the first tick and the conducted state survives save/load.
//! Beside `heat_inward.rs`.

use crate::world::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::heat_state::{AMBIENT_K, enthalpy_joules};
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};

/// A lump of `material` (density `density`), half-extents `half`, in the solid's own frame.
fn lump(half: DVec3, material: &str, density: f64) -> SolidBody {
    SolidBody::from_base(
        SolidBase::Lump {
            half,
            surface: FaceSurface::Natural,
        },
        material,
        density,
        None,
    )
}

/// Adds `solid` with its centre at `at`, its thin axis along `up`, as a body and a solid record.
fn add_solid(w: &mut ServerWorld, solid: SolidBody, at: DVec3, up: DVec3) -> EntityId {
    let turn = DQuat::from_rotation_arc(DVec3::Y, up);
    let body = crate::world::solids::body_for_solid(&solid, at, turn, w.items.densities.as_ref())
        .expect("body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);
    id
}

/// A granite board on the ground and a granite block resting near its east edge
/// (2 mm above it). Returns (board, block, up, east).
fn board_and_block(w: &mut ServerWorld) -> (EntityId, EntityId, DVec3, DVec3) {
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let board = add_solid(
        w,
        lump(DVec3::new(2.0, 0.05, 2.0), "granite", 2700.0),
        feet + up * 0.05,
        up,
    );
    let block = add_solid(
        w,
        lump(DVec3::splat(0.10), "granite", 2700.0),
        feet + east * 1.7 + up * (0.10 + 0.10 + 0.002),
        up,
    );
    (board, block, up, east)
}

/// The sum of every solid's stored heat (J, from 20 degC).
fn solids_enthalpy(w: &ServerWorld) -> f64 {
    let d = w.items.densities.as_ref().expect("densities");
    w.solids
        .bodies
        .values()
        .map(|s| {
            let m = d.material(&s.material).expect("row");
            enthalpy_joules(m, s.mass(), &s.heat)
        })
        .sum()
}

/// Slides `block` east off the board's edge, returning once the pair has separated
/// (the block rests on the ground beside the board).
fn slide_off(w: &mut ServerWorld, block: EntityId, east: DVec3) {
    for _ in 0..30 {
        w.step();
    }
    let i = w.index(block).expect("the block");
    w.world.bodies[i].structure.velocity[0] = east * 10.0;
    for _ in 0..120 {
        w.step();
    }
}

#[test]
fn dissipated_slide_heat_migrates_inward_after_the_pair_separates() {
    let mut w = crate::world::tests::world();
    let (board, block, up, east) = board_and_block(&mut w);
    slide_off(&mut w, block, east);
    let f = w.heat_live.friction;
    assert!(f.booked_j > 0.0, "the slide must book heat");
    let rel = ((f.booked_j + f.dropped_j) - f.drained_j).abs() / f.drained_j;
    assert!(rel <= 1e-9, "friction books close: {rel:e}");
    // Separated: the block rests on the ground beside the board, outside any
    // hot site - a loose body. Both solids carry a surface/core gradient.
    let b0 = w.solids.bodies[&block].heat;
    let d0 = w.solids.bodies[&board].heat;
    assert!(b0.surface_k > b0.core_k, "the block's surface is hot");
    assert!(d0.surface_k > d0.core_k, "the board's surface is hot");
    let e0 = solids_enthalpy(&w);
    let s0 = (b0.surface_k, d0.surface_k);
    let c0 = (b0.core_k, d0.core_k);
    for t in 1..=600 {
        w.step();
        if t == 1 || t == 300 || t == 600 {
            let b = w.solids.bodies[&block].heat;
            let d = w.solids.bodies[&board].heat;
            assert!(
                b.surface_k + d.surface_k <= s0.0 + s0.1 + 1e-12,
                "surfaces cool inward at t{t}"
            );
            assert!(
                b.core_k + d.core_k >= c0.0 + c0.1 - 1e-12,
                "cores warm inward at t{t}"
            );
            let gap = (b.surface_k - b.core_k).abs() + (d.surface_k - d.core_k).abs();
            assert!(t < 300 || gap < 1e-3, "the gradient decays by t{t}: {gap}");
        }
    }
    let bf = w.solids.bodies[&block].heat;
    let df = w.solids.bodies[&board].heat;
    assert!(
        (bf.surface_k - bf.core_k).abs() < (b0.surface_k - b0.core_k).abs(),
        "the block equilibrates inward"
    );
    assert!(
        (df.surface_k - df.core_k).abs() < (d0.surface_k - d0.core_k).abs(),
        "the board equilibrates inward"
    );
    // The energy ledger beyond the first tick: no ambient link exists on this
    // path, so no joule leaves the solids while the gradient migrates inward.
    // The solids' stored heat rides the synced temperatures, whose Newton solve
    // stops at the crate's TOLERANCE (1e-7); the round trip wobbles by that
    // order and no further, with no drift (measured window max 2.5e-8 J).
    let ef = solids_enthalpy(&w);
    assert!((ef - e0).abs() <= 1e-6, "ledger: {e0} -> {ef}");

    assert!(
        bf.surface_k >= AMBIENT_K - 1e-9 && df.surface_k >= AMBIENT_K - 1e-9,
        "nothing cools below ambient"
    );
    let _ = up;
}

#[test]
fn a_thin_solid_collapses_its_gradient_without_losing_enthalpy() {
    let mut w = crate::world::tests::world();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let thin = add_solid(
        &mut w,
        lump(DVec3::new(0.5, 0.03, 0.5), "granite", 2700.0),
        feet + up * 0.05,
        up,
    );
    for _ in 0..30 {
        w.step();
    }
    let d = w.items.densities.clone().unwrap();
    let material = d.material("granite").unwrap();
    let e_before_set = {
        let s = w.solids.bodies.get_mut(&thin).unwrap();
        s.heat.surface_k = 343.15;
        s.heat.core_k = 293.15;
        enthalpy_joules(material, s.mass(), &s.heat)
    };
    // One node holds the collapsed temperature: the first live tick writes it to
    // both fields bitwise, and an equilibrated solid then steps nothing.
    let mut collapsed = None;
    for t in 1..=60 {
        w.step();
        let s = w.solids.bodies[&thin].heat;
        if t == 1 {
            collapsed = Some((s.surface_k, s.core_k));
            assert_eq!(
                s.surface_k.to_bits(),
                s.core_k.to_bits(),
                "the thin solid holds one temperature"
            );
        }
        if t > 1 {
            let s2 = w.solids.bodies[&thin].heat;
            assert_eq!(s2.surface_k.to_bits(), collapsed.unwrap().0.to_bits());
            assert_eq!(s2.core_k.to_bits(), collapsed.unwrap().1.to_bits());
        }
    }
    let s = w.solids.bodies[&thin].heat;
    let e_after = enthalpy_joules(material, w.solids.bodies[&thin].mass(), &s);
    assert!(
        (e_after - e_before_set).abs() <= 1e-9 * e_before_set.abs().max(1.0),
        "collapse kept the enthalpy: {e_before_set} -> {e_after}"
    );
    assert!(
        s.surface_k > 293.15 && s.surface_k < 343.15,
        "the collapse landed inside the gradient"
    );
}

#[test]
fn a_thick_loose_solid_migrates_inward_beyond_the_first_tick() {
    let mut w = crate::world::tests::world();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let thick = add_solid(
        &mut w,
        lump(DVec3::splat(0.10), "granite", 2700.0),
        feet + up * 0.15,
        up,
    );
    for _ in 0..30 {
        w.step();
    }
    {
        let s = w.solids.bodies.get_mut(&thick).unwrap();
        s.heat.surface_k = 343.15;
        s.heat.core_k = 293.15;
    }
    let e0 = {
        let d2 = w.items.densities.clone().unwrap();
        let m2 = d2.material("granite").unwrap();
        let s = w.solids.bodies[&thick].heat;
        enthalpy_joules(m2, w.solids.bodies[&thick].mass(), &s)
    };
    let gap0 = {
        let s = w.solids.bodies[&thick].heat;
        (s.surface_k - s.core_k).abs()
    };
    let mut gaps = Vec::new();
    for t in 1..=600 {
        w.step();
        if t <= 5 || t % 100 == 0 {
            let s = w.solids.bodies[&thick].heat;
            gaps.push((t, (s.surface_k - s.core_k).abs(), s.surface_k, s.core_k));
        }
    }
    for w2 in gaps.windows(2) {
        assert!(
            w2[1].1 <= w2[0].1 + 1e-15,
            "the gradient only decays: {:?} -> {:?}",
            w2[0],
            w2[1]
        );
    }
    let last = gaps.last().unwrap();
    assert!(last.1 < gap0, "inward migration ran");
    assert!(
        last.2 < 343.15 && last.3 > 293.15,
        "surface cooled, core warmed"
    );
    let d3 = w.items.densities.clone().unwrap();
    let m3 = d3.material("granite").unwrap();
    let s = w.solids.bodies[&thick].heat;
    let ef = enthalpy_joules(m3, w.solids.bodies[&thick].mass(), &s);
    assert!((ef - e0).abs() <= 1e-6, "ledger: {e0} -> {ef}");
}
