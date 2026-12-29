//! Play scenes play the same every time, a recording replays to the same state, and every
//! scene keeps within its work and its bandwidth (the gates CI can hold: the same on every
//! machine; their times are `creeer_tools play --gate`'s).

use super::record::{Act, Recording};
use super::replay;
use super::scenes::{SCENES, run, run_turned, scene, terrain};
use creeer_math::glam::DVec3;
use creeer_net::channel::BYTES_PER_SECOND;
use creeer_net::message::Command;
use creeer_terrain::edits::{Brush, Edit, Edits};

#[test]
fn a_recording_reads_back_as_written() {
    let mut edits = Edits::default();
    edits.push(Edit::Dig(Brush::Sphere {
        center: DVec3::new(1.0, 2.0, 3.0),
        radius: 0.5,
    }));
    let recording = Recording {
        scene: "crowd".into(),
        players: vec!["ada".into(), "ben".into()],
        ticks: vec![
            vec![
                Act {
                    walk: DVec3::new(0.1, -2.0, 1.0 / 3.0),
                    jump: true,
                    thrust: DVec3::new(0.0, 0.7, 0.2),
                    // (A hold, steered: G2.11 B2.)
                    hold: Some(creeer_net::message::Hold {
                        offset: DVec3::new(0.3, 1.2, -0.7),
                        turn: creeer_math::glam::DQuat::from_rotation_y(0.4),
                        steady: true,
                        lays: false,
                    }),
                    commands: vec![Command::Crate(DVec3::X), Command::Edit(edits.to_bytes())],
                },
                Act::default(),
            ],
            vec![Act::walk(DVec3::Y), Act::walk(DVec3::NEG_Z * 7.0)],
        ],
    };
    let bytes = recording.to_bytes();
    assert_eq!(Recording::from_bytes(&bytes).unwrap(), recording);
    // Cut short, or of another kind: refused.
    assert!(Recording::from_bytes(&bytes[..bytes.len() - 1]).is_err());
    assert!(Recording::from_bytes(b"CREEDITS").is_err());
}

#[test]
fn a_scene_plays_the_same_every_time() {
    let crowd = scene("crowd").unwrap();
    let (a, b) = (run(crowd, 120), run(crowd, 120));
    assert_eq!(a.hash, b.hash);
    assert_eq!(a.recording, b.recording);
    let work = |r: &super::Report| r.ticks.iter().map(|t| t.work).collect::<Vec<_>>();
    assert_eq!(work(&a), work(&b));
}

#[test]
fn what_the_clients_recorded_replays_to_the_same_state() {
    let crowd = scene("crowd").unwrap();
    let mut play = super::Play::new(
        (crowd.build)(terrain()),
        crowd.name,
        crowd.players,
        &terrain(),
    );
    for t in 0..150 {
        let acts = (crowd.script)(t, &play);
        play.tick(&acts);
    }
    let hash = play.hash();
    // Each client's own track, put together: what the script asked, act for act.
    let recorded = Recording::from_tracks(crowd.name, play.tracks());
    assert_eq!(&recorded, play.recording());
    assert!(
        recorded
            .ticks
            .iter()
            .flatten()
            .any(|a| !a.commands.is_empty())
    );
    // Written to a file and read back, it plays the same world again.
    let read = Recording::from_bytes(&recorded.to_bytes()).unwrap();
    let again = replay((crowd.build)(terrain()), &read, &terrain());
    assert_eq!(again.hash, hash);
}

/// Each scene's most work in a tick at CI's length (Newton iterations summed over its
/// bodies), a tenth above what it measured, brought down as the solver needs fewer.
/// *crowd*: 446 with its players standing (G1.2a); since G1.2d its knocked-down players lie
/// under the crates it drops, 4,730 at tick 102, and the user accepted that measurement as
/// the gate after P1's first pass (2026-10-18, ADR-0024 "Outcome of the first pass": no lever
/// measured cuts it by the factor 490 asked). With the ragdoll moved to a real person's
/// proportions (G1.3f), 6,651 at tick 82, a crate landing on a fallen player; the old ragdoll
/// reached 6,347 at full length, and the scene's times fell (p99 15.1 → 10.6 ms, worst 35 →
/// 28 ms at full length). The user accepted it (2026-10-21). G1.8 brings it back down.
///
/// Since G1.3i the work is gated over an ensemble (as Baker et al. 2015 test a chaotic model):
/// each scene played turned about the spawn to [`HEADINGS`] headings, its median member and its
/// worst (a change of up by 0.0004 rad had moved the one sample across its ceiling). At the
/// spawn moved to level ground at a temperate latitude (2026-10-22): 127-248 (median 166), and
/// 4,994 where a crate lands on a fallen player at tick 299. The median a tenth above; the worst
/// keeps the ceiling above.
///
/// *lumberjack* 41 → 52 at tick 145 (G2.0, ADR-0024): two players' bodies pressed together, whose
/// faces' friction now keeps what each step built (before, a patch with its corners on B forgot
/// it every step, and a crate on a crate crept down a ramp it should have held). 24 iterations
/// for each of the two at 0.35 ms; a tenth above. (To be confirmed by the parent: a gate raised.)
const WORK: [(&str, u64, u64); 11] = [
    ("crowd", 183, 7_300),
    ("work", 216, 216),
    ("lumberjack", 57, 57),
    // G2.9's rim fix (ADR-0005): 176 → 192 at tick 44, its four boulders rolled together in
    // the pit's bottom, the terrain's gradient there now exact (not differences over 1 cm).
    // Its groups' work moved both ways (42 → 46, 66 → 77, 47 → 42 iterations, ticks 41–44),
    // the scene's whole work by 0.4 % (4,402 → 4,418): the work moved among the boulders, the
    // exact gradient slowed nothing. A tenth above.
    ("quarry", 211, 211),
    // G2.0, a standing character's books (ADR-0024): 135 → 137 at tick 877, stones set down by
    // BDF2 where backward Euler redid them before; the scene's redone steps 1,562 → 927 and its
    // whole work 24,354 → 23,486. A tenth above.
    ("toolmaking", 151, 151),
    // G2.8, measured 2026-10-24 (a tenth above): the towers' Newton works little, their
    // factorisations much; the builders' loose poles never rest (ADR-0024, G2.0's open hull
    // contacts).
    ("tower", 6, 6),
    ("collapse", 6, 6),
    ("drop", 427, 427),
    // G2.10, standing on a light body (ADR-0023): 1,537 → 1,031 at tick 5, the third player
    // landing on the first pair of poles where it spawns no longer spinning them. A tenth above.
    ("builders", 1_134, 1_134),
    // G2.10, an impact's budget counting the joints before the step (ADR-0005): every impact
    // in a group with a person's legs had stopped the group dead. Its two builders' first step
    // on their legs at the spawn now lands as they fall: 78–82 → 110 at tick 1. A tenth above.
    // G2.10, first-person placing (2026-10-30, the user's OK): nails take 2 s, not 6, so the
    // builders' nails are made at tick 360, inside CI's 600 ticks (at 600 before, its last).
    // Making them took 129 (the joints made with the stringer less settled); 106 at tick 1
    // with the old times. A tenth above.
    // T05a (2026-12-13), the pack ground surface stamped at world build: the
    // bridge's collapse debris now meets soil (20 MPa) instead of concrete
    // (30 GPa) and the worst tick measured 424 iterations at tick 391
    // (heading 0), against 129 before (142 with the tenth). A tenth above
    // the measurement, as every gate above.
    ("log_bridge", 470, 470),
    // G2.11, the bridge site (ADR-0039), measured 2026-11-14: 618 at tick 0, the site and its
    // nailed footbridge (125 elements) settling, before anyone walks onto it (CI's 150 ticks).
    // Not the scene's worst, and not hidden: a person on the deck took 228,742 in one tick (by
    // hand, `what_the_bridge_costs`), for streams A4 and A6. A tenth above.
    ("bridge_demo", 680, 680),
];

/// Each scene's most work one client's prediction took in a tick at CI's length (Newton
/// iterations, its replays included: `Tick::client_work`), a tenth above what it measured. A
/// game's frame holds its client's work on its main thread (2026-10-28, the user's "30 ms
/// frames" knapping: *toolmaking*'s knapping took a client 120 iterations and 8 ms a tick while
/// the struck cores rocked as bodies before their blows; 6 since they are bodies from their
/// blows on, ADR-0030 amended). Since a client predicts only what its avatar could touch before
/// its next correction (ADR-0025, amended G2.10), *quarry*'s boulders rolling in the pit (468
/// before), *toolmaking*'s hammerstones put down (226) and *work*'s struck crates (238) cost it
/// little. *builders*' poles under the players' feet (1,917 at tick 521) cost it 1,176 at tick
/// 211 since the feet press, walk and balance on a body within what their soles carry (ADR-0023,
/// G2.10; the pole thought slow on the fine terrain was stood on, `poles_probe.rs`). Since an
/// impact's budget counts the joints before the step (ADR-0005, G2.10), an impact in a group
/// with a person's legs or a load in their hands no longer stops the group dead, on the client
/// as on the server: *work*'s 94 → 136 at tick 103 and *log_bridge*'s 156 → 176 at tick 11,
/// a tenth above.
const CLIENT_WORK: [(&str, u64); 11] = [
    ("crowd", 174),
    ("work", 150),
    ("lumberjack", 6),
    ("quarry", 6),
    ("toolmaking", 7),
    ("tower", 0),
    ("collapse", 0),
    ("drop", 5),
    ("builders", 1_294),
    // Its nails made at tick 361 since they take 2 s (2026-10-30, the user's OK): 382, the
    // client predicting the joints made (G2P's, docs/future-improvements.md). G2.11 A5
    // (ADR-0043): the clients were never told the parts had become a structure, and predicted
    // the stringer as the lone plank it had been; told, 393 → 184 at tick 1 (the builders
    // walking up to the bridge's parts). A tenth above.
    ("log_bridge", 203),
    // G2.11, the bridge site (ADR-0039): 4 at tick 38. A tenth above.
    ("bridge_demo", 5),
];

/// The headings each scene is played at for its ensemble (`Play::heading`).
const HEADINGS: u32 = 8;

#[test]
#[ignore = "slow: measures the work ceilings"]
fn measure_the_work_ceilings() {
    for s in &SCENES {
        for k in 0..HEADINGS {
            let heading = f64::from(k) * std::f64::consts::TAU / f64::from(HEADINGS);
            let report = run_turned(s, s.ticks.1, heading, |_, _| {});
            let (tick, most) = report.most_work();
            println!(
                "{} turned {heading:.2}: {most} at tick {tick}; worst {:.2} ms",
                s.name,
                report.percentile_ms(100.0)
            );
        }
        let report = run(s, s.ticks.1);
        let (tick, most) = report.most_work();
        let (client_tick, client) = report.most_client_work();
        println!(
            "{}: a client's prediction {client} at tick {client_tick}",
            s.name
        );
        let (down, up) = report.kbits();
        println!(
            "{}: {most} at tick {tick}; {down:.0} kbit/s down, {up:.1} up; worst {:.2} ms",
            s.name,
            report.percentile_ms(100.0)
        );
    }
}

/// One scene's gates: its work turned to every heading, its clients' work, its bandwidth.
fn keeps_within_its_work_and_its_bandwidth(name: &str) {
    let s = scene(name).expect("the scene");
    // (The steel towers and bridge take minutes a tick in a debug build: their hashes and
    // work are measured in a release build (`creeer_tools play --short --check`, its hashes
    // checked in CI; `cargo test --release` runs these tests with them).
    // *bridge_demo*'s nailed footbridge of 125 elements alike: ADR-0039.)
    if cfg!(debug_assertions) && ["tower", "collapse", "drop", "bridge_demo"].contains(&s.name) {
        return;
    }
    let (_, median, ceiling) = *WORK.iter().find(|w| w.0 == s.name).expect("a gate");
    let mut works = Vec::new();
    // The scene as built (heading 0): what a client's work and the wire are read from.
    let mut as_built = None;
    let headings = if s.turned { HEADINGS } else { 1 };
    for k in 0..headings {
        let heading = f64::from(k) * std::f64::consts::TAU / f64::from(HEADINGS);
        let report = run_turned(s, s.ticks.1, heading, |_, _| {});
        let (tick, most) = report.most_work();
        assert!(
            most <= ceiling,
            "{} turned {heading:.2}: tick {tick} took {most} Newton iterations",
            s.name
        );
        works.push(most);
        as_built.get_or_insert(report);
    }
    works.sort_unstable();
    let n = works.len();
    let middle = (works[(n - 1) / 2] + works[n / 2]) / 2;
    assert!(
        middle <= median,
        "{}: its median member {middle} ({works:?})",
        s.name
    );
    let report = as_built.expect("played as built");
    let (_, client_ceiling) = *CLIENT_WORK.iter().find(|w| w.0 == s.name).expect("a gate");
    let (tick, client) = report.most_client_work();
    assert!(
        client <= client_ceiling,
        "{}: a client's prediction took {client} Newton iterations at tick {tick}",
        s.name
    );
    // plan.md §5: 256 kbit/s to a client, on the wire.
    let (down, up) = report.kbits();
    assert!(
        down <= BYTES_PER_SECOND * 8e-3 * 1.01,
        "{}: {down:.0} kbit/s to a client",
        s.name
    );
    assert!(up <= 64.0, "{}: {up:.0} kbit/s from a client", s.name);
}

/// A test for each scene, so that they run side by side (as one test they took minutes, one
/// after another), and one that no scene is without its test and its ceilings.
macro_rules! each_scene {
    ($($test:ident: $scene:literal),* $(,)?) => {
        mod every_scene_keeps_within_its_work_and_its_bandwidth {
            $(#[test]
            fn $test() {
                super::keeps_within_its_work_and_its_bandwidth($scene);
            })*

            #[test]
            fn no_scene_is_left_out() {
                let tested = [$($scene),*];
                let scenes = super::SCENES.each_ref().map(|s| s.name);
                assert_eq!(tested, scenes, "a scene without its test");
                assert_eq!(scenes.len(), super::WORK.len(), "a scene without a ceiling");
            }
        }
    };
}

each_scene!(
    crowd: "crowd",
    work: "work",
    trees: "lumberjack",
    rocks: "quarry",
    toolmaking: "toolmaking",
    tower: "tower",
    collapse: "collapse",
    drop: "drop",
    builders: "builders",
    log_bridge: "log_bridge",
    bridge_demo: "bridge_demo",
);
