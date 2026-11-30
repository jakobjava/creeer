//! Walking over *bridge_demo*'s footbridge, gated (G2.11 A4; ADR-0042, `creeer_sim`'s
//! `footprint.rs`): its two people, where the scene puts them, walk the deck's whole length to
//! the far bank, back to its middle, stand there 2 s, and on back to the near bank. Its boards
//! are 150 mm wide every 250 mm, both people between its stringers: with one ray under the hips
//! a person stopping over a gap fell through it, struck the deck and broke it (G2.11; in the
//! scene's own script the first turns back on the deck, 4.5 m across, when its time is up).

use super::Play;
use super::bridge_demo::{OVER, bridge, deck};
use super::record::Act;
use super::scenes::{scene, terrain};
use super::work::towards;
use crate::world::people::Person;
use crate::world::site::BridgeSite;
use creeer_math::glam::DVec3;

/// Where each walks, m across from the stand: the far bank, the deck's middle (stood on for
/// 2 s), the near bank.
const LEGS: [f64; 3] = [6.0, 4.0, 1.5];

/// What the walk did: each person's feet over the deck's top while on it (lowest, highest, m),
/// the fastest they rose or fell there (m/s), the legs' most push (body weights), whether
/// they reached the far bank and came back, and were ever down; the most pulled nail (N) and
/// its most share of what pulls it out, and the elements broken.
#[derive(Debug, Default)]
struct Walked {
    feet: Vec<(f64, f64)>,
    fastest: f64,
    push: f64,
    /// Whose, the tick, where (m across) and on which leg of the walk.
    pushed: (usize, u32, f64, usize),
    far_and_back: Vec<(bool, bool)>,
    down: bool,
    pull: f64,
    share: f64,
    broken: usize,
}

/// The deck runs from 2.55 to 5.45 m across from the stand (its boards' edges): the legs' push
/// is taken on all of it, the feet's height and speed on its middle, clear of the steps up
/// onto it from the banks (at a person's 0.42 m/s, 0.2 m up, over half a metre's walk).
const DECK: std::ops::Range<f64> = 2.55..5.45;
const MIDDLE: std::ops::Range<f64> = 3.3..4.7;

fn walk_over() -> Walked {
    let s = scene("bridge_demo").expect("the scene");
    let terrain = terrain();
    let mut play = Play::new((s.build)(terrain.clone()), s.name, s.players, &terrain);
    let site = BridgeSite::of(&play.server.world, 1);
    let first = bridge(&site).expect("the bridge");
    let up = site.middle.normalize();
    let centre = creeer_sim::character::heights().0;
    let people = play.players();
    let mut walked = Walked {
        feet: vec![(f64::MAX, f64::MIN); people],
        far_and_back: vec![(false, false); people],
        ..Walked::default()
    };
    let mut before = vec![DVec3::ZERO; people];
    // Each one's leg of the walk, and the tick it reached the deck's middle on the way back.
    let mut leg = vec![(0, 0); people];
    for tick in 0..OVER + 1500 {
        let acts: Vec<Act> = (0..people)
            .map(|k| {
                let side = if k == 0 { 0.25 } else { -0.25 };
                let (l, stood) = leg[k];
                let standing = l == 1 && stood > 0 && tick < stood + 120;
                if tick < OVER || l == LEGS.len() || standing {
                    Act::default()
                } else {
                    Act::walk(towards(play.avatar(k), site.at(LEGS[l], side), 0.2))
                }
            })
            .collect();
        play.tick(&acts);
        let w = &play.server.world;
        for k in 0..people {
            let id = play.client(k).welcome.as_ref().expect("joined").avatar;
            let b = &w.world.bodies[w.index(id).expect("in the world")].structure;
            let (at, v) = (b.position[0], b.velocity[0]);
            let p = at - site.stand;
            let (across, along) = (p.dot(site.across), p.dot(site.along));
            walked.down |= w.person(id).is_some_and(Person::fallen);
            let (l, stood) = &mut leg[k];
            if *l < LEGS.len() && (across - LEGS[*l]).abs() < 0.3 {
                if *l == 1 && *stood == 0 {
                    *stood = tick;
                } else if *l != 1 || tick >= *stood + 120 {
                    *l += 1;
                }
            }
            walked.far_and_back[k] = (*l > 0, *l == LEGS.len());
            if tick > OVER && DECK.contains(&across) {
                let push = (v - before[k]).dot(up) * 60.0 / 9.806_65 + 1.0;
                if push > walked.push {
                    (walked.push, walked.pushed) = (push, (k, tick, across, *l));
                }
            }
            if tick > OVER && MIDDLE.contains(&across) {
                let feet = (at - up * centre - deck(w, &site, across, along)).dot(up);
                let (low, high) = &mut walked.feet[k];
                (*low, *high) = (low.min(feet), high.max(feet));
                walked.fastest = walked.fastest.max(v.dot(up).abs());
            }
            before[k] = v;
        }
        if leg.iter().all(|l| l.0 == LEGS.len()) {
            break;
        }
        if let Some(i) = w.index(first) {
            let st = &w.world.bodies[i].structure;
            for c in st.carried().iter().filter(|c| c.joint) {
                walked.pull = walked.pull.max(c.along);
                walked.share = walked.share.max(c.share);
            }
            walked.broken = st.elements_broken();
        }
    }
    walked.broken += play.server.world.inspection(false).failures.len();
    walked
}

/// Two people walk the footbridge's whole length and back, standing 2 s on its middle: nobody
/// down, every nail and member holding; on its middle nobody's feet more than 4 cm off the
/// deck's top as laid (it bends under them), rising or falling at under 0.3 m/s; the legs
/// pressing at most 1.7 body weights on all of it (people's footfalls 1.1–1.5; stepping onto a
/// deck from the ground, 1.51 measured).
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release builds only (ADR-0039: the bridge takes seconds a tick in a debug build)"
)]
fn two_people_walk_the_footbridge_and_back() {
    let walked = walk_over();
    eprintln!("{walked:?}");
    assert!(
        walked.far_and_back.iter().all(|&(f, b)| f && b),
        "{walked:?}"
    );
    assert!(!walked.down, "somebody fell: {walked:?}");
    assert_eq!(walked.broken, 0, "{walked:?}");
    for (low, high) in &walked.feet {
        assert!(
            *low > -0.04 && *high < 0.04,
            "the feet {low:.3}–{high:.3} m"
        );
    }
    assert!(walked.fastest < 0.3, "{:.2} m/s", walked.fastest);
    assert!(walked.push < 1.7, "{:.2} body weights", walked.push);
}
