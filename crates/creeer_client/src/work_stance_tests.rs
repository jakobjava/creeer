//! Where a player stands to saw, through the whole client and server, at the bench of `--board`.

use crate::planet_view::PlanetView;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_render::Camera;
use creeer_server::play::cog::CogSite;
use creeer_sim::reach;
use std::time::{Duration, Instant};

/// The bow saw and the board as they lie (`board_site.rs`), and the board's far end (m).
const SAW: [f64; 3] = [-0.45, 0.95, 0.02];
const BOARD: [f64; 3] = [0.62, 0.925, -0.16];

/// Where taking the saw up leaves them (m from the bench's middle: along it, and before it).
const BY_THE_SAW: [f64; 3] = [-0.6, 0.0, -0.62];

struct Player {
    view: PlanetView,
    site: CogSite,
    /// Where they walk to, if the work does not say.
    goes: Option<[f64; 3]>,
}

impl Player {
    fn me(&self) -> DVec3 {
        let me = self.view.session.connection.avatar();
        me.expect("avatar").position
    }

    fn camera(&self, at: [f64; 3]) -> Camera {
        let eye = reach::eye(self.me(), self.me().normalize());
        let at = self.site.at(at[0], at[1], at[2]);
        crate::planet_view::place(eye, (at - eye).normalize())
    }

    /// Looks at `at` for `secs` by the clock, as the game's frames go.
    fn looks(&mut self, at: [f64; 3], secs: f64) {
        let (began, mut was) = (Instant::now(), Instant::now());
        while began.elapsed().as_secs_f64() < secs {
            std::thread::sleep(Duration::from_millis(10));
            let now = Instant::now();
            let dt = (now - std::mem::replace(&mut was, now)).as_secs_f64();
            let camera = self.camera(at);
            (self.view.holding).update(&camera, &mut self.view.session.connection);
            let goes = self.goes.map_or(DVec3::ZERO, |to| {
                let to = self.site.at(to[0], to[1], to[2]) - self.me();
                (to.reject_from(self.site.up()) * 5.0).clamp_length_max(1.4)
            });
            let walk = (self.view.work.walk()).unwrap_or_else(|| self.view.holding.steps_up(goes));
            (self.view.session).update(dt, (walk, false, DVec3::ZERO));
            self.view.work_frame(dt, &camera);
        }
    }

    fn lies(&self, id: EntityId) -> (DVec3, DQuat) {
        let pose = self.view.session.connection.poses()[&id];
        (pose.position, pose.orientation)
    }
}

/// They stand before the bench, joined.
fn joined() -> Player {
    let (mut view, site, _) =
        crate::board_site::view(crate::board_site::Lies::Board).expect("the board");
    view.walking = true;
    let mut player = Player {
        view,
        site,
        goes: None,
    };
    let began = Instant::now();
    while player.view.session.connection.avatar().is_none() {
        assert!(began.elapsed().as_secs() < 15, "never joined");
        let still = (DVec3::ZERO, false, DVec3::ZERO);
        player.view.session.update(0.01, still);
        std::thread::sleep(Duration::from_millis(10));
    }
    player
}

/// Led along the bench by taking the saw up at its other end, they saw from beside the bench and
/// not from in it: neither it nor the board on it is pushed off. (The board went 0.4 m and the
/// bench over.)
#[test]
fn sawing_what_is_looked_at_along_the_bench_leaves_the_bench_standing() {
    let mut player = joined();
    player.looks(SAW, 0.8);
    player.view.grab_or_drop(&player.camera(SAW));
    player.looks(SAW, 2.0);
    assert!(player.view.has_blade(), "the saw is not in hand");
    player.goes = Some(BY_THE_SAW);
    player.looks(BOARD, 1.5);
    let camera = player.camera(BOARD);
    let board = (player.view.aimed_now(&camera))
        .and_then(|t| t.aimed.body)
        .expect("the board");
    let (from, lay) = (player.me(), player.lies(board));
    assert!(player.view.begin_work(&camera));
    // Clicked from the bench's other end, it is laid across the board all the same, and is not
    // drawn before they are there.
    let kg = |p: &Player| {
        let solids = &p.view.session.connection.solids;
        (solids.values().map(|s| s.mass())).sum::<f64>()
    };
    let whole = kg(&player);
    player
        .view
        .work
        .press(true, &player.view.session.connection);
    for y in [-450.0, 900.0] {
        (player.view.work).mouse((0.0, y), &player.view.session.connection);
        player.looks(BOARD, 0.2);
    }
    let early = whole - kg(&player);
    player
        .view
        .work
        .press(false, &player.view.session.connection);
    player.looks(BOARD, 2.6);
    let at = player.view.work.at.as_ref().expect("at work");
    let (off, along) = ((at.stands() - at.centre).length(), at.lie.along);
    let long = player.site.at(1.0, 0.0, 0.0) - player.site.at(0.0, 0.0, 0.0);
    println!(
        "{off:.3} m from where they saw; along the board {:.2}",
        along.dot(long)
    );
    let now = player.lies(board);
    let (moved, turned) = ((now.0 - lay.0).length(), now.1.angle_between(lay.1));
    let gone = (player.me() - from).length();
    println!("stepped {gone:.2} m; the board moved {moved:.4} m, turned {turned:.4} rad");
    assert!(gone > 0.3, "they stepped {gone:.2} m to it");
    assert!(moved < 0.02 && turned < 0.05, "{moved} m, {turned} rad");
    assert!(!player.view.session.connection.fallen);
    assert!(off < 0.1 && along.dot(long).abs() < 0.3);
    player
        .view
        .work
        .press(true, &player.view.session.connection);
    // (Twenty strokes: the saw goes at a hand's pace, ADR-0150.)
    (player.view.work).mouse((0.0, -450.0), &player.view.session.connection);
    player.looks(BOARD, 0.5);
    for k in 0..20 {
        let y = if k % 2 == 0 { 900.0 } else { -900.0 };
        (player.view.work).mouse((0.0, y), &player.view.session.connection);
        player.looks(BOARD, 0.5);
    }
    player
        .view
        .work
        .press(false, &player.view.session.connection);
    player.looks(BOARD, 0.5);
    let sawn = whole - kg(&player);
    println!("{:.2} g off early, {:.2} g sawn", 1e3 * early, 1e3 * sawn);
    assert!(early.abs() < 1e-6 && sawn > 5e-4);
}

/// Where the knife lies (m from the bench's middle).
const KNIFE: [f64; 3] = [-0.065, 0.912, -0.115];

/// They stand at the board with the knife on it, leant in.
fn at_the_board() -> Player {
    let mut player = joined();
    player.looks(KNIFE, 0.6);
    player.view.grab_or_drop(&player.camera(KNIFE));
    player.looks(KNIFE, 1.8);
    assert!(player.view.has_blade(), "the knife is not in hand");
    player.goes = Some([0.35, 0.0, -0.75]);
    player.looks(BOARD, 1.2);
    let camera = player.camera(BOARD);
    assert!(player.view.begin_work(&camera));
    player.looks(BOARD, 1.2);
    player
}

/// Held and moved along itself, a knife goes with the hand, and it does not jump as it is let go.
/// (It stood still for as long as the button was held, 33 mm behind; the user, 2026-12-25: "the
/// game freezes", "only during the click".)
#[test]
fn a_knife_held_down_goes_with_the_hand_along_itself_too() {
    let mut player = at_the_board();
    player
        .view
        .work
        .press(true, &player.view.session.connection);
    let lie = |p: &Player| p.view.work.at.as_ref().expect("at work").lie;
    let at = player.view.work.at.as_ref().expect("at work");
    let (was, along) = (at.lie, at.lie.along);
    let by = (along.dot(at.right()) * 150.0, -along.dot(at.facing) * 150.0);
    (player.view.work).mouse(by, &player.view.session.connection);
    player.looks(BOARD, 0.5);
    let held = lie(&player).on - was.on;
    player
        .view
        .work
        .press(false, &player.view.session.connection);
    player.looks(BOARD, 0.4);
    let jump = (lie(&player).on - was.on - held).length();
    println!(
        "{:.4} m along itself, held; {jump:.4} m let go",
        held.dot(along)
    );
    assert!(held.dot(along) > 0.02 && jump < 0.003);
}

/// Quick cuts, the button let go and the hand back at once: the knife is with the hand all the
/// time, and every cut is told. (It ended the last cut first, dropped the way back or made up
/// for it 24 mm in a frame, and was 300 mm off after eight; the user, 2026-12-25: "very jittery
/// if you do quick cuts, it almost feels like the hand is lagging".)
#[test]
fn a_knife_stays_with_a_quick_hand() {
    let mut player = at_the_board();
    let on = |p: &Player| p.view.work.at.as_ref().expect("at work").lie.on;
    let at = player.view.work.at.as_ref().expect("at work");
    let (from, right) = (at.lie.on, at.right());
    let (mut hand, mut worst, mut fastest) = (0.0, 0.0f64, 0.0f64);
    for _ in 0..4 {
        for (held, way) in [(true, -1.0), (false, 1.0)] {
            player
                .view
                .work
                .press(held, &player.view.session.connection);
            for _ in 0..12 {
                let was = on(&player);
                let by = (way * 20.0, 0.0);
                (player.view.work).mouse(by, &player.view.session.connection);
                hand += way * 20.0 * 0.22e-3;
                let began = Instant::now();
                player.looks(BOARD, 0.01);
                let took = began.elapsed().as_secs_f64();
                worst = worst.max(((on(&player) - from).dot(right) - hand).abs());
                fastest = fastest.max((on(&player) - was).length() / took.max(0.01));
            }
        }
    }
    player.looks(BOARD, 0.3);
    let off = ((on(&player) - from).dot(right) - hand).abs();
    println!("{worst:.4} m behind at most, {fastest:.2} m/s, {off:.4} m off in the end");
    assert!(worst < 0.03 && off < 0.002, "{worst} m behind, {off} m off");
}

/// They stand at the board with the saw on it, leant in.
fn sawing() -> Player {
    let mut player = joined();
    player.looks(SAW, 0.8);
    player.view.grab_or_drop(&player.camera(SAW));
    player.looks(SAW, 2.0);
    assert!(player.view.has_blade(), "the saw is not in hand");
    player.looks(BOARD, 0.6);
    let camera = player.camera(BOARD);
    assert!(player.view.begin_work(&camera));
    player.looks(BOARD, 2.6);
    player
}

impl Player {
    /// The mouse goes so far to the right (pixels), a few at a time.
    fn aside(&mut self, pixels: i32) {
        for _ in 0..pixels.abs() / 5 {
            let by = (f64::from(5 * pixels.signum()), 0.0);
            (self.view.work).mouse(by, &self.view.session.connection);
            self.looks(BOARD, 0.01);
        }
    }

    /// Draws the blade to and fro so many times, the button held.
    fn draws(&mut self, times: usize) {
        self.view.work.press(true, &self.view.session.connection);
        for k in 0..2 * times {
            let y = if k % 2 == 0 { 900.0 } else { -900.0 };
            (self.view.work).mouse((0.0, y), &self.view.session.connection);
            self.looks(BOARD, 0.5);
        }
        self.view.work.press(false, &self.view.session.connection);
        self.looks(BOARD, 0.5);
    }

    /// How much of the line is drawn, and where the blade is (m to the right).
    fn line(&self) -> (usize, f64) {
        let mut lines = creeer_render::DebugLines::default();
        self.view.draw_cut_line(&mut lines, &self.camera(BOARD));
        let at = self.view.work.at.as_ref().expect("at work");
        (lines.len(), at.touches().dot(at.right()))
    }

    fn sawn(&self) -> f64 {
        let solids = &self.view.session.connection.solids;
        solids.values().map(|s| s.mass()).sum()
    }
}

/// A cut begun and let go of: its line is there again, the blade goes where the hand goes, back
/// into its kerf too, and the hand is back from the end of its stroke. (The user, 2026-12-25:
/// "after you saw once the red dashed line disappears and the hand gets weirdly stuck".)
#[test]
fn a_saw_let_go_of_goes_with_the_hand_and_shows_its_line() {
    let mut player = sawing();
    let (whole, _) = player.line();
    player.draws(2);
    let (kept, from) = player.line();
    println!("{whole} strokes of the line before, {kept} in the kerf");
    assert!(2 * kept > whole, "no line in the kerf");
    for (by, to) in [(50, 0.011), (50, 0.022), (-100, 0.0), (-100, -0.022)] {
        player.aside(by);
        player.looks(BOARD, 0.3);
        let (seen, on) = player.line();
        let at = player.view.work.at.as_ref().expect("at work");
        let off = on - from - to;
        println!(
            "{by}: {seen} seen, {off:.4} m off, hand {:.3} m on",
            at.place
        );
        assert!(off.abs() < 0.002, "{off:.4} m from the hand");
        assert!(2 * seen > whole, "no line beside the kerf");
        assert!(to == 0.0 || at.place.abs() < 0.02, "the hand stayed");
    }
}

/// The board sawn through: what is left of it has the line, and is sawn again. (The line was the
/// whole board's, which is no more.)
#[test]
fn what_is_left_of_a_board_sawn_through_is_sawn_again() {
    let mut player = sawing();
    let (whole, _) = player.line();
    let board = |p: &Player| p.view.work.at.as_ref().expect("at work").lie.body;
    let old = board(&player);
    let laid = player.view.work.at.as_ref().expect("at work").lie.on;
    for _ in 0..60 {
        if player.view.session.connection.solids.contains_key(&old) {
            player.draws(1);
        }
    }
    assert!(!(player.view.session.connection.solids).contains_key(&old));
    // (The hand had half a stroke left when it was through: the saw did not go with it.)
    let slid = (player.view.work.at.as_ref().expect("at work").lie.on - laid).length();
    println!("{slid:.4} m from where it sawed");
    assert!(slid < 0.03, "the saw slid {slid:.3} m off");
    player.aside(150);
    player.looks(BOARD, 0.4);
    let (seen, _) = player.line();
    println!("{whole} strokes of the line before, {seen} after");
    assert!(2 * seen > whole, "no line on what is left");
    let before = player.sawn();
    player.draws(2);
    let off = before - player.sawn();
    println!("{:.2} g sawn", 1e3 * off);
    assert!(off > 1e-4, "it is not sawn");
}
