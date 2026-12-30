//! A knife among a cog's teeth (`glide.rs`, `peel.rs`): what stands over against the face it shaves is
//! none of the shaving.

use super::super::super::peel::Peeled;
use super::super::super::shapes::cell_box;
use super::super::super::{FaceSurface, SolidBody};
use super::super::Seen;
use super::tests::{THICK, thrown, wood};
use super::*;
use creeer_math::glam::DVec3;

/// A rim with teeth 6 mm wide and 12 mm high, `gaps` between them (m), seen along its thickness.
fn toothed(gaps: &[f64]) -> (SolidBody, Seen) {
    let (_, seen) = wood();
    let long = gaps.iter().sum::<f64>() + 0.006 * (gaps.len() + 1) as f64;
    let part = |x: (f64, f64), y: (f64, f64)| {
        let mid = DVec3::new(0.5 * (x.0 + x.1), 0.5 * (y.0 + y.1), 0.0);
        let half = DVec3::new(0.5 * (x.1 - x.0), 0.5 * (y.1 - y.0), 0.5 * THICK);
        cell_box(mid, half, FaceSurface::CutWood).expect("wood")
    };
    let left = -0.5 * long;
    let mut cells = vec![part((left, -left), (-0.030, -0.012))];
    let mut x = left;
    for k in 0..=gaps.len() {
        cells.push(part((x, x + 0.006), (-0.012, 0.0)));
        x += 0.006 + gaps.get(k).copied().unwrap_or(0.0);
    }
    (
        SolidBody::from_cells(cells, "spruce_dry", 450.0, None),
        seen,
    )
}

/// How far from the surface there was the deepest wood is that is gone (m).
fn deepest(was: &Profile, is: &Profile) -> f64 {
    let places = (0..220).flat_map(|x| (0..124).map(move |y| (x, y)));
    let mut worst = 0.0_f64;
    for (x, y) in places {
        let p = DVec2::new(
            -0.0275 + 2.5e-4 * f64::from(x),
            -0.0305 + 2.5e-4 * f64::from(y),
        );
        let still = [-5e-5, 0.0, 5e-5].map(|v| is.has(p + DVec2::splat(v)));
        if was.has(p) && !still.contains(&true) {
            worst = worst.max(was.nearest(p, 0.03).map_or(0.03, |s| (s.at - p).length()));
        }
    }
    worst
}

/// Along how much of a shaving's way there is wood left over it that was one with what it took (m).
fn hangs(was: &Profile, is: &Profile, by: &Peeled) -> f64 {
    const EVERY: f64 = 1e-4;
    let mut long = 0.0;
    for w in by.path.windows(2) {
        let (far, way) = ((w[1] - w[0]).length(), (w[1] - w[0]).normalize());
        let up = way.perp() * way.perp().dot(by.out).signum();
        let mut on = 0.5 * EVERY;
        while on < far {
            let p = w[0] + way * on;
            let over = (1..60).map(|j| p + up * (EVERY * f64::from(j)));
            let mut one = over.take_while(|q| was.has(*q));
            if !is.has(p + up * 0.5 * EVERY) && one.any(|q| is.has(q)) {
                long += EVERY;
            }
            on += EVERY;
        }
    }
    long
}

/// Pushed any way from anywhere among teeth and saw cuts, a knife takes what lies under the hand, as
/// thick as it is held to and no deeper, and leaves no slit. (Of 4900 in wood with saw cuts, 286 left
/// one: pushed aslant at a tooth's side it began up to 9 mm off the hand, in the middle of the tooth.
/// Of 2400 between teeth, 283 went over 1 mm too deep, into the tooth over against it.)
#[test]
fn among_teeth_it_goes_no_deeper_than_it_is_held_to() {
    let mut seed = 5_u64;
    let mut dice = || thrown(&mut seed);
    let (mut many, mut deep, mut over) = (0, 0.0_f64, 0.0_f64);
    for n in 0..12_000 {
        let gaps = [(); 3].map(|()| {
            let sawn = dice() > 0.0;
            let wide = dice();
            if sawn {
                1.5e-3 + 3e-4 * wide
            } else {
                6.5e-3 + 5.5e-3 * wide
            }
        });
        let (solid, seen) = toothed(&gaps);
        let p = DVec2::new(0.024 * dice(), -0.007 + 0.009 * dice());
        let toward = DVec2::new(dice(), dice());
        let (far, takes) = (0.012 + 0.012 * dice(), 1.05e-3 + 0.95e-3 * dice());
        let was = solid.profile(&seen, 0.2);
        let on = was.nearest(p, 0.004).filter(|s| s.normal.y > -0.9);
        let laid = on.and_then(|s| Shaving::of(&was, s.at, toward, Set::to(takes)));
        let Some(laid) = laid else { continue };
        let off = laid.at(0.0).0 - laid.from;
        assert!(off.length() < 4.5e-3, "{n}: begins {off} m off the hand");
        let by = Peeled::of(seen, &laid, far);
        let Some((cut, _)) = solid.peeled(&by) else {
            continue;
        };
        let is = cut.profile(&seen, 0.2);
        let (more, slit) = (deepest(&was, &is) - takes, hangs(&was, &is, &by));
        (many, deep, over) = (many + 1, deep.max(more), over.max(slit));
        assert!(more < 0.3e-3, "{n}: {more} m deeper than it is held to");
        assert!(slit < 0.6e-3, "{n}: a slit {slit} m long");
    }
    println!(
        "{many} shavings, {:.2} mm too deep at most, {:.2} mm of slit at most",
        deep * 1e3,
        over * 1e3
    );
    assert!(many > 4000, "{many} only");
}
