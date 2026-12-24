//! Shavings (ADR-0130): as thick as the wood lets them be, off only where the edge went, and
//! nothing lost or made of it.

use super::*;
use crate::items::Edge;
use crate::solid::codec::SolidSpec;
use crate::solid::work::shaving;
use crate::solid::{MARK_LINE, SolidBase};

/// The board of `one_board`: its sawn end, 22 x 120 mm, faces +x; the grain runs along x.
fn board() -> SolidBody {
    SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.011, 0.06),
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        420.0,
        Some(DVec3::X),
    )
}

/// An edge standing across the end, gone from `z0` to `z1` along it, `deep` deep.
fn pass(z0: f64, z1: f64, deep: f64) -> Shaved {
    Shaved {
        from: DVec3::new(0.15, 0.0, z0),
        to: DVec3::new(0.15, 0.0, z1),
        half: DVec3::Y * 0.012,
        depth: deep,
    }
}

fn law() -> creeer_materials::MatterLaw {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data"));
    let data = creeer_data::Data::open(root, &[]).expect("the packs");
    let d = crate::items::kit::Densities::from_data(&data).expect("materials");
    d.law_for_solid(&board()).expect("spruce")
}

const KNIFE: Edge = Edge {
    angle: 0.35,
    length: 0.09,
    radius: 1e-5,
};

#[test]
fn a_shaving_is_as_thick_as_the_wood_lets_it_be() {
    let (solid, law) = (board(), law());
    let thick = |normal: DVec3, force: f64, engaged: f64, slice: f64| {
        shaving(&solid, &law, &KNIFE, normal, (force, engaged), slice, 0.3).unwrap_or(0.0)
    };
    let (end, face) = (DVec3::X, DVec3::Y);
    println!(
        "end 22 mm: {:.3} mm, sliced {:.3}; 60 mm: {:.3}, sliced {:.3}; face 90 mm: {:.3}",
        thick(end, 200.0, 0.022, 0.0) * 1e3,
        thick(end, 200.0, 0.022, 1.0) * 1e3,
        thick(end, 200.0, 0.060, 0.0) * 1e3,
        thick(end, 200.0, 0.060, 1.0) * 1e3,
        thick(face, 200.0, 0.090, 0.0) * 1e3,
    );
    // A hand pares end grain as wide as the board is thick, not as wide as the blade is long.
    assert!((1e-5..4e-4).contains(&thick(end, 200.0, 0.022, 0.0)));
    assert!(thick(end, 200.0, 0.090, 0.0) <= 0.0);
    // Drawn along itself it goes easier; along the grain easier still.
    assert!(thick(end, 200.0, 0.022, 1.0) > 1.2 * thick(end, 200.0, 0.022, 0.0));
    assert!(thick(face, 200.0, 0.060, 0.0) > thick(end, 200.0, 0.060, 0.0));
    // Twice the push, a thicker one; none, none.
    assert!(thick(face, 100.0, 0.090, 0.0) < thick(face, 200.0, 0.090, 0.0));
    assert!(thick(face, 0.0, 0.090, 0.0) <= 0.0);
}

/// One stroke over half the end leaves the other half as it was; the end comes down when all of
/// it was gone over, by what is off everywhere, with no crumbs.
#[test]
fn the_end_comes_down_when_all_of_it_was_gone_over() {
    let mut b = board();
    let (whole, deep) = (b.volume(), 1e-4);
    assert!(b.shave(pass(0.07, 0.0, deep)));
    assert!(b.settle_shaved(DVec3::X, DVec3::X * 0.15) <= 0.0);
    assert_eq!(b.volume().to_bits(), whole.to_bits(), "half gone over");
    // (On from there, as a hand does it bit by bit.)
    for k in 0..7 {
        let z = -0.01 * f64::from(k);
        assert!(b.shave(pass(z, z - 0.01, deep)));
    }
    assert_eq!(b.shaved.len(), 1, "one stroke, one strip");
    let gone = b.settle_shaved(DVec3::X, DVec3::X * 0.15);
    let layer = deep * 0.022 * 0.12;
    assert!((gone - layer).abs() < 1e-6 * layer, "{gone} of {layer}");
    assert!((b.volume() + gone - whole).abs() < 1e-15);
    assert_eq!(b.cells().len(), 1);
    let (_, hi) = b.bounds().expect("a board");
    assert!((hi.x - (0.15 - deep)).abs() < 1e-12);
    // It is clean there still, and nothing more is owed.
    assert_eq!(b.shaved.len(), 1);
    assert!(b.shaved[0].depth <= 1e-12 && (b.shaved[0].to.x - hi.x).abs() < 1e-12);
}

/// Gone over again and again it stays one clean face, however many strokes it took.
#[test]
fn many_layers_leave_one_clean_face() {
    let mut b = board();
    for k in 0..200 {
        let x = b.bounds().expect("a board").1.x;
        let mut s = pass(0.07, -0.07, 5e-5 + 1e-6 * f64::from(k % 7));
        (s.from.x, s.to.x) = (x, x);
        assert!(b.shave(s));
        assert!(b.settle_shaved(DVec3::X, DVec3::X * x) > 0.0);
    }
    assert!(b.shaved.len() <= 2, "{} strips", b.shaved.len());
    assert_eq!(b.cells().len(), 1);
    let gone = 0.15 - b.bounds().expect("a board").1.x;
    assert!((0.010..0.0115).contains(&gone), "{gone}");
}

/// A place worked by itself becomes a hollow there, its neighbours untouched.
#[test]
fn a_place_worked_deep_is_hollowed_there_only() {
    let mut b = board();
    let (whole, up) = (b.volume(), DVec3::Y * 0.011);
    let strip = |deep| Shaved {
        from: up + DVec3::X * -0.05,
        to: up + DVec3::X * 0.05,
        half: DVec3::Z * 0.02,
        depth: deep,
    };
    let mut gone = 0.0;
    for _ in 0..12 {
        // (Separate strokes: the button let go between them.)
        assert!(b.shave(strip(2e-4)));
        gone += b.settle_shaved(DVec3::Y, up);
    }
    assert!(gone > 0.0, "never hollowed");
    assert!((b.volume() + gone - whole).abs() < 1e-12);
    let down = |x: f64, z: f64| {
        let from = DVec3::new(x, 0.1, z);
        b.raycast(from, -DVec3::Y, 0.2).expect("wood").point.y
    };
    assert!(down(0.0, 0.0) < 0.011 - 5e-4);
    for (x, z) in [(0.06, 0.0), (-0.06, 0.0), (0.0, 0.03), (0.0, -0.03)] {
        assert!((down(x, z) - 0.011).abs() < 1e-9, "{x} {z}");
    }
}

#[test]
fn shavings_are_kept_sent_and_go_with_their_wood() {
    let mut b = board();
    assert!(b.lay_mark(
        DVec3::new(0.15, -0.01, 0.0),
        DVec3::new(0.15, 0.01, 0.0),
        MARK_LINE
    ));
    assert!(b.shave(pass(0.05, 0.02, 1e-4)));
    let mut w = Writer::new();
    w.put(&b.spec());
    let bytes = w.finish();
    let spec: SolidSpec = Reader::new(&bytes).get().expect("decodes");
    assert_eq!(SolidBody::from_spec(spec), b);
    // Older bytes know of none.
    let old: Result<SolidSpec, _> = Reader::versioned(&bytes[..bytes.len() - 81], 39).get();
    assert!(old.expect("an older spec").shaved.is_empty());
    // The board comes to a new middle: the strip with it.
    b.translate_cells(DVec3::X);
    assert!((b.shaved[0].from.x - 1.15).abs() < 1e-12);
    // The whole end shaved, the line drawn on it is gone.
    assert!(b.shave(Shaved {
        from: DVec3::new(1.15, 0.0, 0.07),
        to: DVec3::new(1.15, 0.0, -0.07),
        half: DVec3::Y * 0.012,
        depth: 1e-4,
    }));
    assert!(b.settle_shaved(DVec3::X, DVec3::X * 1.15) > 0.0);
    assert!(b.marks.is_empty());
}

#[test]
fn no_shaving_is_taken_that_is_none() {
    let mut b = board();
    let nan = f64::NAN;
    assert!(!b.shave(pass(0.05, 0.05, 1e-4)));
    assert!(!b.shave(pass(0.05, 0.02, 0.0)));
    assert!(!b.shave(pass(0.05, nan, 1e-4)));
    assert!(!b.shave(pass(0.05, 0.02, nan)));
    assert!(b.shaved.is_empty());
}

/// Worked deep all but a lip at the edge, nothing comes off the board and it stays one piece.
#[test]
fn a_lip_left_standing_does_not_part_the_board() {
    let mut b = board();
    let whole = b.volume();
    let mut gone = 0.0;
    for _ in 0..12 {
        assert!(b.shave(pass(0.07, -0.05, 3e-4)));
        gone += b.settle_shaved(DVec3::X, DVec3::X * 0.15);
        assert_eq!(b.components_with_law(None).len(), 1);
    }
    assert!((b.volume() + gone - whole).abs() < 1e-12);
}
