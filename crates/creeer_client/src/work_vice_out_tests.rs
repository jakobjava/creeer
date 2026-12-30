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

/// Over the vice with G held, R turns it over about the way along the jaws: its other side to the
/// jaw, its lower end up; again, and it is back. So let go it is clamped, the bench not stirred.
/// (Only the wheel turned it, round one way: "a simple flip would be enough"; the user, 2026-12-30.)
#[test]
fn over_the_vice_a_piece_is_flipped_with_r() {
    let mut p = Player::joined();
    p.takes(BLANK);
    p.goes = Some(BEFORE_IT);
    p.looks(BLANK, 1.8);
    p.view.grab_or_drop(&p.camera(JAW));
    p.looks(JAW, 2.5);
    let items = &p.view.session.connection.items;
    let jaw = (items.iter()).find_map(|(id, l)| l.jaws.is_some().then_some(*id));
    let jaw = jaw.expect("a vice");
    let load = p.view.session.connection.own_load().expect("the blank");
    let home = p.lies(jaw);
    let lies = |p: &Player| p.view.session.connection.poses()[&load].orientation;
    let along = p.site.east;
    let mut was = lies(&p);
    for k in 0..3 {
        assert!(p.view.holding.may_turn_over());
        assert!(
            p.view
                .holding
                .key(crate::bindings::Action::StandOrLay, true)
        );
        for _ in 0..25 {
            p.looks(JAW, 0.1);
            let off = (p.lies(jaw) - home).length();
            assert!(off < STILL, "flip {k}: the jaw is {off} m off");
        }
        let over = DQuat::from_axis_angle(along, std::f64::consts::PI) * was;
        let off = lies(&p).angle_between(over);
        println!("flip {k}: {off:.4} rad off");
        assert!(off < 0.03, "flip {k}: {off} rad off");
        was = lies(&p);
    }
    p.view.holding.release_placing();
    p.looks(JAW, 2.0);
    let c = &p.view.session.connection;
    assert_eq!(c.own_load(), None, "still held");
    let (off, stood) = (lies(&p).angle_between(was), p.lies(load));
    assert!(off < 0.02, "{off} rad off");
    assert!(stood.y > TOP - 0.02 && stood.y < TOP + 0.12, "{stood}");
}
