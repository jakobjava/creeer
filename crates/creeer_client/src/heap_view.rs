//! A heap as the pieces it is of (ADR-0169; `art-style.md` §6a: what lies loose is its real
//! grains): lumps of its grains' size over the shape it is simulated as, each half sunk among the
//! others, over a dark core that shows between them.

use crate::part_view::{Form, Made, Thing};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Heat;
use creeer_sim::items::called::PIECES;

/// No more pieces than this are drawn of one: of more, each is drawn larger.
const MOST: f64 = 420.0;
/// The share of a piece's size its middle lies under the heap's surface.
const SUNK: f64 = 0.3;
/// How closely they lie: the area each covers, as a share of its size squared.
const CLOSE: f64 = 0.62;
/// How unlike in temperature its pieces are, to either side (a share).
const UNLIKE: f64 = 0.07;
/// How far from its slab's own middle a piece may lie and be as hot (slabs, to either side): the
/// fire's front is as uneven as what it creeps through.
const FRONT: f64 = 0.8;
/// As hot as a piece is taken to be that is too cold to be told of, and the least that glows (K).
const DARK_K: f64 = 600.0;
const GLOWS_K: f64 = 790.0;
/// The angle between one and the next, about the middle (the golden one: they spread evenly).
const TURN: f64 = 2.399_963_229_728_653;

/// A heap's foot, its level top, and how low and how high it reaches (m, about its centre).
struct Shape {
    foot: f64,
    top: f64,
    low: f64,
    high: f64,
}

fn shape(corners: &[DVec3]) -> Shape {
    let (low, high) =
        (corners.iter()).fold((f64::MAX, f64::MIN), |(a, b), c| (a.min(c.y), b.max(c.y)));
    let ring = |at: f64| {
        (corners.iter().filter(|c| (c.y - at).abs() < 1e-4))
            .map(|c| det::hypot(c.x, c.z))
            .fold(0.0, f64::max)
    };
    Shape {
        foot: ring(low),
        top: ring(high),
        low,
        high,
    }
}

/// Lays into `out` the pieces, `grain` across (m), of the heap of hull `corners` and `colour` at
/// `p` turned `q`, glowing as `heat` tells. False if it is too fine to show any.
pub fn heap(
    out: &mut Vec<Thing>,
    (p, q): (DVec3, DQuat),
    corners: &[DVec3],
    (colour, heat): ([u8; 3], &Heat),
    grain: f64,
    key: u32,
) -> bool {
    let s = shape(corners);
    if grain < PIECES || s.foot <= 0.0 || s.high <= s.low {
        return false;
    }
    let area = std::f64::consts::PI * s.foot * s.foot;
    let size = grain.max((area / (MOST * CLOSE)).sqrt());
    let made = |kelvin: f64| {
        if kelvin < GLOWS_K {
            return Made::Colour(colour);
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped
        Made::Glowing(colour, kelvin.min(6000.0) as u16)
    };
    let mut lay = |centre: DVec3, turn: DQuat, form: Form, made: Made, k: u64| {
        out.push(Thing {
            centre: p + q * centre,
            turn: q * turn,
            form,
            made,
            key: (u64::from(key) << 20) + k,
            age: (0.0, 0.0),
            mass: 0.0,
        });
    };
    // Its core: the same shape, a piece's half in from it.
    let core = (s.foot - 0.6 * size).max(0.5 * s.foot);
    let tall = (s.high - s.low - 0.45 * size).max(0.3 * (s.high - s.low));
    lay(
        DVec3::Y * (s.low + 0.5 * tall),
        DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2),
        Form::Rod {
            radius: core,
            length: tall,
            taper: (s.top / s.foot).clamp(0.05, 1.0),
        },
        // (Hotter inside than what the air cools.)
        made(hot(heat, 0.0) * (1.0 + UNLIKE)),
        0,
    );
    // Each piece's place depends on its number alone: as the heap burns down, its rim draws in.
    let step = size * (CLOSE / std::f64::consts::PI).sqrt();
    let slope = (s.high - s.low) / (s.foot - s.top).max(1e-6);
    for n in 0_u32.. {
        let r = step * (f64::from(n) + 0.5).sqrt();
        if r > s.foot - 0.25 * size {
            break;
        }
        let k = u64::from(n) + 1;
        let own = (u64::from(key) << 20) + k;
        let (a, b) = crate::part_view::tone_seed(own);
        let (c, d) = crate::part_view::tone_seed(own.wrapping_mul(0x2545_f491_4f6c_dd1d));
        let [a, b, c, d] = [a, b, c, d].map(f64::from);
        let angle = f64::from(n) * TURN + 0.6 * (a - 0.5);
        let (sin, cos) = det::sin_cos(angle);
        let high = (s.high - slope * (r - s.top).max(0.0)).max(s.low);
        let up = high - (SUNK + 0.16 * (b - 0.5)) * size;
        let half = DVec3::new(0.78 + 0.25 * a, 0.5 + 0.14 * c, 0.56 + 0.16 * d) * (0.5 * size);
        // Lying along the slope, turned any way about it.
        let lie = DQuat::from_rotation_y(-angle)
            * DQuat::from_rotation_z(if r > s.top { -0.5 } else { 0.0 } + 0.5 * (c - 0.5))
            * DQuat::from_rotation_y(std::f64::consts::TAU * d)
            * DQuat::from_rotation_x(0.7 * (b - 0.5));
        let place = DVec3::new(r * cos, up.max(s.low + 0.25 * size), r * sin);
        let share = 1.0 + UNLIKE * (2.0 * b - 1.0) - 0.5 * UNLIKE * r / s.foot;
        #[allow(clippy::cast_precision_loss)] // a few dozen
        let uneven = 2.0 * FRONT / heat.slabs.len().max(1) as f64 * (2.0 * c - 1.0);
        let along = (place.x * heat.from[0] + place.z * heat.from[1]) / s.foot + uneven;
        let made = made(hot(heat, along) * share);
        lay(place, lie, Form::Lump(half), made, k);
    }
    true
}

/// How hot (K) the heap that glows as `heat` is at `along` it: 1 at the side it was lit from, -1
/// at the other.
fn hot(heat: &Heat, along: f64) -> f64 {
    let Some(last) = heat.slabs.len().checked_sub(1) else {
        return 0.0;
    };
    #[allow(clippy::cast_precision_loss)] // a few dozen
    let (count, last) = (heat.slabs.len() as f64, last as f64);
    let k = ((1.0 - along) * 0.5 * count - 0.5).clamp(0.0, last);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped
    let of = |k: f64| f64::from(heat.slabs[k as usize]).max(DARK_K);
    let (one, next) = (of(k.floor()), of(k.ceil()));
    one + (next - one) * (k - k.floor())
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_sim::items::bulk::Mound;

    fn corners(m: &Mound) -> Vec<DVec3> {
        let ring = |r: f64, y: f64| {
            (0..16).map(move |k| {
                let (s, c) = det::sin_cos(f64::from(k) * std::f64::consts::TAU / 16.0);
                DVec3::new(r * c, y - m.middle(), r * s)
            })
        };
        ring(m.foot, 0.0).chain(ring(m.top, m.high)).collect()
    }

    /// The forge's bed is drawn as a hundred or so pieces of charcoal, none sticking out over the
    /// surface things stand on by more than they are uneven, and as it burns down the pieces that
    /// are left stay where they were about its middle.
    #[test]
    fn a_heap_is_its_pieces() {
        let grain = 0.03;
        let drawn = |volume: f64| {
            let m = Mound::of(volume, grain);
            let mut out = Vec::new();
            let at = (DVec3::ZERO, DQuat::IDENTITY);
            assert!(heap(
                &mut out,
                at,
                &corners(&m),
                ([33, 28, 24], &Heat::default()),
                grain,
                7
            ));
            (m, out)
        };
        let (m, whole) = drawn(0.0063);
        assert!((80..400).contains(&whole.len()), "{}", whole.len());
        let top = m.high - m.middle();
        for t in &whole[1..] {
            let Form::Lump(half) = t.form else {
                panic!("a lump");
            };
            let over = t.centre.y + half.min_element() - top;
            assert!(over < 0.3 * grain, "{over}");
            assert!(det::hypot(t.centre.x, t.centre.z) < m.foot);
        }
        let (_, burnt) = drawn(0.004);
        assert!(burnt.len() < whole.len());
        for (a, b) in whole[1..].iter().zip(&burnt[1..]) {
            let off = (a.centre - b.centre) * DVec3::new(1.0, 0.0, 1.0);
            assert!(off.length() < 1e-9);
        }
    }

    /// Lit from one side it glows there and not at the other; burning through, everywhere.
    #[test]
    fn the_fire_stands_where_it_was_lit() {
        let m = Mound::of(0.0063, 0.03);
        let glowing = |slabs: Vec<u16>| {
            let heat = Heat {
                slabs,
                from: [0.0, 1.0],
            };
            let (mut out, at) = (Vec::new(), (DVec3::ZERO, DQuat::IDENTITY));
            assert!(heap(
                &mut out,
                at,
                &corners(&m),
                ([33, 28, 24], &heat),
                0.03,
                7
            ));
            (out.drain(1..))
                .map(|t| (t.centre.z / m.foot, matches!(t.made, Made::Glowing(..))))
                .collect::<Vec<_>>()
        };
        let mut lit = vec![0; 13];
        lit[..4].fill(1200);
        let some = glowing(lit);
        assert!(some.iter().any(|t| t.1));
        for (z, glows) in some {
            assert!(!(glows && z < 0.0) && (glows || z < 0.7), "{z}: {glows}");
        }
        assert!(glowing(vec![1200; 13]).iter().all(|t| t.1));
    }

    #[test]
    fn grit_is_no_heap_of_pieces() {
        let m = Mound::of(0.001, 0.002);
        let at = (DVec3::ZERO, DQuat::IDENTITY);
        let mut out = Vec::new();
        assert!(!heap(
            &mut out,
            at,
            &corners(&m),
            ([90; 3], &Heat::default()),
            0.002,
            1
        ));
        assert!(out.is_empty());
    }
}
