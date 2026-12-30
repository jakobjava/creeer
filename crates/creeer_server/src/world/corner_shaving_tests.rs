//! A square billet's corners shaved off as a hand does it (`Command::Stroke`, ADR-0160): the blade
//! across the corner, pushed the length of it.

use super::*;

const SHAVINGS: usize = 24;
const THICK: f64 = 3e-4;

#[test]
fn shaved_along_a_square_billets_corners_go_toward_round() {
    let half = DVec3::new(0.10, 0.05, 0.05);
    let (mut w, ada, billet, _east, _up) = supported_beam(half, 0.07, true);
    let (solids0, dust0) = ledger(&w, "spruce_c24");
    let (_, r_mean0, r_max0) = section_roundness(&w.solids.bodies[&billet]);
    hold(&mut w, ada, recipe_item("spokeshave"));
    let base = w.piece_world_pose(billet).expect("billet pose").1;
    for (sy, sz) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        let out = DVec3::new(0.0, sy, sz).normalize();
        let k = w.index(billet).expect("the billet");
        let up = base * DQuat::from_rotation_arc(out, DVec3::Z);
        w.world.bodies[k].structure.orientation[0] = up.normalize();
        wait(&mut w, ada, 2);
        for _ in 0..SHAVINGS {
            // (As far as one is laid out at once, and on from there.)
            for part in 0..2 {
                shaves(&mut w, ada, billet, out, 0.1 * f64::from(part));
            }
        }
    }
    let (solids1, dust1) = ledger(&w, "spruce_c24");
    let rel = (((solids1 + dust1) - (solids0 + dust0)) / (solids0 + dust0)).abs();
    assert!(rel < 1e-9, "mass conservation violated: rel {rel}");
    let solid = &w.solids.bodies[&billet];
    let (_, r_mean1, r_max1) = section_roundness(solid);
    let gone = solids0 - solids1;
    println!(
        "r_mean {r_mean0:.4} -> {r_mean1:.4}, r_max {r_max0:.4} -> {r_max1:.4}, {gone:.4} kg, {} cells",
        solid.cells().len()
    );
    assert!(r_mean1 < r_mean0 - 2e-3, "{r_mean0:.4} -> {r_mean1:.4} m");
    assert!(r_max1 < r_max0 - 1e-3, "{r_max0:.4} -> {r_max1:.4} m");
    // The shavings, and no lump with them.
    #[allow(clippy::cast_precision_loss)]
    let down = THICK * SHAVINGS as f64;
    let should = 4.0 * 2.0 * half.x * down * down * solid.density;
    assert!((gone / should - 1.0).abs() < 0.2, "{gone} kg of {should}");
}

/// A shaving 0.1 m along the corner that faces `out` in its own frame, from `begins` on.
fn shaves(w: &mut ServerWorld, ada: EntityId, billet: EntityId, out: DVec3, begins: f64) {
    let (pos, turn) = w.piece_world_pose(billet).expect("billet pose");
    let solid = &w.solids.bodies[&billet];
    let (lo, hi) = solid.bounds().expect("bounds");
    let mid = 0.5 * (lo + hi);
    let from = DVec3::new(lo.x + 1e-4 + begins, mid.y, mid.z) + out * 0.1;
    let hit = solid.raycast(from, -out, 0.2).expect("its corner");
    let mut far = 0.0_f64;
    while far < 0.1 {
        far = (far + 0.012).min(0.1);
        #[allow(clippy::cast_precision_loss)]
        let seen = w.tick as f64;
        let stroke = creeer_net::message::Stroke {
            target: Target {
                body: Some(billet),
                at: pos + turn * hit.point,
                seen,
            },
            into: turn * -out,
            along: turn * DVec3::X.cross(out),
            travel: THICK,
            swept: turn * DVec3::X * far,
            narrow: true,
        };
        w.stroke(ada, &stroke).expect("pushed");
        wait(w, ada, 3);
    }
    wait(w, ada, 4);
}
