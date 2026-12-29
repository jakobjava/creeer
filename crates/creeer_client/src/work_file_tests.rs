//! A file laid in a gap (ADR-0151), tried on the blank as it lies: its edge is taken for the top.

use super::*;
use creeer_sim::solid::{FaceSurface, PlaneExtent, SolidCut};

const FILE: f64 = 0.015;
/// How far down the gap's cuts go (m), how far apart they begin, and how they lean (rad).
const DEEP: f64 = 0.10;
const APART: f64 = 0.026;
const LEANS: f64 = 0.3;

/// Aimed at the side of a tooth, in the gap beside it, a blade goes across the piece and not along
/// it, and a file lies flat on that side, where it was aimed. (Laid along the piece the player walked
/// to the bench's end, their own shirt before their eyes; seen 2026-12-26. A file went down on its
/// narrow edge to the gap's floor, held as a knife is; the user, 2026-12-28: "the flat and broad side
/// should be facing the wood".)
#[test]
fn aimed_at_a_gaps_side_a_file_lies_flat_on_it() {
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
                    behind: 0.25,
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
                if wide > 0.0 {
                    let off = (laid.on - lie.on).reject_from(blank.out).length();
                    assert!(laid.into.dot(lie.into) > 0.9999, "{:?}", laid.into);
                    assert!(off < 5e-4, "{off} m from where it was aimed");
                } else {
                    // (A saw begins where it is aimed: the side slants out below.)
                    let on = (laid.on - blank.edge).dot(blank.into);
                    assert!(on <= deep, "at {on} m, not {deep}");
                }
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
    const SLOPES: (f64, f64) = (0.044, 0.65);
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
        // (One side as a piece stood on its corner has it.)
        let (begins, leans) = if side > 0.0 { SLOPES } else { (BEGINS, LEANS) };
        let (s, k) = det::sin_cos(leans);
        let into = -up * k - east * (side * s);
        let begins = own * (edge + east * (side * begins) - pose.position);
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
    // On either side of the gap the mouse takes it up and down that side, and no farther down than
    // the floor; turned onto its edge and back it lies as it did.
    let solids = &mut p.view.session.connection.solids;
    solids.insert(blank, gapped);
    let mut sides = 0;
    for k in 0..60 {
        p.view.work = crate::work_view::WorkView::default();
        let aim = [0.05 + 0.002 * f64::from(k), 0.0, FACE[2] + 0.01];
        let from = p.site.at(aim[0], 1.4, aim[2]);
        let Some(on) = p.view.session.connection.aim(from, -up, 1.0) else {
            continue;
        };
        let off = (up + out * 0.4).normalize();
        let camera = crate::planet_view::place(on.point + off * 0.6, -off);
        p.view.begin_work(&camera);
        let lies = |p: &Player| p.view.work.at.as_ref().map(|a| (a.lie, a.narrow));
        let Some(_) = lies(&p).filter(|(l, _)| l.into.dot(up) > -0.75) else {
            continue;
        };
        sides += 1;
        // (Its middle from under the top to above the floor, whose ends are sawn on into the wood.)
        let at = |p: &Player| (lies(p).expect("at work").0.on - over).dot(up);
        let mut went = [0.0; 3];
        for (went, y) in went.iter_mut().zip([-4.0, 4.0, -4.0]) {
            for _ in 0..80 {
                p.view.work.mouse((0.0, y), &p.view.session.connection);
                p.view.work_frame(0.01, &camera);
            }
            *went = at(&p);
        }
        assert!(
            went[0] - went[1] > 0.03,
            "it does not come down: {went:.4?}"
        );
        assert!((went[2] - went[0]).abs() < 3e-3, "nor up again: {went:.4?}");
        // Stroked the way it points, or straight up and down, it is drawn and stays where it is.
        // (Its place is on the blade's length, m.)
        let place = |p: &Player| p.view.work.at.as_ref().expect("at work").place;
        let points = p
            .view
            .work
            .at
            .as_ref()
            .expect("at work")
            .strokes((1.0, 0.0));
        for way in [(points, 1.0), (0.0, 1.0)] {
            let was = lies(&p).expect("at work").0;
            p.view.work.press(true);
            let mut reached = [0.0; 2];
            for (reached, back) in reached.iter_mut().zip([-1.0, 1.0]) {
                for _ in 0..40 {
                    let by = (way.0 * back * 5.0, way.1 * back * 5.0);
                    p.view.work.mouse(by, &p.view.session.connection);
                    p.view.work_frame(0.01, &camera);
                }
                *reached = place(&p);
            }
            p.view.work.press(false);
            let is = lies(&p).expect("at work").0;
            let aside = (is.on - was.on).reject_from(was.into).length();
            assert!(aside < 1e-3, "it slid {aside} m aside");
            assert!(reached[1] - reached[0] > 0.05, "not drawn: {reached:.3?}");
        }
        // Onto its edge it stays flat along the side, pressed down it, and comes down into the corner;
        // flat again it lies on that side (a sawn one is not even: within 2.5 mm of where it lay).
        let tool = |p: &Player| p.view.work.at.as_ref().expect("at work").tool().0;
        let (was, held) = (lies(&p).expect("at work").0, tool(&p));
        for _ in 0..60 {
            p.view.work_frame(0.01, &camera);
        }
        assert!(p.view.work.turns_over(&p.view.session.connection));
        let (lie, narrow) = lies(&p).expect("at work");
        assert!(narrow && lie.into.dot(up) < -0.75, "pressed {:?}", lie.into);
        assert!(
            lie.into.dot(was.into).abs() < 1e-9,
            "not along the side it lay on"
        );
        assert!(
            held.angle_between(tool(&p)) < 1e-6,
            "it was turned in the hand"
        );
        for _ in 0..60 {
            p.view.work_frame(0.01, &camera);
        }
        let foot = lies(&p).expect("at work").0;
        let down = (foot.on - lie.on).dot(lie.into);
        assert!(
            down > 5e-3,
            "it did not come down into the corner: {down} m"
        );
        assert!(p.view.work.turns_over(&p.view.session.connection));
        let (lie, narrow) = lies(&p).expect("at work");
        let off = (lie.on - was.on).dot(was.into);
        assert!(
            !narrow && lie.into.dot(was.into) > 0.998 && off.abs() < 2.5e-3,
            "flat again {off} m off the side, into {:?}, not {:?}",
            lie.into,
            was.into
        );
    }
    println!("{sides} on a side");
    assert!(sides > 5, "{sides} sides only");
    println!("{tried} laid, {} wrong", wrong.len());
    assert!(tried > 250 && wrong.is_empty(), "{wrong:.4?}");
}
