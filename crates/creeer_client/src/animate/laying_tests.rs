//! Tools put down through the whole client and server, on the bench of `--board`: the hand has
//! them all the way, and they lie on the bench (ADR-0139).

use super::super::arms::tests::{KEY, engineer};
use super::super::hands::Hold;
use super::super::{Animator, Body};
use crate::planet_view::PlanetView;
use creeer_building::bench::TOP_HEIGHT;
use creeer_math::Frame64;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_render::Camera;
use creeer_server::play::cog::CogSite;
use creeer_sim::reach;

/// A frame while joining (s).
const DT: f64 = 0.01;

/// The player before the bench, their body drawn as the game does.
struct Player {
    view: PlanetView,
    site: CogSite,
    animator: Animator,
    /// The longest frame of what is put down now (s).
    slowest: f64,
}

/// A frame this long (s), and the machine did not keep up: put down over again, at most so often.
const STALLED: f64 = 0.035;
const TRIES: usize = 4;

impl Player {
    fn new() -> Self {
        let (mut view, site, _) = crate::board_site::view().expect("the board");
        view.walking = true;
        let mut animator = Animator::default();
        animator.set_hands(engineer());
        let mut player = Self {
            view,
            site,
            animator,
            slowest: 0.0,
        };
        let began = std::time::Instant::now();
        while player.view.session.connection.avatar().is_none() {
            assert!(began.elapsed().as_secs() < 15, "never joined");
            player
                .view
                .session
                .update(DT, (DVec3::ZERO, false, DVec3::ZERO));
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let middle = player.site.at(0.0, TOP_HEIGHT, 0.0);
        player.looks(middle, 0.8);
        player
    }

    fn camera(&self, at: DVec3) -> Camera {
        let me = self
            .view
            .session
            .connection
            .avatar()
            .expect("avatar")
            .position;
        let eye = reach::eye(me, me.normalize());
        crate::planet_view::place(eye, (at - eye).normalize())
    }

    /// Looks at `at` for `secs`: how far the hand was at most from what it puts down, from when
    /// the arm has come to it (m); and how far past a person's range its wrist was as it began
    /// (degrees).
    fn looks(&mut self, at: DVec3, secs: f64) -> (f64, f64) {
        let (mut off, mut wrung) = (0.0f64, 0.0f64);
        let terrain = std::sync::Arc::clone(&self.view.terrain);
        // (By the clock, as the game goes: the tool's way does.)
        let (mut came, mut was) = (0.0, std::time::Instant::now());
        let until = was + std::time::Duration::from_secs_f64(secs);
        while was < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
            let now = std::time::Instant::now();
            let dt = (now - std::mem::replace(&mut was, now)).as_secs_f64();
            self.slowest = self.slowest.max(dt);
            let camera = self.camera(at);
            (self.view.holding).update(&camera, &mut self.view.session.connection);
            self.view
                .session
                .update(dt, (DVec3::ZERO, false, DVec3::ZERO));
            let c = &self.view.session.connection;
            self.view.holding.lay_easily(&camera, c, &self.animator);
            let work = self.view.holding.putting_down(c);
            let me = c.avatar().expect("avatar");
            let ground = crate::people_ground::PlanetGround::new(&terrain, c);
            self.animator.looking(KEY, Some(camera.forward()));
            self.animator.works(KEY, work);
            let body = Body::Standing(me.position, me.orientation);
            let bones: Vec<Frame64> = self.animator.bones(KEY, &body, dt, &ground);
            came = if work.is_some() { came + dt } else { 0.0 };
            if (0.0..0.25).contains(&came) && work.is_some() {
                for r in super::super::anatomy::readings(&bones) {
                    if ["forearm turned", "wrist bent", "wrist sideways"].contains(&r.joint) {
                        wrung = wrung.max(r.past().to_degrees());
                    }
                }
            }
            if let Some(work) = work.filter(|_| came > 0.25) {
                let rest = engineer().shapes()[0].rest(Hold::Grip(work.radius));
                off = off.max(((bones[5] * rest).position - work.grip.position).length());
            }
        }
        (off, wrung)
    }

    /// The tool called `word`, and where it is.
    fn tool(&self, word: &str) -> (EntityId, DVec3) {
        let c = &self.view.session.connection;
        let found = c.items.iter().find(|(_, look)| look.word == word);
        let id = *found.expect(word).0;
        (id, c.poses()[&id].position)
    }

    /// Takes the tool `word` and puts it down, G tapped, at `at`: how far the hand was from it at
    /// most, how wrung its wrist, and where it lies in the end (along the bench, over its top, across it).
    fn puts(&mut self, word: &str, at: DVec3) -> (f64, f64, DVec3) {
        let (id, lies) = self.tool(word);
        // (A saw's middle is air.)
        let look = &self.view.session.connection.items[&id];
        let grip =
            self.view.session.connection.poses()[&id].orientation * look.grip.expect("a grip");
        self.looks(lies + grip, 0.2);
        let camera = self.camera(lies + grip);
        self.view.grab_or_drop(&camera);
        self.looks(lies, 1.0);
        self.looks(at, 0.3);
        assert_eq!(self.view.session.connection.own_load(), Some(id), "{word}");
        let camera = self.camera(at);
        self.view.grab_or_drop(&camera);
        assert!(self.view.holding.is_placing(), "{word} is being put down");
        self.slowest = 0.0;
        self.looks(at, 0.02);
        self.view.holding.release_placing();
        let (_, wrung) = self.looks(at, 0.05);
        let to = self.view.holding.puts_at().expect("a place") - self.site.at(0.0, TOP_HEIGHT, 0.0);
        let over = to.dot(self.site.up());
        assert!(
            (0.0..0.1).contains(&over),
            "{word} put {over:.3} m over the top"
        );
        let (off, more) = self.looks(at, 2.5);
        for _ in 0..4 {
            if self.view.session.connection.own_load().is_some() {
                self.looks(at, 0.5); // (A server that lags.)
            }
        }
        assert_eq!(self.view.session.connection.own_load(), None, "{word}");
        let lies = self.tool(word).1 - self.site.at(0.0, TOP_HEIGHT, 0.0);
        let on = |way: DVec3| lies.dot(way);
        (
            off,
            wrung.max(more),
            DVec3::new(on(self.site.east), on(self.site.up()), lies.length()),
        )
    }

    /// Where on the bench's middle, clear of what lies there, the line of sight goes through
    /// between two of its boards.
    fn gap(&self) -> DVec3 {
        let c = &self.view.session.connection;
        let depth = |at: DVec3| {
            let camera = self.camera(at);
            let hit = c
                .aim(camera.position, camera.forward(), 4.0)
                .map(|a| a.point);
            hit.map_or(0.0, |p| (at - p).dot(self.site.up()))
        };
        let (deep, at) = (-10..=10)
            .flat_map(|z| (-100..=100).map(move |x| (0.002 * f64::from(x), 0.01 * f64::from(z))))
            .map(|(x, z)| self.site.at(x, TOP_HEIGHT, z))
            .map(|at| (depth(at), at))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .expect("somewhere");
        let off = at - self.site.at(0.0, TOP_HEIGHT, 0.0);
        let north = self.site.east.cross(self.site.up());
        println!(
            "gap {:.3} along {:.3} across, {deep:.3} m deep",
            off.dot(self.site.east),
            off.dot(north)
        );
        assert!(deep > 0.1, "a gap to see through: {deep} m deep");
        at
    }
}

/// The saw put down looking through a gap between the bench's boards lies on them, not pressed
/// down between them till the bench broke; and what is aimed farther than the arm goes is laid as
/// far as it goes, never gliding on alone. The hand has each till it lies there.
#[test]
fn a_tool_put_down_is_in_the_hand_till_it_lies_on_the_bench() {
    let mut player = Player::new();
    let before = player.view.session.connection.kinds.len();
    let through = player.gap();
    let far = player.site.at(-0.45, TOP_HEIGHT, 0.12);
    let near = player.site.at(0.45, TOP_HEIGHT, -0.15);
    let mut faults = Vec::new();
    for (word, at) in [("scribe", near), ("bow saw", through), ("knife", far)] {
        let mut put = player.puts(word, at);
        for _ in 1..TRIES {
            if player.slowest < STALLED {
                break;
            }
            put = player.puts(word, at);
        }
        let (off, wrung, lies) = put;
        let told = format!(
            "{word}: the hand {off:.3} m off, wrung {wrung:.0} deg, {:.3} over the top",
            lies.y
        );
        println!("{told}");
        if off > 0.03 || wrung > 3.0 || !(0.0..0.12).contains(&lies.y) {
            faults.push(told);
        }
    }
    let after = player.view.session.connection.kinds.len();
    assert!(
        after == before,
        "the bench broke: {before} bodies, {after} now"
    );
    assert!(faults.is_empty(), "{faults:#?}");
}
