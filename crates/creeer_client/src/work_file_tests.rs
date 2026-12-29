//! A file in the hand before a gap (ADR-0158), and a saw laid in one (ADR-0151), tried on the blank
//! through the whole client.

use super::*;
use creeer_math::glam::DVec2;
use creeer_sim::solid::{FaceSurface, PlaneExtent, SolidCut};

/// How far down the gap's cuts go (m), how far apart they begin, and how they lean (rad).
const DEEP: f64 = 0.10;
const APART: f64 = 0.026;
const LEANS: f64 = 0.3;
/// Where the file lies on the bench.
const FILE: [f64; 3] = [0.03, 0.93, 0.14];

/// Aimed at the side of a tooth, in the gap beside it, a blade goes across the piece and not along
/// it, and begins no farther down than it is aimed. (Laid along the piece the player walked to the
/// bench's end, their own shirt before their eyes; seen 2026-12-26.)
#[test]
fn aimed_at_a_gaps_side_a_blade_is_laid_across_the_piece() {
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
            for tilted in [0.0, 0.6] {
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
                let laid = super::super::over(c, &lie, (look, up))
                    .unwrap_or_else(|| panic!("side {side}, {deep} m deep: not laid"));
                assert!(
                    laid.along.dot(-blank.out) > 0.999,
                    "side {side}, {deep} m deep: laid along {:?}",
                    laid.along
                );
                let on = (laid.on - blank.edge).dot(blank.into);
                assert!(on <= deep, "at {on} m, not {deep}");
                tried += 1;
            }
        }
    }
    println!("{tried} laid");
}

/// Numbers that look thrown, from -1 to 1.
struct Dice(u64);

impl Dice {
    fn throw(&mut self) -> f64 {
        self.0 = (self.0.wrapping_mul(6_364_136_223_846_793_005))
            .wrapping_add(1_442_695_040_888_963_407);
        #[allow(clippy::cast_precision_loss)]
        let share = (self.0 >> 33) as f64 / f64::from(1_u32 << 30);
        share - 1.0
    }
}

/// Stood in the vice, a gap in it with a spike on its floor: wherever on its face or in the gap a file
/// is aimed, it is level across the piece at the angle the hand has it, whatever the wood is like there,
/// and the eyes are before them and over the work. The mouse moves it the way it goes, straight, until
/// it meets something: never into it. A spike it is pushed against from the side is what it is pressed
/// on, with its edge. (Laid by the wood "it becomes difficult to remove things like spikes"; the user,
/// 2026-12-29.)
#[test]
fn a_file_is_where_the_hand_has_it_whatever_the_wood_is_like() {
    /// Where the cuts begin either side of the gap's middle, and how deep they are (m); the spike's
    /// foot and its height.
    const BEGINS: f64 = 0.024;
    const SAWN: f64 = 0.045;
    const SPIKE: (f64, f64) = (0.003, 0.012);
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
    let across = |x: f64, down: f64| own * (edge + east * x - up * down - pose.position);
    let mut saws = |x: f64, wide: f64, deep: f64| {
        let begins = across(x, 0.0);
        whole.apply(SolidCut::Kerf {
            point: begins,
            normal: own * east,
            kerf: wide,
            extent: PlaneExtent {
                center: begins,
                along: own * -up,
                half_along: deep,
                across: own * out,
                half_across: 0.06,
            },
            surface: FaceSurface::CutWood,
        });
    };
    let beside = BEGINS - 0.5 * SPIKE.0;
    saws(-0.5 * (BEGINS + 0.5 * SPIKE.0), beside, SAWN);
    saws(0.5 * (BEGINS + 0.5 * SPIKE.0), beside, SAWN);
    saws(0.0, 2.0 * SPIKE.0, SAWN - SPIKE.1);
    let gapped = whole.clone();
    let floor = (edge - over).dot(up) - SAWN;
    p.takes(FILE);
    assert!(p.view.has_blade(), "the file is not in hand");
    let (mut tried, mut wrong) = (0, Vec::new());
    let found = |p: &Player| {
        let at = p.view.work.at.as_ref()?;
        let (rolled, deep) = at
            .file
            .as_ref()?
            .found(&p.view.session.connection, at.place);
        Some((rolled, deep))
    };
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
            let level = at.lie.along.dot(up).abs() < 1e-4 && at.lie.along.dot(-out) > 0.99;
            let (rolled, deep) = found(&p).expect("a file");
            if !(at.stands && before && above && level) || rolled != 0.0 || deep > 1e-6 {
                wrong.push((stand, aim, rolled, deep));
            }
        }
    }
    println!("{tried} laid, {} wrong", wrong.len());
    assert!(tried > 250 && wrong.is_empty(), "{:.4?}", wrong.first());

    // Over the piece the mouse takes it straight the way it goes.
    let solids = &mut p.view.session.connection.solids;
    solids.insert(blank, gapped);
    let above = |p: &mut Player| {
        p.view.work = crate::work_view::WorkView::default();
        // (At its face just under the gap, beside the spike.)
        let mut aim = p
            .lies_at(edge + east * 0.01275 - up * (SAWN + 0.004))
            .to_array();
        aim[2] = FACE[2];
        let camera = p.camera(aim);
        assert!(
            p.view.begin_work(&camera) && p.view.work.at.is_some(),
            "not laid"
        );
        camera
    };
    let camera = above(&mut p);
    let middle = |p: &Player| {
        let off = p
            .view
            .work
            .at
            .as_ref()
            .expect("at work")
            .file
            .expect("a file")
            .at
            - over;
        DVec2::new(off.dot(east), off.dot(up))
    };
    let moves = |p: &mut Player, by: (f64, f64), frames: usize| {
        #[allow(clippy::cast_precision_loss)]
        let part = (by.0 / frames as f64, by.1 / frames as f64);
        for _ in 0..frames {
            p.view.work.mouse(part, &p.view.session.connection);
            p.view.work_frame(0.008, &camera);
            let (_, deep) = found(p).expect("a file");
            assert!(deep < 1e-6, "{deep} m in the wood");
        }
        for _ in 0..40 {
            p.view.work_frame(0.008, &camera);
        }
    };
    moves(&mut p, (0.0, -200.0), 40);
    // (Larger x is to their left.)
    let right = -east
        .dot(p.view.work.at.as_ref().expect("at work").right())
        .signum();
    for by in [
        (60.0, 0.0),
        (-60.0, 0.0),
        (0.0, -50.0),
        (40.0, 50.0),
        (-40.0, 0.0),
    ] {
        let was = middle(&p);
        moves(&mut p, by, 12);
        let meant = DVec2::new(-right * by.0, -by.1) * 0.22e-3;
        let off = (middle(&p) - was - meant).length();
        assert!(off < 1e-4, "moved {:?}, not {meant:?}", middle(&p) - was);
    }

    // Down beside the spike to the floor, and against the spike: that is what its edge is pressed on.
    let camera_side = if middle(&p).x > (edge - over).dot(east) {
        1.0
    } else {
        -1.0
    };
    moves(&mut p, (0.0, 800.0), 160);
    let lies = middle(&p);
    println!(
        "floor {floor:.4}, it lies {lies:.4?}, over {:.4?}",
        (edge - over).dot(east)
    );
    let side = |p: &Player| {
        let at = p.view.work.at.as_ref().expect("at work");
        (at.lie.into, at.file.expect("a file").narrow())
    };
    assert!(
        side(&p).0.dot(up) < -0.99 && !side(&p).1,
        "not on its broad side"
    );
    if (lies.y - floor - 0.0025).abs() < 1e-3 {
        moves(&mut p, (300.0 * camera_side * right, 0.0), 80);
        let (into, narrow) = side(&p);
        assert!(narrow && into.dot(up).abs() < 0.01, "pressed {into:?}");
        let gone = middle(&p).x - (edge - over).dot(east);
        assert!((gone.abs() - 0.5 * SPIKE.0 - 0.0075).abs() < 1e-3, "{gone}");
    } else {
        panic!("it did not come down to the floor");
    }

    // Pressed on, sloppy slanted strokes take it to and fro through the wood and nowhere else, but on.
    let was = middle(&p);
    p.view.work.press(true, &p.view.session.connection);
    let mut drawn = (0.0_f64, 0.0_f64);
    for k in 0..24 {
        let (x, y) = if k % 2 == 0 {
            (130.0, -520.0)
        } else {
            (-90.0, 520.0)
        };
        for _ in 0..20 {
            let by = (x / 20.0, y / 20.0);
            p.view.work.mouse(by, &p.view.session.connection);
            // (A slow frame among them: it was thrown out of the wood by one, sank there, and stuck.)
            p.view
                .work_frame(if k == 9 { 0.28 } else { 0.015 }, &camera);
            let at = p.view.work.at.as_ref().expect("at work");
            drawn = (drawn.0.min(at.place), drawn.1.max(at.place));
            assert!(
                at.file.expect("a file").on.is_some(),
                "off the wood, drawn {}",
                at.place
            );
        }
    }
    // Even out of the wood, and sunk beside it, it comes back in over it.
    let at = p.view.work.at.as_mut().expect("at work");
    (at.place, at.meant) = (-0.2, -0.2);
    for _ in 0..10 {
        p.view.work_frame(0.015, &camera);
    }
    let sunk = (middle(&p) - was).length();
    p.view.work.mouse((0.0, 500.0), &p.view.session.connection);
    for _ in 0..40 {
        p.view.work_frame(0.015, &camera);
    }
    let at = p.view.work.at.as_ref().expect("at work");
    assert!(
        sunk > 1e-3 && at.place > 0.0,
        "sunk {sunk}, still at {}",
        at.place
    );
    assert!(at.file.expect("a file").on.is_some(), "off the wood still");
    p.view.work.press(false, &p.view.session.connection);
    let off = middle(&p) - was;
    println!(
        "drawn from {:.3} to {:.3} m, moved {off:.5?}",
        drawn.0, drawn.1
    );
    assert!(drawn.1 - drawn.0 > 0.1 && off.length() < 1e-5);

    // However it is moved and rolled, it is never in the wood.
    let (mut dice, mut met, mut rolled) = (Dice(3), 0, 0.0_f64);
    for k in 0..600 {
        if k % 3 == 0 {
            p.view.work.wheel(8.0 * dice.throw());
        }
        if k % 50 == 17 {
            assert!(p.view.work.turns_over());
        }
        let was = middle(&p);
        let by = (120.0 * dice.throw(), 90.0 * dice.throw() + 12.0);
        for _ in 0..6 {
            p.view
                .work
                .mouse((by.0 / 6.0, by.1 / 6.0), &p.view.session.connection);
            p.view.work_frame(0.012, &camera);
            let (now, deep) = found(&p).expect("a file");
            assert!(deep < 1e-6, "{k}: {deep} m in the wood");
            rolled = rolled.max(now.abs());
        }
        met += usize::from((middle(&p) - was).length() < 0.004);
    }
    println!("held up {met} times of 600, rolled {rolled:.1} rad at most");
    assert!(met > 50 && rolled > 1.5);
}
