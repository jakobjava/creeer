//! What goes into a vice goes as hands bring it: before the jaws, over them, in.

use super::*;
use creeer_sim::reach;

const UP: DVec3 = DVec3::Y;
const DT: f64 = 1.0 / 60.0;

/// A blank 32 cm square and 22 mm thick, in 14 cm deep: its place, upright, its face to the front.
fn place() -> InVice {
    InVice {
        on: DVec3::ZERO,
        spot: DVec3::new(0.1, 0.92, -0.295),
        turn: DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2),
        out: DVec3::NEG_Z,
        deep: 0.14,
        front: 0.06,
    }
}

const HALF: DVec3 = DVec3::new(0.16, 0.011, 0.16);

fn sides() -> Rests {
    let corner = |k: u32| {
        let side = |b: u32| if k & b == 0 { -1.0 } else { 1.0 };
        HALF * DVec3::new(side(1), side(2), side(4))
    };
    Rests::of(&(0..8).map(corner).collect::<Vec<_>>())
}

/// How far it reaches along `way` from its middle, turned `turn`.
fn reaches(turn: DQuat, way: DVec3) -> f64 {
    let along = |n: DVec3| (turn * n).dot(way).abs();
    HALF.x * along(DVec3::X) + HALF.y * along(DVec3::Y) + HALF.z * along(DVec3::Z)
}

/// It follows the hold with nothing in its way, from `at`, turned `turn`: each frame of it.
fn goes(s: &mut AtVice, into: Option<InVice>, from: (DVec3, DQuat)) -> Vec<(DVec3, DQuat)> {
    let mut all = vec![from];
    for _ in 0..240 {
        let Some(held) = s.goes(into, &sides(), all[all.len() - 1], (DVec3::ZERO, UP), DT) else {
            break;
        };
        all.push(held);
    }
    all
}

#[test]
fn it_goes_over_the_jaws_upright_and_down_between_them_at_the_pace_of_hands() {
    let v = place();
    // Held flat before the chest, hanging low before the bench, and low right at the jaw.
    for at in [
        DVec3::new(-0.1, 1.2, -0.75),
        DVec3::new(0.0, 0.7, -0.8),
        DVec3::new(0.0, 0.6, -0.5),
    ] {
        let way = goes(&mut AtVice::default(), Some(v), (at, DQuat::IDENTITY));
        let last = way[way.len() - 1];
        assert!((last.0 - v.spot).length() < 1e-3, "ends at {}", last.0);
        assert!(last.1.angle_between(v.turn) < 1e-3);
        for (k, two) in way.windows(2).enumerate() {
            let (was, is) = (two[0], two[1]);
            let fast = (is.0 - was.0).length() / DT;
            assert!(fast < 1.3, "{fast:.1} m/s in frame {k}");
            // Over the jaws' top wherever any of it is over them, or square between them.
            let top = v.spot.y - reaches(v.turn, UP) + v.deep;
            let low = is.0.y - reaches(is.1, UP) - top;
            let near = (is.0 - v.spot).dot(v.out).abs() < v.front + reaches(is.1, v.out);
            let square = (is.0 - v.spot).dot(v.out).abs() < 2.0 * IN_LINE
                && is.1.angle_between(v.turn) < 2.0 * SQUARE;
            // (Hanging before them so low already, it is drawn back, not up against the jaw.)
            let went = is.0 - was.0;
            let back = went.dot(UP) < 1e-9 && went.dot(v.out) > 0.0;
            assert!(
                !near || square || low > 0.0 || back,
                "frame {k}: {low:.3} m"
            );
        }
        let t = way
            .iter()
            .position(|p| (p.0 - v.spot).length() < 0.012)
            .expect("it gets there");
        assert!(
            f64::from(u32::try_from(t).unwrap()) * DT < 2.0,
            "{t} frames"
        );
    }
}

#[test]
fn aimed_elsewhere_it_comes_up_out_of_the_jaws_first() {
    let v = place();
    let mut s = AtVice::default();
    goes(&mut s, Some(v), (v.spot, v.turn));
    let way = goes(&mut s, None, (v.spot, v.turn));
    assert!(
        way.iter()
            .all(|p| (p.0 - v.spot).reject_from(UP).length() < 1e-6)
    );
    let last = way[way.len() - 1].0;
    assert!(
        (last - v.spot).dot(UP) > v.deep - 2.0 * IN,
        "left at {last}"
    );
    assert!(way.len() < 100, "and is let go to go on as anything does");
}

#[test]
fn what_stops_it_is_not_pressed() {
    let v = place();
    let at = (DVec3::new(0.1, 1.3, -0.6), DQuat::IDENTITY);
    let mut s = AtVice::default();
    for _ in 0..200 {
        let held = s.goes(Some(v), &sides(), at, (DVec3::ZERO, UP), DT);
        let held = held.expect("it goes");
        assert!((held.0 - at.0).length() < AHEAD + 1e-9);
    }
}

/// Whatever of the bench the crosshair is on, a board's top or its side in the gap to the next, it is
/// aimed there. (On such a side something seemed to be over it: it was drawn in towards the player,
/// to the vice; and that being full, it stayed in the hand when G was let go.)
#[test]
fn aimed_into_a_gap_between_boards_it_is_meant_there() {
    let (mut view, site, _) =
        crate::board_site::view(crate::board_site::Lies::Board).expect("the board");
    let still = (DVec3::ZERO, false, DVec3::ZERO);
    for _ in 0..300 {
        view.session.update(0.01, still);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let c = &view.session.connection;
    let me = c.avatar().expect("joined").position;
    let eye = reach::eye(me, me.normalize());
    let (mut seen, mut worst) = (0, 0.0_f64);
    for k in -200..=200 {
        let at = site.at(f64::from(k) * 1.5e-3, 0.9, -0.12);
        if !reach::within(me, me.normalize(), at) {
            continue;
        }
        let way = (at - eye).normalize();
        let aimed = super::super::round::aimed(c, (eye, way), (DQuat::IDENTITY, &Rests::default()));
        let off = aimed.map_or(f64::MAX, |a| a.angle_between(way));
        (seen, worst) = (seen + 1, worst.max(off));
    }
    println!("{seen} places, {worst:.3} rad off at most");
    assert!(seen > 100 && worst < 0.03, "{seen} places, {worst} rad off");
}
