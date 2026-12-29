//! A piece is taken out of the vice, turned and put back, over and over (ADR-0149).

use super::*;

/// Each time: where they look with it out before the vice, for how long they have looked back at the
/// jaws as they turn it, and by how many notches.
const ROUNDS: [([f64; 3], f64, f64); 6] = [
    ([0.05, 1.25, -0.75], 0.94, 3.0),
    ([0.18, 1.25, -0.75], 0.36, -4.0),
    ([-0.08, 1.25, -0.75], 1.45, -2.0),
    ([0.12, 1.25, -0.75], 0.33, 6.0),
    ([0.00, 1.25, -0.75], 0.55, 3.0),
    ([0.15, 1.25, -0.75], 0.76, -5.0),
];
/// No hand brings it faster than this (m/s), and the jaw stays where it is but for this (m).
const PACE: f64 = 3.0;
const STILL: f64 = 5e-4;

/// Out of the vice, turned and put back, a piece is brought no faster than hands do and leaves the
/// bench where it is. (Past the bench's end it was dragged and flung through its corner, caught on a
/// screw it was pulled at with 287 N: the bench shook, its vice came off and nothing went in any more.
/// The user, 2026-12-29: "i just took the piece out to rotate it differently ... and it just bugged".)
#[test]
fn a_piece_taken_out_of_the_vice_turned_and_put_back_leaves_the_bench_alone() {
    let mut p = Player::joined();
    p.takes(BLANK);
    p.goes = Some(BEFORE_IT);
    p.looks(BLANK, 1.8);
    p.view.grab_or_drop(&p.camera(JAW));
    p.looks(JAW, 2.5);
    let items = &p.view.session.connection.items;
    let jaw = (items.iter()).find_map(|(id, l)| l.jaws.is_some().then_some(*id));
    let jaw = jaw.expect("a vice");
    let (home, load) = (p.lies(jaw), p.view.session.connection.own_load());
    let load = load.expect("the blank in hand");
    let mut fastest = 0.0_f64;
    for (out, when, notches) in ROUNDS {
        let looks = [(out, 0.9), (JAW, when), (JAW, 1.0)];
        for (k, (to, secs)) in looks.into_iter().enumerate() {
            if k == 2 {
                p.view.holding.turns_round(notches);
            }
            let (began, mut was) = (Instant::now(), (p.lies(load), Instant::now()));
            while began.elapsed().as_secs_f64() < secs {
                p.looks(to, 0.1);
                let now = (p.lies(load), Instant::now());
                let took = (now.1 - was.1).as_secs_f64();
                fastest = fastest.max((now.0 - was.0).length() / took);
                was = now;
                let off = (p.lies(jaw) - home).length();
                assert!(
                    off < STILL,
                    "{notches} notches at {when} s: the jaw is {off} m off"
                );
            }
        }
    }
    println!("at most {fastest:.2} m/s");
    assert!(fastest < PACE, "it flies at {fastest} m/s");
}
