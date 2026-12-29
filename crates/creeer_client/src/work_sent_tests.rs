//! A line told stays drawn until the wood has it, however late that is.

use super::*;
use creeer_sim::solid::MARK_LINE;

const INTO: DVec3 = DVec3::NEG_Z;

fn part(from: f64, to: f64, told: f64) -> Sent {
    let line = (0..=10).map(|k| Gone {
        at: DVec3::X * (from + (to - from) * 0.1 * f64::from(k)),
        wood: true,
    });
    Sent::new(line.collect(), told)
}

fn mark(a: DVec3, b: DVec3) -> Mark {
    let style = MARK_LINE;
    Mark { a, b, style }
}

#[test]
fn a_line_stays_until_the_wood_has_all_of_it() {
    let mut sent = vec![part(0.0, 0.02, 0.0), part(0.02, 0.05, 2.0)];
    // A second and a half on, and an older line crossing it at its very end: it still stands.
    let across = mark(DVec3::new(0.02, -0.03, 0.0), DVec3::new(0.02, 0.03, 0.0));
    forget(&mut sent, &[across], INTO, 90.0);
    assert_eq!(sent.len(), 2);
    // The wood has the first part, grown on into half the second.
    let grown = mark(DVec3::ZERO, DVec3::X * 0.035);
    forget(&mut sent, &[across, grown], INTO, 91.0);
    assert_eq!(sent.len(), 1);
    let whole = mark(DVec3::ZERO, DVec3::X * 0.05);
    forget(&mut sent, &[across, whole], INTO, 92.0);
    assert!(sent.is_empty());
}

#[test]
fn a_line_refused_does_not_stand_for_ever() {
    let mut sent = vec![part(0.0, 0.02, 10.0)];
    forget(&mut sent, &[], INTO, 200.0);
    assert_eq!(sent.len(), 1);
    forget(&mut sent, &[], INTO, 400.0);
    assert!(sent.is_empty());
}

/// A short part going on from a line's end is not that line: let go at once, the tip's last
/// millimetre came and went.
#[test]
fn a_part_shorter_than_a_line_is_wide_stays_too() {
    let mut sent = vec![part(0.02, 0.0205, 0.0)];
    let had = mark(DVec3::ZERO, DVec3::X * 0.02);
    forget(&mut sent, &[had], INTO, 1.0);
    assert_eq!(sent.len(), 1);
    let grown = mark(DVec3::ZERO, DVec3::X * 0.0205);
    forget(&mut sent, &[had, grown], INTO, 5.0);
    assert!(sent.is_empty());
}
