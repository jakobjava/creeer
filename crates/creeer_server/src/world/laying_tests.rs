//! A tool laid down on the bench by a hand's way there (`client/laying.rs`), as a client steers it.

use super::tests::terrain;
use super::trees_tests::{put, wait};
use super::*;
use crate::client::Laying;
use crate::play::one_board::board_world;
use creeer_building::bench::TOP_HEIGHT;
use creeer_net::message::{AvatarInput, Hold};

#[test]
fn a_saw_is_lifted_from_the_hip_and_laid_flat_on_the_bench() {
    let (mut w, site) = board_world(terrain());
    let (cog, saw) = (site.cog, site.tools[0]);
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(cog.at(0.35, 0.0, -0.70));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 30);
    let pose = |w: &ServerWorld, id: EntityId| {
        let s = &w.world.bodies[w.index(id).expect("there")].structure;
        (s.position[0], s.orientation[0])
    };
    // As it lay: flat, and its middle over the bench.
    let (lay, flat) = pose(&w, saw);
    let above = (lay - cog.at(0.0, TOP_HEIGHT, 0.0)).dot(cog.up());
    let i = w.index(saw).expect("the saw");
    w.take_hold(ada, (i, 0), lay).expect("takes the saw");
    wait(&mut w, ada, 60);
    let (from, hung) = pose(&w, saw);
    let spot = cog.at(-0.40, TOP_HEIGHT + above + 0.008, 0.02);
    let mut laying = Laying {
        from: from - pose(&w, ada).0,
        hung,
        grip: w.item_look(saw).and_then(|l| l.grip).expect("a grip"),
        reach: 0.36,
        time: 0.0,
    };
    let mut most = 0.0_f64;
    for _ in 0..90 {
        let body = pose(&w, ada).0;
        let (offset, turn, _) = laying.now(spot - body, flat, cog.up());
        let hold = Some(Hold {
            offset,
            turn,
            steady: false,
        });
        w.steer(
            ada,
            &AvatarInput {
                hold,
                ..AvatarInput::default()
            },
        );
        w.step();
        laying.time += 1.0 / 60.0;
        most = most.max((pose(&w, saw).0 - (body + offset)).length());
    }
    let (at, turned) = pose(&w, saw);
    assert!((at - spot).length() < 0.02, "{} off", (at - spot).length());
    assert!(turned.angle_between(flat) < 0.05);
    assert!(most < 0.25, "torn from the way: {most} m");
}

/// Taken up from anywhere before the bench, a tool comes to the side and not into the bench.
#[test]
fn a_saw_taken_from_the_bench_comes_to_the_side() {
    let off = |(x, z, grip): (f64, f64, f64)| {
        let (mut w, site) = board_world(terrain());
        let (cog, saw) = (site.cog, site.tools[0]);
        let ada = w.avatar_of("ada");
        let feet = w.ground_under(cog.at(x, 0.0, z));
        put(&mut w, ada, feet);
        wait(&mut w, ada, 30);
        let i = w.index(saw).expect("the saw");
        let s = &w.world.bodies[i].structure;
        let at = s.position[0] + cog.east * grip;
        w.take_hold(ada, (i, 0), at).expect("takes the saw");
        let mut last = 0.0_f64;
        let side = |w: &ServerWorld| {
            let c = &w.carrying[&ada];
            let centre = w.world.bodies[w.index(ada).expect("ada")]
                .structure
                .position[0];
            let s = &w.world.bodies[i].structure;
            let held = s.position[0] + s.orientation[0] * c.grip;
            (held - creeer_sim::carry::at_side(centre, cog.up(), c.facing)).length()
        };
        for _ in 0..90 {
            wait(&mut w, ada, 1);
            if let Some(a) = w.carrying.get(&ada).map(|_| side(&w)) {
                last = a;
            } else {
                return (x, z, grip, f64::INFINITY);
            }
        }
        (x, z, grip, last)
    };
    let cases = [
        (0.35, -0.70, 0.0),
        (0.35, -0.55, 0.0),
        (0.0, -0.60, 0.2),
        (0.0, -0.60, -0.2),
        (-0.45, -0.60, 0.0),
        (-0.45, -0.75, 0.3),
        (0.35, -0.70, 0.3),
        (0.35, -0.70, -0.3),
    ];
    let ends: Vec<_> = std::thread::scope(|s| {
        let runs: Vec<_> = cases.iter().map(|c| s.spawn(|| off(*c))).collect();
        runs.into_iter().map(|r| r.join().expect("runs")).collect()
    });
    assert!(ends.iter().all(|e| e.3 < 0.1), "caught: {ends:?}");
}

/// Laid among the board and the tools, knocking them on its way, a saw of 0.7 kg breaks nothing.
/// (Two of the bench top's nailed ends broke with a hundredth of their strength on them, ADR-0136.)
#[test]
fn a_saw_laid_among_the_tools_breaks_nothing_of_the_bench() {
    let spots = [(0.3, 0.05), (0.4, 0.1), (0.2, -0.05), (-0.1, 0.05)];
    let more = [(0.0, 0.05), (0.1, 0.1), (-0.2, -0.1), (0.26, 0.05)];
    let ends: Vec<_> = std::thread::scope(|s| {
        let runs = (spots.into_iter().chain(more))
            .map(|at| s.spawn(move || laid(at, 0.0, false, (0.35, -0.75))));
        let runs: Vec<_> = runs.collect();
        runs.into_iter().map(|r| r.join().expect("runs")).collect()
    });
    assert!(ends.iter().all(|e| e.broke == (0, 0)), "broke: {ends:?}");
}

/// Likewise whichever way round it lies, and on either side (ADR-0139: the hand chooses).
#[test]
fn a_saw_laid_any_way_round_over_the_tools_breaks_nothing_of_the_bench() {
    let ways: Vec<_> = (0..8).flat_map(|k| [(k, false), (k, true)]).collect();
    let mut ends = Vec::new();
    for some in ways.chunks(8) {
        ends.extend(std::thread::scope(|s| {
            let runs: Vec<_> = (some.iter())
                .map(|&(k, over)| {
                    let round = std::f64::consts::FRAC_PI_4 * f64::from(k);
                    s.spawn(move || laid((-0.1, 0.05), round, over, (0.21, -0.58)))
                })
                .collect();
            let ends = runs.into_iter().map(|r| r.join().expect("runs"));
            ends.collect::<Vec<_>>()
        }));
    }
    let broke: Vec<_> = ends.iter().filter(|e| e.broke != (0, 0)).collect();
    assert!(broke.is_empty(), "{} broke: {broke:#?}", broke.len());
}

/// How a saw laid ended: what broke of the bench, and how many bodies there are more; and what
/// was told of it.
#[derive(Debug)]
#[allow(dead_code)] // told if it fails
struct Ended {
    at: (f64, f64),
    round: f64,
    over: bool,
    broke: (usize, usize),
    said: Vec<String>,
}

/// Laid down on the bench at `at` turned `round` from how it lay, its other side up if `over`.
fn laid((x, z): (f64, f64), round: f64, over: bool, stands: (f64, f64)) -> Ended {
    {
        let (mut w, site) = board_world(terrain());
        let (cog, saw) = (site.cog, site.tools[0]);
        let ada = w.avatar_of("ada");
        let feet = w.ground_under(cog.at(stands.0, 0.0, stands.1));
        put(&mut w, ada, feet);
        wait(&mut w, ada, 30);
        let pose = |w: &ServerWorld, id: EntityId| {
            let s = &w.world.bodies[w.index(id).expect("there")].structure;
            (s.position[0], s.orientation[0])
        };
        let (at, flat) = pose(&w, saw);
        let above = (at - cog.at(0.0, TOP_HEIGHT, 0.0)).dot(cog.up());
        let side = if over { std::f64::consts::PI } else { 0.0 };
        let flat = (creeer_math::glam::DQuat::from_axis_angle(cog.up(), round)
            * creeer_math::glam::DQuat::from_axis_angle(cog.east, side)
            * flat)
            .normalize();
        let i = w.index(saw).expect("the saw");
        w.take_hold(ada, (i, 0), at).expect("takes the saw");
        wait(&mut w, ada, 60);
        let (from, hung) = pose(&w, saw);
        let spot = cog.at(x, TOP_HEIGHT + above + 0.002, z);
        let mut laying = Laying {
            from: from - pose(&w, ada).0,
            hung,
            grip: w.item_look(saw).and_then(|l| l.grip).expect("a grip"),
            reach: 0.36,
            time: 0.0,
        };
        let bodies = w.ids().len();
        for _ in 0..110 {
            let (offset, turn, _) = laying.now(spot - pose(&w, ada).0, flat, cog.up());
            let hold = Some(Hold {
                offset,
                turn,
                steady: false,
            });
            let input = AvatarInput {
                hold,
                ..AvatarInput::default()
            };
            w.steer(ada, &input);
            w.step();
            laying.time += 1.0 / 60.0;
        }
        w.apply(&Command::Drop, Some(ada)).expect("lets go");
        wait(&mut w, ada, 60);
        let bench = &w.world.bodies[w.index(cog.bench).expect("the bench")];
        let broken = bench.structure.elements_broken();
        Ended {
            at: (x, z),
            round,
            over,
            broke: (broken, w.ids().len().saturating_sub(bodies)),
            said: (w.inspection(false).failures.iter())
                .map(|f| format!("{f:?}"))
                .collect(),
        }
    }
}
