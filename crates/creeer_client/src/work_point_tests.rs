//! What is told of a line being drawn: as few parts as lie on the way the point went.

use super::*;

fn gone(way: impl Iterator<Item = DVec3>) -> Vec<Gone> {
    way.map(|at| Gone {
        at,
        told: f64::INFINITY,
        wood: true,
    })
    .collect()
}

/// The parts told of `line`: where each ends.
fn told(line: &[Gone]) -> Vec<usize> {
    let mut ends = vec![0];
    while ends[ends.len() - 1] + 1 < line.len() {
        ends.push(straight(line, ends[ends.len() - 1]));
    }
    ends
}

#[test]
fn a_straight_line_is_told_at_once_and_a_curve_as_it_goes() {
    let line = gone((0..100).map(|k| DVec3::X * 0.001 * f64::from(k)));
    assert_eq!(told(&line), [0, 99]);
    let round = |k: i32| {
        let (sin, cos) = creeer_math::det::sin_cos(0.02 * f64::from(k));
        DVec3::new(cos, 0.0, sin) * 0.03
    };
    let line = gone((0..150).map(round));
    let ends = told(&line);
    for (from, to) in ends.iter().zip(&ends[1..]) {
        for g in &line[*from..=*to] {
            let off = off(g.at, line[*from].at, line[*to].at);
            assert!(off <= OFF_WAY + 1e-12, "{off} m off its way");
        }
    }
    println!("{} places told in {} parts", line.len(), ends.len() - 1);
    assert!(ends.len() < 30, "{} parts", ends.len());
}

/// There and back over itself is not one part that goes nowhere.
#[test]
fn a_line_drawn_back_over_itself_is_told_to_its_far_end() {
    let there = (0..20).chain((0..19).rev());
    let line = gone(there.map(|k| DVec3::X * 0.001 * f64::from(k)));
    assert_eq!(told(&line)[1], 19);
}

/// The tool leans over to the player's right and toward them, its tip in the wood.
#[test]
fn its_handle_leans_to_the_hand() {
    for (into, facing) in [(DVec3::NEG_Y, DVec3::Z), (DVec3::Z, DVec3::Y)] {
        let right = facing.cross(-into);
        let way = point_turn(DVec3::X, into, facing) * DVec3::X;
        assert!(way.dot(into) > 0.7 && way.dot(right) < -0.4 && way.dot(facing) > 0.4);
    }
}
