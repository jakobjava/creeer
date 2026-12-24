//! A shaved face as it is drawn: every place at its true depth, none twice, none left out.

use super::*;
use creeer_math::glam::DQuat;
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};

const HALF: DVec3 = DVec3::new(0.2, 0.011, 0.045);

fn board() -> SolidBody {
    SolidBody::from_base(
        SolidBase::Box {
            half: HALF,
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        450.0,
        Some(DVec3::X),
    )
}

/// A strip on the top, its middle at (`x`, `z`), turned by `turn`.
fn strip(x: f64, z: f64, turn: f64, depth: f64) -> Shaved {
    let round = DQuat::from_rotation_y(turn);
    let at = DVec3::new(x, HALF.y, z);
    Shaved {
        from: at - round * DVec3::X * 0.04,
        to: at + round * DVec3::X * 0.04,
        half: round * DVec3::Z * 0.02,
        depth,
    }
}

fn top(b: &SolidBody) -> Vec<Piece> {
    let cells = b.cells();
    let cell = &cells[0];
    let face = (cell.faces.iter())
        .find(|f| f.normal.y > 0.99)
        .expect("a top");
    pieces(cell, face, &on_face(&b.shaved, face), false)
}

#[test]
fn every_place_is_drawn_once_at_its_true_depth() {
    let mut b = board();
    b.shaved = vec![
        strip(0.0, 0.0, 0.0, 3e-4),
        strip(0.03, 0.01, 0.4, 9e-4),
        strip(-0.02, -0.03, -0.3, 6e-4),
        // Over the board's end and edge, and one hidden under another.
        strip(0.19, 0.04, 0.7, 5e-4),
        strip(0.0, 0.0, 0.0, 1e-4),
    ];
    let pieces = top(&b);
    let up = DVec3::Y;
    // (The first is what lies behind them.)
    let flat: Vec<&Piece> = (pieces.iter().skip(1))
        .filter(|p| p.normal.dot(up) > 0.99)
        .collect();
    let whole: f64 = flat.iter().map(|p| area(&p.ring).dot(up)).sum();
    assert!((whole - 0.4 * 0.09).abs() < 1e-7, "{whole}");
    for i in 0..60 {
        for j in 0..23 {
            let p = DVec3::new(
                -0.1987 + 0.0067 * f64::from(i),
                HALF.y,
                -0.0443 + 0.0039 * f64::from(j),
            );
            let here: Vec<&&Piece> = flat
                .iter()
                .filter(|f| holds(&sides(&f.ring, up), p))
                .collect();
            let off = b.off_at(p, up, HALF.y);
            assert_eq!(here.len(), 1, "{p}");
            assert!((HALF.y - here[0].ring[0].y - off).abs() < 1e-9, "{p}");
            assert_eq!(here[0].fresh, off > 0.0, "{p}");
        }
    }
}

/// About a place shaved by itself there are walls all round, as high as it is deep, facing it.
#[test]
fn a_floor_has_walls_up_to_what_stands_beside_it() {
    let mut b = board();
    b.shaved = vec![strip(0.0, 0.0, 0.0, 8e-4)];
    let walls = |b: &SolidBody| -> Vec<Piece> {
        (top(b).into_iter())
            .filter(|p| p.normal.y.abs() < 0.01)
            .collect()
    };
    let high = |w: &[Piece]| w.iter().map(|p| area(&p.ring).length()).sum::<f64>();
    let w = walls(&b);
    assert_eq!(w.len(), 4);
    assert!((high(&w) - 8e-4 * 0.24).abs() < 1e-9);
    for p in &w {
        assert!(area(&p.ring).dot(p.normal) > 0.0, "seen from inside");
        assert!((DVec3::Y * HALF.y - p.ring[0]).dot(p.normal) > 0.0);
    }
    // Another half over it, half as deep: only what differs stands between them.
    b.shaved.push(strip(0.04, 0.0, 0.0, 4e-4));
    // (The deeper one's end and two sides, its other end; the other's two sides and end.)
    let least = 8e-4 * (0.04 + 0.16) + 4e-4 * 0.04 + 4e-4 * (0.08 + 0.04);
    let all = high(&walls(&b));
    assert!((all - least).abs() < 1e-9, "{all} {least}");
}

/// What is gone over all over is one face again, and drawn as fresh wood all over.
#[test]
fn the_fresh_wood_stays_fresh_when_the_layer_is_off() {
    let mut b = board();
    let up = DVec3::Y * HALF.y;
    let over = Shaved {
        from: up - DVec3::X * 0.21,
        to: up + DVec3::X * 0.21,
        half: DVec3::Z * 0.05,
        depth: 3e-4,
    };
    assert!(b.shave(over));
    let before = top(&b);
    assert!(b.settle_shaved(DVec3::Y, up) > 0.0);
    let after = top(&b);
    let seen = |p: &[Piece]| {
        let top = p.iter().skip(1).find(|p| p.normal.y > 0.99);
        top.map(|p| (p.ring[0].y, p.fresh)).expect("a top")
    };
    let ((y0, f0), (y1, f1)) = (seen(&before), seen(&after));
    assert!((y0 - y1).abs() < 1e-9 && f0 && f1);
}

/// A face gone over by strokes every which way, as many as a solid keeps: still
/// whole, in no more pieces than are drawn anew within a frame's share (5 ms).
#[test]
fn as_many_strokes_as_are_kept_are_drawn_in_time() {
    let mut b = board();
    for k in 0..creeer_sim::solid::MAX_SHAVED {
        #[allow(clippy::cast_precision_loss)]
        let k = k as f64;
        let share = |by: f64| (k * by).fract();
        let (x, z) = (0.36 * share(0.618) - 0.18, 0.08 * share(0.414) - 0.04);
        let deep = 1e-4 + 1e-3 * share(0.732);
        assert!(b.shave(strip(x, z, 0.8 * share(0.271) - 0.4, deep)));
    }
    let mut took = Vec::new();
    let mut whole = 0.0;
    let mut many = 0;
    for _ in 0..5 {
        let began = std::time::Instant::now();
        let pieces = top(&b);
        took.push(began.elapsed().as_secs_f64() * 1e3);
        many = pieces.len();
        whole = (pieces.iter().skip(1))
            .filter(|p| p.normal.y > 0.99)
            .map(|p| area(&p.ring).y)
            .sum();
    }
    took.sort_by(f64::total_cmp);
    println!(
        "{} strips: {many} pieces in {:.2} ms",
        b.shaved.len(),
        took[2]
    );
    assert!((whole - 0.4 * 0.09).abs() < 1e-5, "{whole}");
    // (What it costs goes by them; the time itself hangs on what else the machine does.)
    assert!(many < 2500, "{many}");
}
