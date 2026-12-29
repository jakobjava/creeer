//! What is put down is turned by the wheel with G held (ADR-0143).

use super::*;
use creeer_math::glam::DQuat;

/// A notch of the wheel (rad).
const NOTCH: f64 = std::f64::consts::TAU / 24.0;

impl Player {
    /// G pressed at `at` with something in hand, and held till it hangs over its place there.
    fn aims(&mut self, at: DVec3) {
        let camera = self.camera(at);
        self.view.grab_or_drop(&camera);
        assert!(self.view.holding.is_placing(), "put down");
        self.looks(at, 1.6);
    }

    /// The wheel turned `notches`, one after another: how far off the hand was at most (m).
    fn wheels(&mut self, at: DVec3, notches: i32) -> f64 {
        (0..notches.abs())
            .map(|_| {
                self.view.holding.turns_round(f64::from(notches.signum()));
                self.looks(at, 0.3).0
            })
            .fold(0.0, f64::max)
    }

    /// How what is in hand or lay there is turned, seen from above against `was` (rad), and where.
    fn lies(&self, id: EntityId, was: DQuat) -> (f64, DVec3, DQuat) {
        let pose = self.view.session.connection.poses()[&id];
        let by = pose.orientation * was.inverse();
        let turned = 2.0 * creeer_math::det::atan2(by.xyz().dot(self.site.up()), by.w);
        let turned = (turned + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        (turned, pose.position, pose.orientation)
    }

    fn bodies(&self) -> usize {
        self.view.session.connection.kinds.len()
    }
}

/// A tool held over its place is turned there by the wheel, in the hand all the while, and lies so
/// let go; and so does a board. Aimed off the bench's edge and back over it, it goes over the edge
/// and not up through the bench.
#[test]
fn what_is_put_down_lies_as_the_wheel_turned_it() {
    let mut player = Player::new();
    let before = player.bodies();
    let at = player.site.at(0.45, TOP_HEIGHT, -0.15);
    let id = player.tool("scribe").0;
    player.takes("scribe");
    let mut turned = 0.0;
    for _ in 0..TRIES {
        player.taken(at);
        player.aims(at);
        let (_, place, was) = player.lies(id, DQuat::IDENTITY);
        let over = (place - at).dot(player.site.up());
        assert!((0.02..0.08).contains(&over), "held {over:.3} m over it");
        player.slowest = 0.0;
        let off = player.wheels(at, 3);
        turned = player.lies(id, was).0;
        player.view.holding.release_placing();
        player.looks(at, 1.5);
        let (lies, place, _) = player.lies(id, was);
        println!("scribe: {turned:.3} rad, lies {lies:.3}, the hand {off:.3} m off");
        let over = (place - at).dot(player.site.up());
        assert_eq!(player.view.session.connection.own_load(), None);
        assert!((0.0..0.05).contains(&over), "lies {over:.3} m over it");
        assert!((lies - turned).abs() < 0.1, "{turned} held, {lies} lying");
        if player.slowest < STALLED {
            assert!(off < 0.03, "the hand {off:.3} m off");
            break;
        }
        player.takes("scribe");
    }
    assert!((turned.abs() - 3.0 * NOTCH).abs() < 0.1, "turned {turned}");

    // The knife, off the near edge and back over it.
    player.takes("knife");
    let id = player.tool("knife").0;
    let on = player.site.at(0.1, TOP_HEIGHT, 0.0);
    player.taken(on);
    player.aims(on);
    let north = player.site.at(0.0, 0.0, 1.0) - player.site.at(0.0, 0.0, 0.0);
    let (mut inside, mut below) = (0.0f64, 0.0f64);
    let mut was = std::time::Instant::now();
    for k in 0..240 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        // Out to the feet, a while there, and back.
        let out = (f64::from(k) / 60.0)
            .min(1.0)
            .min(f64::from(180 - k) / 60.0);
        let at = player.site.at(0.1, TOP_HEIGHT, -0.55 * out.max(0.0));
        let now = std::time::Instant::now();
        let dt = (now - std::mem::replace(&mut was, now)).as_secs_f64();
        player.frame(at, dt);
        let lies = player.lies(id, DQuat::IDENTITY).1 - player.site.at(0.0, TOP_HEIGHT, 0.0);
        let deep = -lies.dot(player.site.up());
        below = below.max(deep);
        // (Within the thickness of its top: on the ground a little under its edge it may lie.)
        if lies.dot(north).abs() < 0.27 && deep < 0.12 {
            inside = inside.max(deep);
        }
    }
    println!("knife: {below:.3} m below the top, {inside:.3} m within it");
    player.view.holding.release_placing();
    player.looks(on, 2.0);
    assert_eq!(player.bodies(), before, "the bench broke");
    assert!(below > 0.3, "went to the ground before it: {below}");
    assert!(inside < 0.02, "went through the bench: {inside}");
}

/// G let go as they step after it, aimed farther on: they come there, stand, and lay it down.
/// (Nothing ended that step any more: they walked on for ever, the saw bound to the hand.)
#[test]
fn let_go_of_on_the_step_after_it_it_is_laid_and_they_stand() {
    let mut player = Player::new();
    let near = player.site.at(0.3, TOP_HEIGHT, -0.15);
    player.takes("scribe");
    player.taken(near);
    player.aims(near);
    let me = |p: &Player| p.view.session.connection.avatar().expect("avatar").position;
    let mut on = 0.3;
    while player.view.holding.steps_to_lay().is_none() {
        on -= 0.02;
        assert!(on > -1.0, "they never stepped after it");
        player.looks(player.site.at(on, TOP_HEIGHT, -0.15), 0.05);
    }
    let (at, from) = (player.site.at(on, TOP_HEIGHT, -0.15), me(&player));
    player.view.holding.release_placing();
    player.looks(at, 4.0);
    let went = (me(&player) - from).length();
    println!("aimed at {on:.2}, went {went:.2} m");
    assert_eq!(
        player.view.session.connection.own_load(),
        None,
        "still held"
    );
    assert!(player.view.holding.steps_to_lay().is_none() && went < 1.2);
}

/// A board, held in both hands, is turned by the wheel as well, all the way round.
#[test]
fn a_board_put_down_lies_as_the_wheel_turned_it() {
    let mut player = Player::new();
    let before = player.bodies();
    let c = &player.view.session.connection;
    let id = *c.solids.keys().next().expect("the board");
    let at = c.poses()[&id].position;
    let camera = player.camera(at);
    player.view.grab_or_drop(&camera);
    // (It leapt 17 cm from one frame to the next, and swept the hook off the bench.)
    let (mut was, mut leapt) = (player.lies(id, DQuat::IDENTITY).1, 0.0);
    let begun = std::time::Instant::now();
    while begun.elapsed().as_secs_f64() < 1.5 {
        player.looks(at, 0.02);
        let now = player.lies(id, DQuat::IDENTITY).1;
        leapt = f64::max(leapt, (now - std::mem::replace(&mut was, now)).length());
    }
    println!("board: picked up, {leapt:.3} m at most in 20 ms");
    assert!(leapt < 0.12, "leapt {leapt:.3} m");
    assert_eq!(player.view.session.connection.own_load(), Some(id));
    let to = player.site.at(0.2, TOP_HEIGHT + 0.03, 0.0);
    // Aimed at a gap between the bench's boards, on the side of one, it lies over it: not at the
    // foot of that side as of a wall, half its length away.
    let c = &player.view.session.connection;
    let sides = c.resting_sides();
    let so = player.lies(id, DQuat::IDENTITY).2;
    let far = (-28..=100).map(|k| {
        let camera = player.camera(player.site.at(0.003 * f64::from(k), TOP_HEIGHT, 0.0));
        let (eye, way) = (camera.position, camera.forward());
        let aimed = player.site.at(0.003 * f64::from(k), TOP_HEIGHT, 0.0);
        let spot = c.resting_spot(eye, way, (so, false), &sides);
        let spot = spot.expect("a place on the bench").0;
        (spot - aimed).reject_from(player.site.up()).length()
    });
    let far = far.fold(0.0, f64::max);
    assert!(far < 0.06, "laid {far:.3} m beside where it was aimed");
    // (Straight there, from either way it hung, its end took the hook off the bench's edge.)
    for near in [0.3, 0.15] {
        let to = player.site.at(near, TOP_HEIGHT + 0.03, 0.0);
        player.looks(to, 0.7);
        player.aims(to);
        player.view.holding.release_placing();
        player.looks(to, 2.0);
        assert_eq!(
            player.bodies(),
            before,
            "put down at {near}: the bench broke"
        );
        let camera = player.camera(player.lies(id, DQuat::IDENTITY).1);
        player.view.grab_or_drop(&camera);
        player.looks(to, 1.5);
        assert_eq!(player.view.session.connection.own_load(), Some(id));
    }
    player.looks(to, 0.5);
    player.aims(to);
    let was = player.lies(id, DQuat::IDENTITY).2;
    player.wheels(to, 6);
    let turned = player.lies(id, was).0;
    player.view.holding.release_placing();
    player.looks(to, 2.5);
    let (lies, place, _) = player.lies(id, was);
    println!("board: {turned:.3} rad, lies {lies:.3} at {place}");
    assert_eq!(player.view.session.connection.own_load(), None);
    assert!((turned.abs() - 6.0 * NOTCH).abs() < 0.15, "turned {turned}");
    assert!((lies - turned).abs() < 0.15, "{turned} held, {lies} lying");
    assert_eq!(player.bodies(), before, "the bench broke");
}

/// How far round an arm turns what it puts down, as the player's wheel does (ADR-0143): a handle
/// at each of these places before the body, a notch of 15 degrees at a time.
#[test]
fn an_arm_turns_what_it_puts_down_a_good_way_round() {
    let mut animator = Animator::default();
    animator.set_hands(engineer());
    let feet = -creeer_sim::character::heights().0;
    for (x, z) in [
        (0.0, 0.4),
        (-0.25, 0.4),
        (0.25, 0.4),
        (0.0, 0.6),
        (-0.3, 0.6),
    ] {
        let at = DVec3::new(x, feet + TOP_HEIGHT + 0.02, z);
        let body = (DVec3::ZERO, DVec3::Y, DVec3::Z);
        let able = |k: i32, was: f64| {
            let turn = DQuat::from_rotation_y((f64::from(k) * 15.0 - 90.0).to_radians());
            let work = crate::work_view::gripped(at, turn, 0.014);
            let lain = animator
                .lays_so(body, (turn, &work), Some(was))
                .expect("hands");
            (lain.able && lain.short < 0.02).then_some(lain.roll)
        };
        let round: String = (0..24)
            .map(|k| if able(k, 2.3).is_some() { '#' } else { '.' })
            .collect();
        println!("{x:5} {z}: {round}");
        let most = round.split('.').map(str::len).max().unwrap_or(0);
        let all = round.matches('#').count();
        assert!(most >= 6 && all >= 10, "at {x} {z}: {round}");
    }
}
