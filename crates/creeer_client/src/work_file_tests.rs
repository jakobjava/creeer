//! A file laid in a gap (ADR-0151), tried on the blank as it lies: its edge is taken for the top.

use super::*;
use creeer_sim::solid::{FaceSurface, PlaneExtent, SolidCut};

const FILE: f64 = 0.005;
/// How far down the gap's cuts go (m), how far apart they begin, and how they lean (rad).
const DEEP: f64 = 0.10;
const APART: f64 = 0.026;
const LEANS: f64 = 0.3;

/// Aimed at the side of a tooth, in the gap beside it, a blade goes across the piece and not along
/// it, and a file down in the gap, on its floor. (Laid along the piece the player walked to the
/// bench's end, their own shirt before their eyes; seen 2026-12-26.)
#[test]
fn aimed_at_a_gaps_side_a_file_is_laid_across_it_on_its_floor() {
    let mut p = Player::joined();
    let blank = Lain::of(&p);
    let c = &mut p.view.session.connection;
    let pose = c.poses()[&blank.body];
    let own = pose.orientation.inverse();
    let aside = blank.into.cross(blank.out);
    let whole = c.solids.get_mut(&blank.body).expect("the blank");
    for side in [-1.0, 1.0] {
        let (s, k) = det::sin_cos(LEANS);
        let into = blank.into * k - aside * (side * s);
        let begins = own * (blank.edge + aside * (side * APART) - pose.position);
        whole.apply(SolidCut::Kerf {
            point: begins,
            normal: own * blank.out.cross(into),
            kerf: 0.0022,
            extent: PlaneExtent {
                center: begins,
                along: own * into,
                half_along: DEEP,
                across: own * blank.out,
                half_across: 0.03,
            },
            surface: FaceSurface::CutWood,
        });
    }
    let mut parts = whole.components_with_law(None);
    parts.sort_by(|a, b| b.mass().total_cmp(&a.mass()));
    assert_eq!(parts.len(), 2, "no wedge");
    *whole = parts.swap_remove(0);
    let up = -blank.into;
    let mut tried = 0;
    for side in [-1.0, 1.0] {
        for deep in [0.01, 0.03, 0.05, 0.07] {
            for (wide, tilted) in [(FILE, 0.0), (FILE, 0.6), (0.0, 0.0)] {
                let (s, k) = det::sin_cos(LEANS);
                // (On the tooth's side: it looks into the gap.)
                let gone = APART - deep * s / k;
                let lie = Lie {
                    body: blank.body,
                    on: blank.edge + aside * (side * (gone + 0.0011 / k)) + blank.into * deep,
                    into: (aside * (side * k) + blank.into * s).normalize(),
                    along: blank.out,
                    was: None,
                };
                let look = (-blank.out + blank.into * 0.8 + aside * (side * tilted)).normalize();
                let c = &p.view.session.connection;
                let laid = super::super::over(c, &lie, (look, up), wide)
                    .unwrap_or_else(|| panic!("side {side}, {deep} m deep, {wide}: not laid"));
                assert!(
                    laid.along.dot(-blank.out) > 0.999,
                    "side {side}, {deep} m deep, {wide}: laid along {:?}",
                    laid.along
                );
                let on = (laid.on - blank.edge).dot(blank.into);
                // (A saw begins where it is aimed: the side slants out below.)
                assert!((on > deep) == (wide > 0.0), "{wide} at {on} m, not {deep}");
                tried += 1;
            }
        }
    }
    println!("{tried} laid");
}
