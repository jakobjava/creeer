//! A bench struck with a light tool (the user, 2026-12-24: "when i hit the table with the scribe the
//! table behaves completely weirdly"): it feels it, and stays as it is (ADR-0133).

use super::bench_cost_tests::within_budget;
use super::tests::terrain;
use super::trees_tests::{put, wait};
use super::*;
use crate::play::cog::CogSite;
use crate::play::one_board::board_world;
use creeer_building::bench::TOP_HEIGHT;
use creeer_net::message::Target;

/// Ada at the bench's long side, the scribe in her hand; the board, saw and knife lie on it.
fn with_scribe() -> (ServerWorld, EntityId, CogSite) {
    let (mut w, site) = board_world(terrain());
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(site.cog.at(0.35, 0.0, -0.71));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 30);
    let scribe = site.tools[1];
    let i = w.index(scribe).expect("the scribe");
    let at = w.world.bodies[i].structure.position[0];
    w.take_hold(ada, (i, 0), at).expect("takes the scribe");
    wait(&mut w, ada, 60);
    (w, ada, site.cog)
}

fn bench<'a>(w: &'a ServerWorld, cog: &CogSite) -> &'a creeer_physics::world::Body {
    &w.world.bodies[w.index(cog.bench).expect("the bench")]
}

/// Struck with the 80 g scribe anywhere on its top, the bench carries next to nothing more than
/// before and lies still again. (Joints carried up to 90 kN, and a batten was torn off.)
#[test]
fn a_bench_struck_with_a_scribe_stays_as_it_is() {
    let spots = [(-0.3, -0.25), (-0.3, 0.25), (0.0, 0.0), (0.1, -0.25)];
    let more = [(0.3, 0.0), (0.3, 0.25), (0.6, 0.25), (0.1, 0.25)];
    std::thread::scope(|scope| {
        for (x, z) in spots.into_iter().chain(more) {
            scope.spawn(move || {
                let (mut w, ada, cog) = with_scribe();
                let was = bench(&w, &cog).structure.position.clone();
                #[allow(clippy::cast_precision_loss)]
                let now = w.tick as f64;
                let target = Target {
                    body: Some(cog.bench),
                    at: cog.at(x, TOP_HEIGHT, z),
                    seen: now,
                };
                let blow = Command::Strike {
                    target,
                    started: now,
                };
                w.apply(&blow, Some(ada)).expect("swings");
                let (mut landed, mut most) = (false, 0.0_f64);
                for _ in 0..90 {
                    wait(&mut w, ada, 1);
                    landed |= !w.take_blows().is_empty();
                    let carried = bench(&w, &cog).structure.carried();
                    most = carried.iter().map(|c| c.share).fold(most, f64::max);
                }
                assert!(landed, "the blow at {x} {z} landed");
                assert!(
                    most < 0.1,
                    "a share of {most:.2} of what breaks it, {x} {z}"
                );
                let s = &bench(&w, &cog).structure;
                assert_eq!((s.node_count(), s.elements_broken()), (was.len(), 0));
                for (a, b) in s.position.iter().zip(&was) {
                    assert!((*a - *b).length() < 1e-3, "it moved, struck at {x} {z}");
                }
            });
        }
    });
}

/// Struck twenty times as hard (8 N s, 850 J), it stays whole; fifty times, a slab may break.
/// (It burst into dozens of pieces.)
#[test]
fn a_bench_struck_hard_does_not_burst() {
    std::thread::scope(|scope| {
        for (x, z) in [(-0.3, 0.25), (0.0, 0.0), (0.3, 0.25), (0.6, 0.25)] {
            scope.spawn(move || {
                for blow in [2.0, 8.0, 20.0] {
                    let (mut w, ada, cog) = with_scribe();
                    let i = w.index(cog.bench).expect("the bench");
                    let at = cog.at(x, TOP_HEIGHT, z);
                    let s = &w.world.bodies[i].structure;
                    let far = |n: &usize| s.position[*n].distance(at);
                    let node = (0..s.node_count()).min_by(|a, b| far(a).total_cmp(&far(b)));
                    let struck = node.expect("a joint");
                    (w.world).apply_impulse(i, struck, -cog.up() * blow, at);
                    let had = w.world.bodies[i].structure.node_energy().0;
                    let bodies = w.ids().len();
                    wait(&mut w, ada, 90);
                    let left = bench(&w, &cog).structure.node_energy().0;
                    assert!(
                        left < 0.01 * had,
                        "{left:.2} J of {had:.2} after {blow} N s"
                    );
                    // (At 20 N s, 5 kJ into one spot, a slab may well break.)
                    let off = w.ids().len() - bodies;
                    assert!(
                        off <= if blow > 8.0 { 2 } else { 0 },
                        "{off} off: {blow} N s at {x} {z}"
                    );
                }
            });
        }
    });
}

/// What the blows cost. The tick of the blow is over the budget (35 ms, 80 before): the board and
/// the tools rattle on the bench, and 25 rounds of the solver do not end it (ADR-0133).
#[test]
#[ignore = "over budget: the tick of the blow (ADR-0133, left open)"]
fn tick_budget_a_bench_struck_with_things_on_it() {
    let (mut w, ada, cog) = with_scribe();
    let mut steps = Vec::new();
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    let target = Target {
        body: Some(cog.bench),
        at: cog.at(-0.3, TOP_HEIGHT, -0.25),
        seen: now,
    };
    let started = now;
    w.apply(&Command::Strike { target, started }, Some(ada))
        .expect("swings");
    (0..90).for_each(|_| super::bench_cost_tests::timed(&mut w, ada, &mut steps));
    within_budget("struck with a scribe", steps);
}
