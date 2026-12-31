//! A cog as a player really cuts it (ADR-0100): a square blank, its gaps sawn out between the
//! flanks, each a little aslant and not quite as deep as the next, its corners and its rim sawn off,
//! and its hole bored, first or last. For the tests, and to try a shaft with (`one_board.rs`):
//! staged, as a player leaves it after an hour's work.

use creeer_math::det;
use creeer_math::glam::DVec3;
use creeer_sim::solid::{FaceSurface, PlaneExtent, SolidBase, SolidBody, SolidCut};
use std::f64::consts::{PI, TAU};

/// When its hole is bored, and how: all at once before the teeth, or after them; or after them bite
/// by bite, as a brace does it (ADR-0157).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bored {
    First,
    Last,
    Bites,
}

/// What is drawn on the blank (m).
#[derive(Clone, Copy, Debug)]
pub struct Drawn {
    pub teeth: u32,
    /// How far out its gaps' floors are, and its teeth's ends.
    pub root: f64,
    pub tip: f64,
    /// Half a tooth at its root (rad).
    pub half: f64,
    pub bore: f64,
    /// So far the hole's middle is off the cog's.
    pub off: f64,
}

/// How thick it is (m).
pub const THICK: f64 = 0.022;

/// Of twelve teeth, and of eight.
pub const TWELVE: Drawn = Drawn {
    teeth: 12,
    root: 0.103,
    tip: 0.137,
    half: 0.115,
    bore: 0.0125,
    off: 0.0,
};

pub const EIGHT: Drawn = Drawn {
    teeth: 8,
    root: 0.063,
    tip: 0.097,
    half: 0.18,
    ..TWELVE
};

/// How far a hand is off: each gap aslant by up to 1.5 degrees, its floor and the rim by 1 mm.
fn hand(seed: u32, k: u32) -> f64 {
    let x = det::sin(f64::from(seed) * 12.9898 + f64::from(k) * 78.233) * 43758.5453;
    2.0 * (x - x.floor()) - 1.0
}

fn bore(solid: &mut SolidBody, at: f64, radius: f64, bites: u32) {
    let deep = (THICK + 0.002) / f64::from(bites);
    for b in 0..bites {
        solid.apply(SolidCut::Bore {
            point: DVec3::new(at, 0.0, 0.5 * THICK - deep * f64::from(b)),
            axis: DVec3::NEG_Z,
            radius,
            depth: deep,
            sides: 16,
            surface: FaceSurface::Split,
        });
    }
}

/// A saw's cut in a cog in the plane z = 0: all between `from` and `to` along `way` (m from the
/// middle), `wide` across it.
fn sawn(solid: &mut SolidBody, way: DVec3, (from, to): (f64, f64), wide: f64) {
    let center = way * (0.5 * (from + to));
    solid.apply(SolidCut::Kerf {
        point: center,
        normal: way,
        kerf: to - from,
        extent: PlaneExtent {
            center,
            along: DVec3::Z.cross(way),
            half_along: 0.5 * wide,
            across: DVec3::Z,
            half_across: THICK,
        },
        surface: FaceSurface::CutWood,
    });
}

/// The cog, cut by a hand that is off as `seed` has it.
pub fn cut_cog(drawn: &Drawn, seed: u32, bored: Bored) -> SolidBody {
    let base = SolidBase::Box {
        half: DVec3::new(0.16, 0.16, 0.5 * THICK),
        surface: FaceSurface::CutWood,
    };
    let mut solid = SolidBody::from_base(base, "spruce_c24", 420.0, Some(DVec3::X));
    if bored == Bored::First {
        bore(&mut solid, drawn.off, drawn.bore, 1);
    }
    let way = |a: f64| DVec3::new(det::cos(a), det::sin(a), 0.0);
    let pitch = TAU / f64::from(drawn.teeth);
    let gap = 2.0 * drawn.root * det::tan(0.5 * pitch - drawn.half);
    for k in 0..drawn.teeth {
        let at = pitch * (f64::from(k) + 0.5);
        let slant = 1.5f64.to_radians() * hand(seed, k);
        let floor = drawn.root + 1e-3 * hand(seed, 100 + k);
        sawn(&mut solid, way(at + slant), (floor, 0.23), gap);
        let tip = drawn.tip + 1e-3 * hand(seed, 200 + k);
        sawn(&mut solid, way(pitch * f64::from(k)), (tip, 0.23), 0.12);
    }
    for k in 0..4 {
        let at = PI * (0.25 + 0.5 * f64::from(k));
        sawn(&mut solid, way(at), (drawn.tip, 0.23), 0.3);
    }
    match bored {
        Bored::First => (),
        Bored::Last => bore(&mut solid, drawn.off, drawn.bore, 1),
        Bored::Bites => bore(&mut solid, drawn.off, drawn.bore, 27),
    }
    solid
}
