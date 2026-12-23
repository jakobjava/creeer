//! The keys, wheel and mouse on what the hands hold, without a server.

use super::super::*;
use super::*;
use creeer_net::entity::EntityId;

fn held() -> Holding {
    Holding {
        load: Some(EntityId(5)),
        ..Holding::default()
    }
}

#[test]
fn nothing_held_takes_no_keys_wheel_or_mouse() {
    let mut h = Holding::default();
    assert!(!h.key(Action::Turn, true) && !h.key(Action::StandOrLay, true));
    assert!(!h.key(Action::Roll, true) && !h.key(Action::Brace, true));
    assert!(!h.wheel(1.0));
    assert_eq!(h.mouse((10.0, 0.0)), (false, 1.0));
}

#[test]
fn r_queues_stand_or_lay_and_z_rolls_a_quarter_turn() {
    let mut h = held();
    assert!(h.key(Action::StandOrLay, true));
    assert!(h.pending_stand_or_lay);
    assert!(h.key(Action::Roll, true));
    assert!((h.pending_roll - FRAC_PI_2).abs() < 1e-12);
}

#[test]
fn wheel_moves_distance_closer_and_farther_or_rolls_with_q() {
    let mut h = held();
    let start = h.distance();
    // In, it is by the body already; the first notch away holds it out (ADR-0128), the next
    // ones move it.
    assert!(h.wheel(-1.0) && !h.held_out());
    assert!(h.wheel(1.0) && h.held_out());
    assert!((h.distance() - start).abs() < 1e-12);
    assert!(h.wheel(1.0));
    assert!((h.distance() - (start + DIST_NOTCH)).abs() < 1e-12);
    h.key(Action::Fine, true);
    assert!(h.wheel(1.0));
    assert!((h.distance() - (start + DIST_NOTCH * (1.0 + FINE))).abs() < 1e-12);
    assert_eq!(h.mouse((0.0, 0.0)), (false, FINE));
    // Q + wheel rolls smoothly without changing distance.
    let dist_before_roll = h.distance();
    h.key(Action::Turn, true);
    assert!(h.wheel(2.0));
    assert!((h.distance() - dist_before_roll).abs() < 1e-12);
    assert!((h.pending_roll - 2.0 * ROLL_NOTCH * FINE).abs() < 1e-12);
    // Bounds respected.
    h.key(Action::Turn, false);
    h.key(Action::Fine, false);
    for _ in 0..100 {
        h.wheel(-1.0);
    }
    assert!((h.distance() - MIN_HOLD_DIST).abs() < 1e-12);
    for _ in 0..100 {
        h.wheel(1.0);
    }
    assert!((h.distance() - reach::PLACING).abs() < 1e-12);
}

#[test]
fn h_toggles_brace_and_frees_mouse() {
    let mut h = held();
    h.key(Action::Turn, true);
    assert_eq!(h.mouse((50.0, -25.0)), (true, 1.0));
    assert!((h.pending_yaw - 50.0 * PER_PIXEL).abs() < 1e-12);
    assert!((h.pending_pitch + 25.0 * PER_PIXEL).abs() < 1e-12);
    // Braced: mouse is free to aim at crossings, even if Q is pressed.
    assert!(h.key(Action::Brace, true));
    assert!(h.braced());
    assert_eq!(h.mouse((50.0, 0.0)), (false, 1.0));
    assert!(h.key(Action::Brace, true));
    assert!(!h.braced() && h.resync);
}

#[test]
fn q_let_go_of_with_nothing_held_does_not_stick_for_next_part() {
    let mut h = held();
    h.key(Action::Turn, true);
    h.load = None;
    assert!(!h.key(Action::Turn, false));
    h.load = Some(EntityId(6));
    assert_eq!(h.mouse((10.0, 0.0)), (false, 1.0));
}
