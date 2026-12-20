//! G3.2 step 3 live, part 2 (split from `heat_inward_tests.rs` for the
//! 400-line law): the scan's performance shape (equilibrated bodies never
//! build lumps, hot bodies reuse their cache) and the conducted state's
//! save/load round trip. Beside `heat_inward.rs`.

use crate::world::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::heat_state::SolidHeat;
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

#[test]
fn equilibrated_loose_bodies_never_build_lumps_and_hot_ones_reuse_their_cache() {
    // Performance (the brief's avoid-list): equilibrated bodies are skipped
    // before any lump build or step - a scan of them costs the bitwise
    // compare, never the expensive detail - and hot bodies reuse their
    // cached lump tick after tick instead of rebuilding it.
    let mut w = crate::world::tests::world();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let mut ids = Vec::new();
    for k in 0..120i32 {
        let x = ((k % 10) as f64 - 5.0) * 3.0;
        let z = ((k / 10) as f64 - 6.0) * 3.0;
        let at = feet + east * x + north * z + up * 0.05;
        ids.push(add_solid(
            &mut w,
            lump(DVec3::splat(0.05), "granite", 2700.0),
            at,
            up,
        ));
    }
    for _ in 0..60 {
        w.step();
    }
    // Uniform bitwise-hot: equilibrated by construction, however hot.
    for &id in &ids {
        let s = w.solids.bodies.get_mut(&id).unwrap();
        s.heat.surface_k = 500.0;
        s.heat.core_k = 500.0;
    }
    let rebuilt_before = w.heat_live.inward.rebuilds;
    for _ in 0..600 {
        w.step();
    }
    assert!(
        w.heat_live.inward.lumps.is_empty(),
        "equilibrated bodies never build lumps: {}",
        w.heat_live.inward.lumps.len()
    );
    assert_eq!(
        w.heat_live.inward.rebuilds, rebuilt_before,
        "equilibrated bodies never rebuild"
    );
    // Hot bodies with a gradient: built once, reused every tick after.
    let hot: Vec<EntityId> = ids.iter().take(20).copied().collect();
    for &id in &hot {
        let s = w.solids.bodies.get_mut(&id).unwrap();
        s.heat.surface_k = 343.15;
        s.heat.core_k = 293.15;
    }
    let rebuilt_first = w.heat_live.inward.rebuilds;
    w.step();
    let built = w.heat_live.inward.lumps.len();
    assert_eq!(built, hot.len(), "one lump per hot solid");
    let rebuilt_after_first = w.heat_live.inward.rebuilds - rebuilt_first;
    assert_eq!(rebuilt_after_first, hot.len(), "built on the first tick");
    let mark = w.heat_live.inward.rebuilds;
    for _ in 0..600 {
        w.step();
    }
    assert_eq!(
        w.heat_live.inward.rebuilds - mark,
        0,
        "hot solids reuse their cached lumps"
    );
    assert_eq!(w.heat_live.inward.lumps.len(), built, "cache stable");
}

#[test]
fn a_hot_loose_solid_keeps_its_conducted_state_across_save_and_load() {
    // Save (the brief's avoid-list): the conducted state rides the solid's
    // spec, so a save mid-migration keeps the gradient - load rebuilds from
    // the saved state, never a stale runtime cache - and two restores of the
    // same bytes replay bit for bit (law 10).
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
    for _ in 0..100 {
        w.step();
    }
    let mid = w.solids.bodies[&thick].heat;
    assert!(
        mid.surface_k < 343.15 && mid.core_k > 293.15,
        "migration ran before the save"
    );
    let bytes = w.to_save().to_bytes();
    let heat_of = |w: &ServerWorld| -> SolidHeat {
        if w.solids.bodies.contains_key(&thick) {
            w.solids.bodies[&thick].heat
        } else {
            w.solids
                .bodies
                .values()
                .find(|s| s.material == "granite" && (s.mass() - 2.7).abs() < 0.01)
                .expect("the granite solid")
                .heat
        }
    };
    let mut loaded = ServerWorld::from_save(
        w.data.clone(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("reads"),
        w.terrain.clone(),
    );
    let restored = heat_of(&loaded);
    assert_eq!(
        restored.surface_k.to_bits(),
        mid.surface_k.to_bits(),
        "the conducted surface survives save"
    );
    assert_eq!(
        restored.core_k.to_bits(),
        mid.core_k.to_bits(),
        "the conducted core survives save"
    );
    for _ in 0..200 {
        loaded.step();
    }
    let final_loaded = heat_of(&loaded);
    let gap = (final_loaded.surface_k - final_loaded.core_k).abs();
    assert!(
        gap < (mid.surface_k - mid.core_k).abs(),
        "migration continues after load"
    );
    let mut loaded2 = ServerWorld::from_save(
        w.data.clone(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("reads"),
        w.terrain.clone(),
    );
    for _ in 0..200 {
        loaded2.step();
    }
    let final2 = heat_of(&loaded2);
    assert_eq!(
        final2.surface_k.to_bits(),
        final_loaded.surface_k.to_bits(),
        "restore replays bit for bit"
    );
    assert_eq!(
        final2.core_k.to_bits(),
        final_loaded.core_k.to_bits(),
        "restore replays bit for bit"
    );
}
