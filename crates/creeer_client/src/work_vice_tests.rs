//! A blank clamped in the vice and a gap sawn out of it, through the whole client and server, at the
//! bench of `--drawing` (ADR-0149): with a player's own doings only.

use crate::planet_view::PlanetView;
use creeer_math::glam::DVec3;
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
        let (mut view, site, _) = crate::board_site::view(true).expect("the bench");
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
        self.view.work.press(true);
        let mut y = -500.0;
        for _ in 0..strokes {
            self.view
                .work
                .mouse((0.0, y), &self.view.session.connection);
            self.looks(FACE, 0.45);
            if self.pieces().len() > 1 {
                // (It is through: the hand has stopped by itself, the button still down.)
                let at = self.view.work.at.as_ref().expect("at work");
                assert!(!at.held, "it saws on into what is under the piece");
                break;
            }
            y = if y > 0.0 { -1000.0 } else { 1000.0 };
        }
        self.view.work.press(false);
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
        let off = self.view.session.connection.poses()[&id].position - self.at([0.0; 3]);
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
