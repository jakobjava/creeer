//! A blank clamped in the vice and a gap sawn out of it, through the whole client and server, at the
//! bench of `--drawing` (ADR-0149): with a player's own doings only.

use super::Lie;
use crate::planet_view::PlanetView;
use creeer_math::{
    det,
    glam::{DQuat, DVec3},
};
use creeer_net::entity::EntityId;
use creeer_render::Camera;
use creeer_server::play::cog::CogSite;
use creeer_sim::reach;
use std::time::{Duration, Instant};

/// Where they look (m from the bench's middle: along it, up, across it): at the blank and the saw as
/// they lie, at the vice's jaw, and at the face of what stands in it.
const BLANK: [f64; 3] = [0.28, 0.93, -0.08];
const SAW: [f64; 3] = [-0.45, 0.95, 0.02];
const JAW: [f64; 3] = [0.10, 0.90, -0.31];
const FACE: [f64; 3] = [0.10, 1.0, -0.305];
/// And where they stand to it.
const BEFORE_IT: [f64; 3] = [0.12, 0.0, -1.10];
/// The bench's top (m).
const TOP: f64 = 0.90;

struct Player {
    view: PlanetView,
    site: CogSite,
    goes: Option<[f64; 3]>,
}

impl Player {
    fn joined() -> Self {
        Self::at_bench(crate::board_site::Lies::Blank)
    }

    fn at_bench(lies: crate::board_site::Lies) -> Self {
        let (mut view, site, _) = crate::board_site::view(lies).expect("the bench");
        view.walking = true;
        let mut p = Self {
            view,
            site,
            goes: None,
        };
        let began = Instant::now();
        while p.view.session.connection.avatar().is_none() {
            assert!(began.elapsed().as_secs() < 15, "never joined");
            let still = (DVec3::ZERO, false, DVec3::ZERO);
            p.view.session.update(0.01, still);
            std::thread::sleep(Duration::from_millis(10));
        }
        p
    }

    fn at(&self, at: [f64; 3]) -> DVec3 {
        self.site.at(at[0], at[1], at[2])
    }

    fn me(&self) -> DVec3 {
        let me = self.view.session.connection.avatar();
        me.expect("me").position
    }

    fn camera(&self, at: [f64; 3]) -> Camera {
        let eye = reach::eye(self.me(), self.me().normalize());
        crate::planet_view::place(eye, (self.at(at) - eye).normalize())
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
                let to = self.at(to) - self.me();
                (to.reject_from(self.site.up()) * 5.0).clamp_length_max(1.4)
            });
            let walk = (self.view.work.walk()).unwrap_or_else(|| self.view.holding.steps_up(goes));
            (self.view.session).update(dt, (walk, false, DVec3::ZERO));
            self.view.work_frame(dt, &camera);
        }
    }

    fn takes(&mut self, at: [f64; 3]) {
        self.looks(at, 0.8);
        self.view.grab_or_drop(&self.camera(at));
        self.view.holding.release_placing();
        self.looks(at, 2.0);
    }

    /// Strokes of the mouse with the button held, till something comes off.
    fn saws(&mut self, strokes: usize) {
        self.view.work.press(true, &self.view.session.connection);
        let whole = self.pieces()[0].0;
        let mut y = -500.0;
        for _ in 0..strokes {
            self.view
                .work
                .mouse((0.0, y), &self.view.session.connection);
            self.looks(FACE, 0.45);
            // (What comes of it is there a frame or two before it is gone itself.)
            if !(self.view.session.connection.solids).contains_key(&whole) {
                // (It is through: the hand has stopped by itself, the button still down.)
                let at = self.view.work.at.as_ref().expect("at work");
                assert!(!at.held, "it saws on into what is under the piece");
                break;
            }
            y = if y > 0.0 { -1000.0 } else { 1000.0 };
        }
        self.view.work.press(false, &self.view.session.connection);
        self.looks(FACE, 0.6);
    }

    /// The pieces of the blank, the heaviest first (kg).
    fn pieces(&self) -> Vec<(EntityId, f64)> {
        let solids = self.view.session.connection.solids.iter();
        let mut all: Vec<_> = (solids.filter(|(_, s)| !s.is_sheet()))
            .map(|(id, s)| (*id, s.mass()))
            .collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        all
    }

    /// Where `id` is, off the bench's middle: along it, up, across it.
    fn lies(&self, id: EntityId) -> DVec3 {
        self.lies_at(self.view.session.connection.poses()[&id].position)
    }

    /// Where `at` is, off the bench's middle: along it, up, across it.
    fn lies_at(&self, at: DVec3) -> DVec3 {
        let off = at - self.at([0.0; 3]);
        DVec3::new(
            off.dot(self.site.east),
            off.dot(self.site.up()),
            off.dot(self.site.north),
        )
    }
}

/// The blank is clamped where they aim, by the crosshair on the jaw, turned a notch by the wheel; two
/// cuts down its face, leant to each other, take a wedge out; the piece never stirs, the left hand
/// is nowhere near the cut, and a second thing brought to the full vice is told of and kept.
#[test]
fn a_gap_is_sawn_out_of_what_is_clamped_by_hand() {
    let mut p = Player::joined();
    p.takes(BLANK);
    let blank = p.view.session.connection.own_load().expect("the blank");
    p.goes = Some(BEFORE_IT);
    p.looks(BLANK, 1.8);
    p.view.grab_or_drop(&p.camera(JAW));
    p.looks(JAW, 1.8);
    p.view.holding.turns_round(1.0);
    p.looks(JAW, 1.2);
    let (_, turned) = p.view.holding.puts_at().expect("over the vice");
    p.view.holding.release_placing();
    p.looks(JAW, 2.0);
    assert_eq!(p.view.session.connection.own_load(), None, "still held");
    let stood = p.lies(blank);
    let pose = p.view.session.connection.poses()[&blank];
    println!("it stands at {stood:.4}");
    // (32 cm high: its middle is over the bench, its lowest between the jaws.)
    assert!(stood.y > TOP - 0.02 && stood.y < TOP + 0.10, "{stood}");
    assert!((stood.x - JAW[0]).abs() < 0.03, "aimed at {JAW:?}: {stood}");
    assert!(pose.orientation.angle_between(turned) < 0.02);

    p.goes = Some([-0.6, 0.0, -0.62]);
    p.looks(SAW, 1.5);
    p.takes(SAW);
    assert!(p.view.has_blade(), "the saw is not in hand");
    p.goes = Some(BEFORE_IT);
    p.looks(FACE, 1.6);
    let whole = p.pieces()[0].1;
    assert!(p.view.begin_work(&p.camera(FACE)));
    p.looks(FACE, 2.0);
    let at = p.view.work.at.as_ref().expect("at work");
    assert!(at.stands, "taken for a board that lies");
    let on = at.lie.on;
    let c = &p.view.session.connection;
    let (hand, ..) = at.holds_edge(c).expect("a hand on it");
    assert!((hand - on).length() > 0.11, "the hand is by the cut");
    for (aside, lean, strokes) in [(130.0, -15.0, 32), (-330.0, 57.0, 44)] {
        (p.view.work).mouse((aside, 0.0), &p.view.session.connection);
        p.looks(FACE, 0.5);
        p.view.work.wheel(lean);
        p.looks(FACE, 0.8);
        p.saws(strokes);
    }
    let pieces = p.pieces();
    println!("{whole:.4} kg, then {pieces:.4?}");
    assert_eq!(pieces.len(), 2, "no wedge: {pieces:?}");
    assert!(pieces[1].1 > 0.005 && pieces[1].1 < 0.05);
    // (Its middle goes over a little with the wedge.)
    let turn = p.view.session.connection.poses()[&pieces[0].0].orientation;
    let off = (p.lies(pieces[0].0) - stood).length();
    println!("{off:.4} m off, the wedge at {:.4}", p.lies(pieces[1].0));
    assert!(off < 0.01 && turn.angle_between(pose.orientation) < 1e-3);
    assert!(p.lies(pieces[1].0).y > TOP + 0.05, "the wedge fell through");

    p.view.work.leave();
    p.looks(JAW, 1.0);
    p.view.grab_or_drop(&p.camera(JAW));
    p.looks(JAW, 0.8);
    assert!(p.view.holding.finds_vice_taken(), "no word of it");
    p.view.holding.release_placing();
    p.looks(JAW, 1.5);
    assert!(p.view.has_blade(), "the saw was dropped");
}

/// The blank as it lies, and its ways: from the middle of an edge in, and off its upper face.
struct Lain {
    body: EntityId,
    edge: DVec3,
    into: DVec3,
    out: DVec3,
    /// Half as thick, as long in from the edge, and half as broad along it (m).
    half: f64,
    long: f64,
    broad: f64,
}

impl Lain {
    fn of(p: &Player) -> Self {
        let c = &p.view.session.connection;
        let (body, _) = p.pieces()[0];
        let (lo, hi) = c.solids[&body].bounds().expect("the blank");
        let (pose, up) = (c.poses()[&body], p.site.up());
        let ways = [DVec3::X, DVec3::Y, DVec3::Z];
        let lies = |a: &DVec3| (pose.orientation * *a).dot(up).abs();
        let thin = (ways.into_iter().max_by(|a, b| lies(a).total_cmp(&lies(b)))).expect("a way");
        let side = (ways.into_iter().find(|a| lies(a) < 0.5)).expect("a side");
        let long = (hi - lo).dot(side);
        let out = pose.orientation * thin;
        Self {
            body,
            edge: pose.position + pose.orientation * (0.5 * (lo + hi) + side * 0.5 * long),
            into: -(pose.orientation * side),
            out: if out.dot(up) < 0.0 { -out } else { out },
            half: 0.5 * (hi - lo).dot(thin),
            long,
            broad: 0.5 * (hi - lo).dot(DVec3::ONE - thin - side),
        }
    }

    /// A blade over its edge, stood `crooked` to it and `leant` (rad), `off` its middle (m).
    fn blade(&self, crooked: f64, leant: f64, off: f64) -> Lie {
        let turn = DQuat::from_axis_angle(self.into.cross(self.out), crooked)
            * DQuat::from_axis_angle(self.out, leant);
        Lie {
            body: self.body,
            on: self.edge + self.out * off,
            into: turn * self.into,
            along: turn * self.out,
            was: None,
        }
    }

    /// How far in from the edge the dashes of its line over the face are (m).
    fn dashes(&self, p: &Player, lie: &Lie, kerf: bool) -> Vec<f64> {
        let (mut lines, mut ends) = (creeer_render::DebugLines::default(), vec![]);
        let c = &p.view.session.connection;
        super::super::wood::line(&mut lines, c, lie, 0.6, kerf);
        lines.write_vertices(self.edge, &mut ends);
        let mut deep: Vec<f64> = (ends.iter())
            .map(|v| DVec3::from_array(v.position.map(f64::from)))
            .filter(|v| v.dot(self.out) > self.half)
            .map(|v| v.dot(self.into))
            .collect();
        deep.sort_by(f64::total_cmp);
        deep
    }
}

/// The line down a piece's face is whole from its edge on, stood in the vice a little crooked too
/// or the cut leant. (There it began only 8 cm down the face; the user, 2026-12-26: "why cant i see
/// the line all the way through?") Tried on the blank as it lies: from its edge in, over its face.
#[test]
fn the_line_down_a_face_begins_at_its_edge() {
    let p = Player::joined();
    let blank = Lain::of(&p);
    let (mut worst, mut tried) = (0.0_f64, 0);
    for crooked in [-0.02, -0.01, -0.005, 0.0, 0.005, 0.01, 0.02] {
        for leant in [0.0, 0.3, -0.5, 0.785, -0.785, 1.04, -1.04] {
            for off in 0..12 {
                let lie = blank.blade(crooked, leant, 5e-4 * f64::from(off));
                let deep = blank.dashes(&p, &lie, false);
                let last = *deep.last().unwrap_or(&0.0);
                // (To where it leaves the blank: at its side, leant far.)
                let ends = 0.9 * blank.long.min(blank.broad / det::tan(leant.abs()));
                assert!(
                    last > ends.min(0.2),
                    "crooked {crooked}, leant {leant}: to {last} m"
                );
                let gap = deep.windows(2).map(|w| w[1] - w[0]).fold(deep[0], f64::max);
                if gap > 0.01 {
                    println!("crooked {crooked}, leant {leant}, off {off}: {gap:.3} m without");
                }
                (worst, tried) = (worst.max(gap), tried + 1);
            }
        }
    }
    println!("{tried} lines, {worst:.4} m without one at most");
    assert!(worst < 0.01, "{worst} m of the face without its line");
}

/// Let go of in the middle of a cut, the line goes on down the face from the cut's floor.
#[test]
fn the_line_of_a_cut_let_go_of_goes_on_from_its_floor() {
    const SAWN: f64 = 0.05;
    let mut p = Player::joined();
    let blank = Lain::of(&p);
    for leant in [0.0, 0.5, -0.785] {
        let lie = blank.blade(0.0, leant, 0.0);
        let c = &mut p.view.session.connection;
        let (pose, own) = {
            let pose = c.poses()[&blank.body];
            (pose, pose.orientation.inverse())
        };
        let cut = creeer_sim::solid::SolidCut::Kerf {
            point: own * (lie.on - pose.position),
            normal: own * lie.along.cross(lie.into),
            kerf: 0.002,
            extent: creeer_sim::solid::PlaneExtent {
                center: own * (lie.on - pose.position),
                along: own * lie.into,
                half_along: SAWN,
                across: own * lie.along,
                half_across: 0.03,
            },
            surface: creeer_sim::solid::FaceSurface::CutWood,
        };
        let whole = c.solids.get_mut(&blank.body).expect("the blank");
        let before = whole.clone();
        assert!(whole.apply(cut).changed, "nothing sawn");
        let deep = blank.dashes(&p, &lie, true);
        let floor = SAWN * det::sin_cos(leant).1;
        let (first, last) = (deep.first().copied(), deep.last().copied());
        println!("leant {leant}: floor {floor:.3} m, line {first:.3?} to {last:.3?} m");
        let near = first.is_some_and(|f| (f - floor).abs() < 0.014);
        assert!(near && last > Some(floor + 0.05), "{first:?} to {last:?}");
        let solids = &mut p.view.session.connection.solids;
        solids.insert(blank.body, before);
    }
}

#[path = "work_again_tests.rs"]
mod again_tests;
#[path = "work_file_tests.rs"]
mod file;
#[path = "work_gentle_tests.rs"]
mod gentle_tests;
#[path = "work_hand_tests.rs"]
mod hand_tests;
#[path = "work_heard_tests.rs"]
mod heard_tests;
#[path = "work_knock_tests.rs"]
mod knock_tests;
#[path = "work_line_tests.rs"]
mod line_tests;
#[path = "work_vice_out_tests.rs"]
mod out_tests;
#[path = "work_shaft_tests.rs"]
mod shaft_tests;
#[path = "work_slip_tests.rs"]
mod slip_tests;
#[path = "work_vice_small_tests.rs"]
mod small_tests;
#[path = "work_take_tests.rs"]
mod take_tests;
