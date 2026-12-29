//! The cog bench as a game (G3.1 phase 2 step 3): `creeer_client --cog`. A creative
//! singleplayer game whose world is the staged bench `creeer_server::play::cog::cog_world`
//! makes ready at its start: bench nailed, gear blank against the hook, holdfast jammed past
//! its edge, settled. The player appears at its front looking at the clamped blank, walking,
//! in first person, mid-morning: the handover the headless `--play-bench cog` ends at, played
//! by hand with the normal controls, camera and physics.
//!
//! Temporary: the world is hosted in this process and left unsaved — leaving drops it, and
//! the player's own world file is never read or written by this launch.

use crate::planet_view::PlanetView;
use creeer_math::glam::DVec3;
use creeer_render::Camera;
use creeer_server::play::cog::{CogSite, cog_world};
use creeer_server::world::load_terrain;

/// The sun's height when the game starts (°): mid-morning, long shadows across the bench.
const SUN: f64 = 35.0;
/// Stand cleanly clear of the bench front and stone pad, with the whole blank
/// and bench top inside leaning reach (`reach::stooped`).
const STAND: f64 = 0.625;

/// A creative game on the reference planet with the cog bench staged at its spawn.
///
/// # Errors
/// If the planet cannot be loaded.
pub fn view() -> Result<(PlanetView, CogSite), String> {
    let data = crate::content::data();
    let terrain = load_terrain(&data, crate::planet_net::PLANET)?;
    let (world, site) = cog_world(terrain);
    start_at_bench(world, site)
}

/// A game in `world`, the player at the front of its bench.
///
/// # Errors
/// If the world cannot be hosted.
pub(crate) fn start_at_bench(
    mut world: creeer_server::ServerWorld,
    site: CogSite,
) -> Result<(PlanetView, CogSite), String> {
    world.prepare_workpiece(site.slab)?;
    // The player starts at the bench's front, ready for hand work (staging: avatars appear
    // at `set_spawn` from now on, as a scene played elsewhere than the spawn does).
    let feet = world.ground_under(bench_stand(&site));
    world.set_spawn(feet);
    let view = hosted(world, &site)?;
    Ok((view, site))
}

/// Where the player stands at the bench's front, on the ground's level.
pub fn bench_stand(site: &CogSite) -> DVec3 {
    site.ground - site.north * STAND + site.east * site.slab_centre().x
}

/// `world` hosted in this process, the player walking in first person, mid-morning.
pub(crate) fn hosted(
    world: creeer_server::ServerWorld,
    site: &CogSite,
) -> Result<PlanetView, String> {
    let mut view = PlanetView::hosting(world)?;
    view.walking = true;
    view.first_person = true;
    view.day_fraction = crate::planet_shot::day_for_sun(&view, site.ground.normalize(), SUN);
    Ok(view)
}

/// The camera at the player's eyes where they start, looking at the clamped blank on the bench.
pub fn camera(site: &CogSite) -> Camera {
    let up = site.up();
    let eye = creeer_sim::reach::eye(
        bench_stand(site) + up * creeer_sim::character::heights().0,
        up,
    );
    let c = site.slab_centre();
    let target = site.at(c.x, c.y + CogSite::SLAB_THICK * 0.5, c.z);
    crate::planet_camera::place(eye, (target - eye).normalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_server::client::Status;

    /// The camera aims at the clamped blank's centre, from the player's standing eyes.
    #[test]
    fn camera_aims_at_the_blank() {
        let site = CogSite {
            bench: creeer_net::entity::EntityId(0),
            slab: creeer_net::entity::EntityId(1),
            holdfast: creeer_net::entity::EntityId(2),
            ground: DVec3::new(0.0, 100.0, 0.0),
            east: DVec3::X,
            north: DVec3::Z,
        };
        let cam = camera(&site);
        let up = site.up();
        let eye = creeer_sim::reach::eye(
            bench_stand(&site) + up * creeer_sim::character::heights().0,
            up,
        );
        let c = site.slab_centre();
        let target = site.at(c.x, c.y, c.z);
        let dir = (target - eye).normalize();
        assert!(
            cam.forward().dot(dir) > 0.98,
            "the camera looks at the blank"
        );
    }

    /// The launch starts the staged bench game: the player joined at the bench's front,
    /// walking in first person mid-morning, and the clamped blank is there to aim at
    /// (headless: the windowed play itself is manual).
    #[test]
    fn startup_stages_the_cog_bench() {
        let (mut view, site) = view().expect("the cog bench game starts");
        assert!(view.walking, "walking mode");
        assert!(view.first_person, "first person");
        let up = site.up();
        let up_sun = view.sun_direction().dot(up);
        let rising = view.sun_direction_at(view.day_fraction + 1e-3).dot(up) > up_sun;
        assert!(rising, "the sun is still rising");
        assert!(
            (up_sun - creeer_math::det::sin(SUN.to_radians())).abs() < 0.02,
            "the sun stands {} deg at start",
            creeer_math::det::asin(up_sun).to_degrees()
        );
        let stand = bench_stand(&site);
        let avatar = {
            let start = std::time::Instant::now();
            let zero = (DVec3::ZERO, false, DVec3::ZERO);
            loop {
                view.session.update(0.01, zero);
                let c = &view.session.connection;
                if c.status() == &Status::Joined
                    && c.avatar().is_some()
                    && c.poses().contains_key(&site.bench)
                    && c.poses().contains_key(&site.slab)
                    && c.solids.contains_key(&site.slab)
                {
                    break;
                }
                assert!(
                    start.elapsed() < std::time::Duration::from_secs(20),
                    "never joined"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            view.session.connection.avatar().expect("the player joined")
        };
        let off = avatar.position - stand;
        assert!(
            off.reject_from(up).length() < 0.8,
            "the player stands at the bench front"
        );
        let c = &view.session.connection;
        let eye = creeer_sim::reach::eye(stand + up * creeer_sim::character::heights().0, up);
        let blank = site.slab_centre();
        let target = site.at(blank.x, blank.y, blank.z);
        let hit = c
            .aim(eye, (target - eye).normalize(), 4.0)
            .expect("the ray meets the bench");
        assert!(hit.body.is_some(), "the bench is aimed at");
        assert!(hit.distance < 3.0);

        use crate::bindings::Action;
        let mut cam = camera(&site);
        let wait = |v: &mut PlanetView, ready: &dyn Fn(&PlanetView) -> bool| {
            let start = std::time::Instant::now();
            loop {
                v.session.update(0.016, (DVec3::ZERO, false, DVec3::ZERO));
                if ready(v) {
                    break;
                }
                assert!(
                    start.elapsed() < std::time::Duration::from_secs(20),
                    "missing server response"
                );
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
        };
        view.act(Action::Tool4, &cam);
        wait(&mut view, &|v| {
            v.tool_in_hand()
                && v.session
                    .connection
                    .own_load()
                    .is_some_and(|id| v.session.connection.items.contains_key(&id))
        });
        let held = view.session.connection.own_load().unwrap();
        assert_eq!(
            crate::hud_seen::held_name(&view).as_deref(),
            Some("bow saw")
        );
        let centre = view.session.connection.avatar().unwrap().position;
        let eye = creeer_sim::reach::eye(centre, centre.normalize());
        let c_local = site.slab_centre();
        let blank_top = site.at(c_local.x, c_local.y + CogSite::SLAB_THICK * 0.5, c_local.z);
        cam = crate::planet_camera::place(eye, (blank_top - eye).normalize());
        let away = crate::planet_camera::place(cam.position, -cam.forward());
        assert!(!view.try_enter_bench(&away) && !view.bench.is_active());
        let target = view.aimed_now(&cam).unwrap();
        assert_eq!(
            target.aimed.body,
            Some(site.slab),
            "target={target:?}, slab_pose={:?}, eye={eye:?}, blank_top={blank_top:?}",
            view.session.connection.poses().get(&site.slab)
        );
        assert!(crate::app::drag_stream::streamable(
            &view.session.connection,
            target.aimed.body
        ));
        let before = view.session.connection.stance_seq;
        // (The bench view itself, which Take opens for a blade worked by aiming; a saw leans in
        // over its line instead, ADR-0129: checked at the end.)
        assert!(view.try_enter_bench(&cam) && view.bench.is_active());
        wait(&mut view, &|v| v.session.connection.stance_seq != before);
        let c = &view.session.connection;
        assert_eq!(c.stance.as_ref().map(|s| s.body), Some(site.slab));
        assert_eq!(c.own_load(), Some(held));
        // Pressing G leaves focus cleanly without dropping the held tool.
        let before = view.session.connection.stance_seq;
        view.act(Action::Take, &cam);
        assert!(view.bench.exiting(), "G starts leaving focus");
        wait(&mut view, &|v| v.session.connection.stance_seq != before);
        assert!(view.session.connection.stance.is_none(), "stance cleared");
        assert_eq!(view.session.connection.own_load(), Some(held));
        let mut tmp = crate::planet_camera::place(cam.position, cam.forward());
        assert!(
            view.follow_bench(&mut tmp, 0.25, (cam.position, cam.forward()))
                .is_none()
        );
        assert!(!view.bench.is_active());
        // Pressing G on the built workbench top beside the blank focuses on site.bench.
        let c_local = site.slab_centre();
        let bench_pt = site.at(c_local.x - 0.24, 0.90, -0.20);
        let bench_cam =
            crate::planet_camera::place(cam.position, (bench_pt - cam.position).normalize());
        let bench_target = view.aimed_now(&bench_cam).expect("aims at bench top");
        assert_eq!(bench_target.aimed.body, Some(site.bench));
        let before = view.session.connection.stance_seq;
        assert!(view.try_enter_bench(&bench_cam) && view.bench.is_active());
        wait(&mut view, &|v| v.session.connection.stance_seq != before);
        let c = &view.session.connection;
        assert_eq!(c.stance.as_ref().map(|s| s.body), Some(site.bench));
        assert_eq!(c.own_load(), Some(held));
        let before = view.session.connection.stance_seq;
        view.act(Action::Take, &bench_cam);
        assert!(view.bench.exiting());
        wait(&mut view, &|v| v.session.connection.stance_seq != before);
        assert!(view.session.connection.stance.is_none());
        assert_eq!(view.session.connection.own_load(), Some(held));
        // Take with the saw in hand puts it down where aimed: no bench view.
        let _ = view.follow_bench(&mut tmp, 0.25, (cam.position, cam.forward()));
        assert!(!view.bench.is_active());
        view.act(Action::Take, &bench_cam);
        assert!(!view.bench.is_active() && view.holding.holding());
    }

    /// Walking up against the workbench must never freeze the avatar in the
    /// coupled solver; strafing and stepping back move away cleanly.
    #[test]
    fn walking_into_the_bench_never_freezes_the_avatar() {
        let data = crate::content::data();
        let terrain = load_terrain(&data, crate::planet_net::PLANET).expect("terrain");
        let (mut world, site) = cog_world(terrain);
        world.prepare_workpiece(site.slab).expect("blank");
        let feet = world.ground_under(bench_stand(&site));
        world.set_spawn(feet);
        let av = world.avatar_of("p");
        let walk = |w: &mut creeer_server::ServerWorld, dir: DVec3, ticks: usize| {
            for _ in 0..ticks {
                w.steer(
                    av,
                    &creeer_net::message::AvatarInput {
                        walk: dir * 3.0,
                        ..Default::default()
                    },
                );
                w.step();
            }
        };
        let pos = |w: &creeer_server::ServerWorld| {
            w.world.bodies[w.index(av).unwrap()].structure.position[0]
        };
        walk(&mut world, DVec3::ZERO, 20);
        walk(&mut world, site.north, 40);
        walk(&mut world, DVec3::ZERO, 20);
        let against = pos(&world);
        walk(&mut world, site.east, 30);
        let after_east = pos(&world);
        assert!(
            (after_east - against).dot(site.east) > 0.01,
            "strafing beside the bench moved: {:.4} m",
            (after_east - against).dot(site.east)
        );
        walk(&mut world, -site.north, 30);
        let after_back = pos(&world);
        assert!(
            (after_back - after_east).dot(-site.north) > 0.10,
            "backing away from the bench moved: {:.4} m",
            (after_back - after_east).dot(-site.north)
        );
        assert!(
            !world.person(av).is_some_and(|p| p.fallen()),
            "avatar stayed on its feet"
        );
    }

    /// Holding a made tool at the bench leaves `Holding` unsteered so WASD
    /// movement stays responsive and `G` enters and leaves focus cleanly.
    #[test]
    fn holding_saw_at_the_bench_keeps_walking_responsive_and_focus_working() {
        use crate::bindings::Action;
        let (mut view, site) = view().expect("the cog bench loads");
        let mut cam = camera(&site);
        let start = std::time::Instant::now();
        loop {
            view.session
                .update(0.016, (DVec3::ZERO, false, DVec3::ZERO));
            let c = &view.session.connection;
            if c.avatar().is_some() && c.solids.contains_key(&site.slab) {
                break;
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(20));
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        let step_frame = |v: &mut PlanetView, cam: &mut Camera, axes: (f64, f64)| {
            let walk = v.walk(cam, axes, 3.0);
            v.holding
                .update_with_draft(cam, &mut v.session.connection, Some(&mut v.draft));
            v.session.update(0.016, (walk, false, DVec3::ZERO));
            let _ = v.follow(cam, 0.016);
            std::thread::sleep(std::time::Duration::from_millis(16));
        };
        for _ in 0..10 {
            step_frame(&mut view, &mut cam, (0.0, 0.0));
        }
        view.act(Action::Tool4, &cam);
        let start = std::time::Instant::now();
        while !(view.tool_in_hand()
            && view
                .session
                .connection
                .own_load()
                .is_some_and(|id| view.session.connection.items.contains_key(&id)))
        {
            assert!(start.elapsed() < std::time::Duration::from_secs(20));
            step_frame(&mut view, &mut cam, (0.0, 0.0));
        }
        assert!(
            !view.holding.holding(),
            "made tools are carried at the side, never steered by Holding"
        );
        let centre = view.session.connection.avatar().unwrap().position;
        let eye = creeer_sim::reach::eye(centre, centre.normalize());
        let sc = site.slab_centre();
        let blank_top = site.at(sc.x, sc.y + CogSite::SLAB_THICK * 0.5, sc.z);
        cam = crate::planet_camera::place(eye, (blank_top - eye).normalize());
        let before = view.session.connection.stance_seq;
        assert!(view.try_enter_bench(&cam) && view.bench.is_active());
        let start = std::time::Instant::now();
        while view.session.connection.stance_seq == before {
            assert!(start.elapsed() < std::time::Duration::from_secs(20));
            step_frame(&mut view, &mut cam, (0.0, 0.0));
        }
        assert_eq!(
            view.session.connection.stance.as_ref().map(|s| s.body),
            Some(site.slab)
        );
        view.leave_bench(&cam);
        for _ in 0..15 {
            step_frame(&mut view, &mut cam, (0.0, 0.0));
        }
        assert!(!view.bench.is_active());
        let p0 = view.session.connection.avatar().unwrap().position;
        for _ in 0..30 {
            step_frame(&mut view, &mut cam, (-1.0, 0.0));
        }
        let p1 = view.session.connection.avatar().unwrap().position;
        assert!(
            (p1 - p0).dot(-site.north) > 0.15,
            "backing away while holding the saw moved: {:.3} m",
            (p1 - p0).dot(-site.north)
        );
    }
}
