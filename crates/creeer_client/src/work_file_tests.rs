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

/// Stood in the vice, a gap in it: wherever on its face or in the gap a file is aimed, it is laid
/// level across the piece, and the eyes are before them and over the work. (Aimed at right over the
/// corner the piece stands on, or where a cut is open just under the edge, it was laid flat on the
/// face, their own arm before their eyes, and filed nothing; seen in a film, 2026-12-28.)
#[test]
fn aimed_anywhere_at_what_stands_in_the_vice_a_file_is_laid_across_it() {
    /// Where the cuts begin either side of the gap's middle, how far apart they are, and how deep (m).
    const BEGINS: f64 = 0.018;
    const SAWN: f64 = 0.075;
    let mut p = Player::joined();
    p.takes(BLANK);
    let blank = p.view.session.connection.own_load().expect("the blank");
    p.goes = Some(BEFORE_IT);
    p.looks(BLANK, 1.8);
    p.view.grab_or_drop(&p.camera(JAW));
    p.looks(JAW, 1.8);
    p.view.holding.turns_round(1.0);
    p.looks(JAW, 1.2);
    p.view.holding.release_placing();
    p.looks(JAW, 2.0);
    let (up, east, out) = (p.site.up(), p.site.east, -p.site.north);
    let c = &mut p.view.session.connection;
    let pose = c.poses()[&blank];
    let own = pose.orientation.inverse();
    let over = p.site.at(FACE[0], 1.4, FACE[2] + 0.02);
    let edge = c.aim(over, -up, 1.0).expect("its edge").point;
    let whole = c.solids.get_mut(&blank).expect("the blank");
    for side in [-1.0, 1.0] {
        let (s, k) = det::sin_cos(LEANS);
        let into = -up * k - east * (side * s);
        let begins = own * (edge + east * (side * BEGINS) - pose.position);
        whole.apply(SolidCut::Kerf {
            point: begins,
            normal: own * out.cross(into),
            kerf: 0.0022,
            extent: PlaneExtent {
                center: begins,
                along: own * into,
                half_along: SAWN,
                across: own * out,
                half_across: 0.06,
            },
            surface: FaceSurface::CutWood,
        });
    }
    let mut parts = whole.components_with_law(None);
    parts.sort_by(|a, b| b.mass().total_cmp(&a.mass()));
    assert_eq!(parts.len(), 2, "no wedge");
    let gapped = parts.swap_remove(0);
    p.takes([0.03, 0.93, 0.14]);
    assert!(p.view.has_blade(), "the file is not in hand");
    let (mut tried, mut wrong) = (0, Vec::new());
    for stand in [-0.05, 0.12, 0.30] {
        p.goes = Some([stand, 0.0, -0.85]);
        p.looks(FACE, 1.4);
        let solids = &mut p.view.session.connection.solids;
        solids.insert(blank, gapped.clone());
        for (x, y) in (0..40).flat_map(|x| [0.96, 0.99, 1.03].map(|y| (x, y))) {
            let aim = [0.045 + 0.0025 * f64::from(x), y, FACE[2]];
            p.view.work = crate::work_view::WorkView::default();
            p.view.begin_work(&p.camera(aim));
            // (Through the gap there is the bench.)
            let Some(at) = p.view.work.at.as_ref().filter(|a| a.lie.body == blank) else {
                continue;
            };
            tried += 1;
            let eyes = at.eyes() - at.stands();
            let before = eyes.dot(-out) > 0.2 && eyes.dot(east).abs() < 0.1;
            let above = (at.eyes() - at.lie.on).dot(up) > 0.2;
            if !(at.stands && before && above) {
                wrong.push((stand, aim));
            }
        }
    }
    println!("{tried} laid, {} wrong", wrong.len());
    assert!(tried > 250 && wrong.is_empty(), "{wrong:.4?}");
}
