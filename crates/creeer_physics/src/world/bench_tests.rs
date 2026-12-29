//! Loose things lying on a jointed bench: the solve of the two together (`structure/coupled.rs`).

use super::shape::{Shape, StaticShape};
use super::*;
use crate::structure::Section;
use crate::structure::section::STEEL_S235;
use crate::structure::shapes::{Base, space_frame};

const DT: f64 = 1.0 / 60.0;

/// Three boards lying across a bench's top, the uppermost pushed to and fro over the others by a
/// third of its weight, as a saw's stroke does: the solver's rounds in two seconds.
fn rounds() -> u64 {
    let bar = Section::rectangle(0.06, 0.06);
    let mut bench = space_frame([1, 1, 1], 0.6, bar, STEEL_S235, Base::Free);
    bench.translate(DVec3::Y * 0.03);
    let mut world = World::new(DT);
    world.statics.push(StaticShape::Plane {
        normal: DVec3::Y,
        offset: 0.0,
    });
    // Its two rails, half on the joint at either end, for things to lie on flat.
    let top: Vec<(usize, DVec3)> = (0..bench.node_count())
        .map(|n| (n, bench.position[n]))
        .filter(|(_, x)| x.y > 0.4)
        .collect();
    let middle = top.iter().map(|(_, x)| x.x).sum::<f64>() / 4.0;
    let mut bench = Body::structure(bench, DT);
    for (node, x) in top {
        let way = (middle - x.x).signum() * 0.3;
        let corners: Vec<DVec3> = (0..8)
            .map(|k| {
                let side = |bit: usize| if k & bit == 0 { -0.03 } else { 0.03 };
                DVec3::new(if k & 1 == 0 { 0.0 } else { way }, side(2), side(4))
            })
            .collect();
        let (hull, middle) = super::hull::Hull::new(&corners).expect("half a rail");
        let hull = std::sync::Arc::new(hull.about(-middle));
        bench.shapes.push((node, Shape::Hull(hull)));
    }
    bench.friction = 0.5;
    world.add(bench);
    let half = DVec3::new(0.1, 0.02, 0.45);
    for (k, at) in [(0u32, (0.12, 0.3)), (1, (0.4, 0.27)), (2, (0.25, 0.33))] {
        let y = if k == 2 { 0.72 } else { 0.68 };
        let at = DVec3::new(at.0, y, at.1);
        let mut b = Body::rigid(Shape::Box { half }, 3.0, at, DT);
        b.friction = 0.5;
        world.add(b);
    }
    let mut rounds = 0;
    for k in 0..120 {
        let way = if (k / 10) % 2 == 0 { 1.0 } else { -1.0 };
        world.bodies[3].structure.load[0] = DVec3::Z * (way * 10.0);
        let before = world.bodies[3].solver.iterations_total;
        world.step();
        rounds += world.bodies[3].solver.iterations_total - before;
    }
    let top = &world.bodies[3].structure;
    assert!(
        (top.position[0].y - 0.72).abs() < 2e-3,
        "it lies on the others"
    );
    rounds
}

/// With the bench's joints' own moves and turns under its contacts in the matrix (ADR-0131). With
/// the forces between them alone it took 1,713 rounds.
#[test]
fn things_on_a_bench_are_solved_with_it_in_a_few_rounds() {
    let n = rounds();
    assert!(n < 1_100, "{n} rounds, 907 when made");
}
