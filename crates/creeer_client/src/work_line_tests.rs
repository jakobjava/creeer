//! The line a blade will cut, over wood with other cuts in it already.

use super::*;
use creeer_sim::solid::{FaceSurface, PlaneExtent, SolidCut};

/// A saw's cut through the blank, crossing the line, leaves the line whole but for its own width: down
/// the face, and over it. (It ended there whenever a dash happened to end in the cut, and went on past
/// it again a millimetre farther; the user, 2026-12-29: "the line still sometimes disappears".)
#[test]
fn the_line_goes_on_past_cuts_that_cross_it() {
    const KERF: f64 = 0.002;
    /// How far in from the edge it is crossed, and how far the line has to go on (m).
    const CROSSED: f64 = 0.06;
    const GOES_ON: f64 = 0.12;
    let mut p = Player::joined();
    let blank = Lain::of(&p);
    let (mut worst, mut tried) = (0.0_f64, 0);
    for slant in [0.0, 0.4, -0.7] {
        let c = &mut p.view.session.connection;
        let pose = c.poses()[&blank.body];
        let own = pose.orientation.inverse();
        let whole = c.solids.get_mut(&blank.body).expect("the blank");
        let before = whole.clone();
        let along = DQuat::from_axis_angle(blank.out, slant) * blank.into.cross(blank.out);
        let at = own * (blank.edge + blank.into * CROSSED - pose.position);
        let cut = SolidCut::Kerf {
            point: at,
            normal: own * along.cross(blank.out),
            kerf: KERF,
            extent: PlaneExtent {
                center: at,
                along: own * along,
                half_along: 0.03,
                across: own * blank.out,
                half_across: 0.06,
            },
            surface: FaceSurface::CutWood,
        };
        assert!(whole.apply(cut).changed, "nothing sawn");
        for off in 0..24 {
            let off = 5e-4 * f64::from(off);
            // Stood on the edge, its line goes down the face.
            let mut down = blank.blade(0.0, 0.0, 0.0);
            down.on -= blank.into * off;
            // Laid on the face, its line runs over it.
            let over = Lie {
                on: blank.edge + blank.into * (CROSSED + off) + blank.out * blank.half,
                into: -blank.out,
                along: blank.into,
                ..down
            };
            for lie in [down, over] {
                let deep = blank.dashes(&p, &lie, false);
                assert!(deep.last() > Some(&GOES_ON), "to {:?} m", deep.last());
                let gap = deep.windows(2).map(|w| w[1] - w[0]).fold(deep[0], f64::max);
                (worst, tried) = (worst.max(gap), tried + 1);
            }
        }
        let solids = &mut p.view.session.connection.solids;
        solids.insert(blank.body, before);
    }
    println!("{tried} lines, {worst:.4} m without one at most");
    assert!(worst < 0.0115, "{worst} m of the face without its line");
}
