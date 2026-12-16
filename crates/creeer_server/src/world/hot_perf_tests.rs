//! S7 round 1 (minor 7): many-cell full-path hot-blow perf estimator.
//! Split from `hot_work_tests` for the 400-line rule.

use super::hot_work_tests::steel_head;
use super::trees_tests::put;
use super::*;

#[test]
fn a_many_cell_hot_blow_full_path_stays_inside_the_tick_budget() {
    // Round-1 minor 7: clean-window estimator over the FULL server hand
    // path (resolution + raycast + sizing + compaction cell rebuild +
    // commit + laying) on a 32-cell porous bloom — bounding the
    // O(cells) compaction against the 5 ms worst-tick budget.
    use std::time::Instant;
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    put(&mut w, ada, feet);
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = feet + east * 0.5 + up * 0.25;
    let d = w.items.densities.as_ref().expect("densities");
    let shares = vec![
        ("iron_bloom".to_owned(), 0.85),
        ("slag_fayalite".to_owned(), 0.15),
    ];
    let inv: f64 = shares
        .iter()
        .map(|(n, f)| f / d.of(n).expect("constituent density"))
        .sum();
    let mut cells = Vec::new();
    for ix in 0..4 {
        for iy in 0..4 {
            for iz in 0..2 {
                #[allow(clippy::cast_precision_loss)]
                let c = DVec3::new(
                    -0.06 + 0.04 * ix as f64,
                    -0.06 + 0.04 * iy as f64,
                    -0.02 + 0.04 * iz as f64,
                );
                cells.push(
                    creeer_sim::solid::shapes::cell_box(
                        c,
                        DVec3::splat(0.02),
                        creeer_sim::solid::FaceSurface::Natural,
                    )
                    .expect("cell"),
                );
            }
        }
    }
    let turn = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, up);
    // Placement is a closure: accumulated dents eventually part a corner
    // (the entity severs), and the rig simply lays a fresh bloom then —
    // placement sits outside every timed window.
    let place = |w: &mut ServerWorld| {
        let mut solid =
            creeer_sim::solid::SolidBody::from_cells(cells.clone(), "iron_bloom", 0.70 / inv, None);
        solid.alloy = shares.clone();
        solid.heat = creeer_sim::heat_state::SolidHeat::uniform(1150.0 + 273.15);
        let density0 = solid.density;
        let vol0 = solid.volume();
        let body = super::solids::body_for_solid(&solid, at, turn, w.items.densities.as_ref())
            .expect("bloom body");
        let id = w.add_body(body, None);
        w.solids.bodies.insert(id, solid);
        (id, density0, vol0)
    };
    let (mut id, mut density_before, mut vol0) = place(&mut w);
    let head = steel_head(&w);
    let mut best = f64::INFINITY;
    let mut first_worst = 0.0f64;
    for batch in 0..16 {
        let mut worst = 0.0f64;
        for blow in 0..25 {
            // Re-aim from the body's current pose (blows knock it about;
            // the rig zeroes its velocity so the aim stays put).
            if w.index(id).is_none() || !w.solids.bodies.contains_key(&id) {
                (id, density_before, vol0) = place(&mut w);
            }
            let idx = w.index(id).expect("placed bloom index");
            let (pos, turn) = {
                let s = &w.world.bodies[idx].structure;
                (s.position[0], s.orientation[0])
            };
            {
                let s = &mut w.world.bodies[idx].structure;
                s.velocity[0] = DVec3::ZERO;
                s.angular_velocity[0] = DVec3::ZERO;
            }
            let up_b = turn * DVec3::Z;
            // Aim at a live cell centre (the tiled cells shrink about the
            // centroid each blow, so scale the old centres by the shrink).
            let vol_now = w.solids.bodies[&id].volume();
            let k_now = creeer_math::det::cbrt(vol_now / vol0);
            let hit_local = [(0.02, 0.02), (0.06, -0.02), (-0.02, -0.06)]
                .iter()
                .find_map(|&(cx, cy)| {
                    w.solids.bodies[&id]
                        .raycast(DVec3::new(cx * k_now, cy * k_now, 0.85), DVec3::NEG_Z, 1.5)
                        .map(|h| h.point)
                })
                .expect("a cell top to aim at");
            let aim = pos + turn * hit_local;
            let t = Instant::now();
            let removed = w
                .work_entity(
                    Some(ada),
                    id,
                    (aim + up_b * 0.4, -up_b),
                    (245.25, 0.0, &head),
                )
                .map(|d| d.removed_m3);
            worst = worst.max(t.elapsed().as_secs_f64());
            assert!(
                removed.is_some_and(|v| v > 0.0),
                "perf blow {batch}/{blow} dents: {removed:?} (notes: {:?})",
                w.take_notes()
            );
        }
        if batch == 0 {
            first_worst = worst;
        }
        best = best.min(worst);
    }
    let after = w.solids.bodies[&id].density;
    println!(
        "many-cell full-path blows: clean-window worst {:.4} ms, first-batch worst {:.4} ms, density {density_before:.1} -> {after:.1}",
        best * 1e3,
        first_worst * 1e3
    );
    assert!(after > density_before, "perf blows really consolidated");
    assert!(
        best < 5e-3,
        "clean-window worst hot blow {best:.5} s must stay inside the 5 ms tick budget"
    );
}
