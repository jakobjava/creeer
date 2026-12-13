use super::*;
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};

fn top() -> BenchTop {
    BenchTop {
        point: DVec3::new(0.0, 0.9, 0.0),
        up: DVec3::Y,
        tangent: DVec3::X,
        area: 0.4,
        span_min: -0.4,
        span_max: 0.4,
    }
}

fn entered() -> BenchCam {
    BenchCam {
        top: Some(top()),
        body: Some(EntityId(3)),
        stance_centre: DVec3::new(0.0, 1.0, -0.55),
        ..BenchCam::default()
    }
}

#[test]
fn the_wheel_slides_the_anchor_along_the_top_and_no_farther() {
    let mut cam = entered();
    assert!(cam.wheel(4.0));
    assert!((cam.anchor().expect("anchored").x - 0.2).abs() < 1e-12);
    assert!(cam.wheel(100.0));
    assert!(
        (cam.anchor().expect("anchored").x - 0.4).abs() < 1e-12,
        "clamped at the top's end"
    );
    assert!(cam.wheel(-100.0));
    assert!((cam.anchor().expect("anchored").x + 0.4).abs() < 1e-12);
    let mut off = BenchCam::default();
    assert!(!off.wheel(1.0), "no slide without a stance");
}

#[test]
fn the_look_slows_to_the_bench_gain_as_it_settles() {
    let mut cam = entered();
    assert!(
        (cam.gain() - 1.0).abs() < 1e-12,
        "walking pace until settled"
    );
    cam.fade = 1.0;
    assert!(
        (cam.gain() - GAIN).abs() < 1e-12,
        "a third of the pace at the bench"
    );
    cam.look(1000.0, 0.0);
    assert!(
        cam.look_yaw <= -0.1 && cam.look_yaw >= -LOOK_MAX.0,
        "turned right, clamped: {}",
        cam.look_yaw
    );
    cam.look(0.0, -1000.0);
    assert!(cam.look_pitch > 0.0, "mouse up looks up about the anchor");
}

#[test]
fn bench_rays_land_on_the_workpiece_where_the_aim_paths_agree() {
    // Aim accuracy at the bench (step 4's gate, at the aim seam): rays
    // from the bench camera pose, pitched down at the workpiece solid on
    // the top, meet the same surface the world-pose raycast (the server
    // aim's own transform) finds — the connection-level median is
    // measured in `creeer_server`'s aim tests.
    let slab = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.4, 0.05, 0.25),
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        500.0,
        Some(DVec3::X),
    );
    let piece = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.026, 0.15),
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        500.0,
        Some(DVec3::X),
    );
    let feet = DVec3::ZERO;
    let measured = bench_top(
        &slab,
        DVec3::new(0.0, 0.85, 0.0),
        DQuat::IDENTITY,
        DVec3::new(0.0, 0.9, 0.0),
        feet,
        DVec3::new(0.0, 1.45, -0.4),
    )
    .expect("the slab is a bench top");
    let mut cam = BenchCam {
        top: Some(measured),
        body: Some(EntityId(1)),
        stance_centre: DVec3::new(0.0, 1.0, -0.55),
        fade: 1.0,
        ..BenchCam::default()
    };
    let avatar = DVec3::new(0.0, 1.0, -0.55);
    let (pos, fwd) = cam.pose(avatar).expect("bench pose");
    assert!(
        fwd.dot(measured.up) < -0.8,
        "pitched down at the anchor: {fwd}"
    );
    // A grid of rays about the bench forward, at the workpiece sitting
    // on the top (its centre at the anchor, top 0.026 over the slab).
    let piece_pos = measured.point + measured.up * 0.026;
    let depth = measured.up.cross(measured.tangent).normalize();
    let mut errors: Vec<f64> = Vec::new();
    for a in [-0.12, -0.06, 0.0, 0.06, 0.12] {
        for b in [-0.1, -0.05, 0.0, 0.05, 0.1] {
            let aim_at = piece_pos + measured.up * 0.026 + depth * a + measured.tangent * b;
            let dir = (aim_at - pos).normalize();
            // Client surface point: the solid raycast in world pose.
            let hit_world = piece
                .raycast(pos - piece_pos, dir, 2.0)
                .map(|h| piece_pos + h.point);
            let err = match hit_world {
                Some(p) => (p - aim_at).length(),
                None => f64::INFINITY,
            };
            if err.is_finite() {
                errors.push(err);
            }
        }
    }
    errors.sort_by(|a, b| a.total_cmp(b));
    assert_eq!(errors.len(), 25, "every grid ray met the workpiece");
    let median = errors[errors.len() / 2];
    let max = *errors.last().expect("nonempty");
    println!(
        "bench ray grid: {} rays, median {median:.4} m, max {max:.4} m",
        errors.len()
    );
    assert!(median <= 0.005, "median {median} m over the 5 mm gate");
    assert!(max <= 0.005, "max {max} m: every ray met where aimed");
    // The entry snapshot blends from the walking pose: unblended until
    // aimed, the fade is what the follow applies (gain checked above).
    cam.fade = 0.0;
    assert!((cam.gain() - 1.0).abs() < 1e-12);
}

/// REVIEW #2 (fix round 1): the fade-out must land on the *live* walking
/// pose of this frame, not the pose snapshotted at entry — pressing W and
/// walking ~0.2 m during the 0.15 s fade must not end in a camera pop.
#[test]
fn the_fade_blends_toward_the_live_pose_not_the_entry_snapshot() {
    let bench = (DVec3::new(0.0, 1.4, -0.3), DVec3::new(0.0, -0.87, 0.5));
    // Fully out (fade 0): exactly the live pose — and it is whichever live
    // pose this frame computed (the avatar walked on), not a stored one.
    let live_a = (DVec3::new(0.0, 1.68, 0.0), DVec3::NEG_Z);
    let (pos, fwd) = blend_pose(live_a, bench, 0.0);
    assert!(
        (pos - live_a.0).length() < 1e-12,
        "at fade 0 the camera is the live pose"
    );
    assert!((fwd - live_a.1).length() < 1e-12);
    let live_b = (
        DVec3::new(0.2, 1.68, -0.2),
        DVec3::new(0.2, 0.0, -0.98).normalize(),
    );
    let (pos, _) = blend_pose(live_b, bench, 0.0);
    assert!(
        (pos - live_b.0).length() < 1e-12,
        "the endpoint moved with the avatar"
    );
    // Fully in (fade 1): exactly the bench pose; midway: between the two.
    let (pos, _) = blend_pose(live_b, bench, 1.0);
    assert!((pos - bench.0).length() < 1e-12);
    let (pos, _) = blend_pose(live_b, bench, 0.5);
    assert!((pos - live_b.0.lerp(bench.0, 0.5)).length() < 1e-12);
}

/// REVIEW #3 (fix round 1): the client tell for "a tool in hand" must match
/// the server's (`Carry::tool`, item is `Made`): a grip-less catalogue tool
/// look still means a tool — Take at a bench must enter the stance path,
/// never fall through to `grab_or_drop` and drop the tool.
#[test]
fn a_gripless_catalogue_tool_is_a_tool_not_a_body_to_drop() {
    use creeer_net::message::{ItemLook, Part};
    let catalogue = ItemLook {
        word: "axe".into(),
        // A made thing's pieces, as told — but no grip recorded on this look.
        parts: vec![Part {
            at: DVec3::ZERO,
            turn: DQuat::IDENTITY,
            half: DVec3::splat(0.05),
            colour: [1, 2, 3],
            mass: 0.5,
        }],
        mass: 1.0,
        grip: None,
        swing: None,
    };
    assert!(
        holds_tool(Some(&catalogue), true),
        "a made thing's pieces are a tool, grip or not"
    );
    // Look not yet arrived, but the server's inventory tells of an item in
    // the hands: that is exactly a just-taken catalogue tool.
    assert!(holds_tool(None, true), "an item in hand, look or not");
    // A single piece in the hands is a body (the server refuses it too):
    // its look is present, partless and gripless.
    let piece = ItemLook {
        word: "stone".into(),
        parts: Vec::new(),
        mass: 0.3,
        grip: None,
        swing: None,
    };
    assert!(!holds_tool(Some(&piece), true), "a held piece is a body");
    assert!(
        !holds_tool(Some(&piece), false),
        "and stays one however the inventory reads"
    );
    // A made tool with its grip recorded: still a tool (unchanged).
    let gripped = ItemLook {
        grip: Some(DVec3::ZERO),
        ..catalogue
    };
    assert!(holds_tool(Some(&gripped), true));
    assert!(!holds_tool(None, false), "empty hands hold no tool");
}

/// REVIEW #2: the player's own body hides only once the camera has actually
/// arrived at the bench (mid-fade it is still the walking camera).
#[test]
fn the_own_body_hides_only_once_the_bench_camera_has_arrived() {
    assert!(
        !arrived(0.0),
        "at the walking pose the body is drawn as usual"
    );
    assert!(!arrived(0.4), "still mostly the walking camera");
    assert!(arrived(0.6), "mostly the bench camera now");
    assert!(arrived(1.0), "at the bench");
}

fn joined_view() -> PlanetView {
    use std::time::{Duration, Instant};
    let mut view = PlanetView::singleplayer(true).expect("a singleplayer game");
    view.walking = true;
    let joined = Instant::now();
    while view.session.connection.status() != &creeer_server::client::Status::Joined {
        assert!(joined.elapsed() < Duration::from_secs(15), "never joined");
        view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(Duration::from_millis(10));
    }
    view
}

fn at_bench(view: &mut PlanetView) {
    let centre = view.session.connection.avatar().expect("avatar").position;
    view.bench.top = Some(top());
    view.bench.body = Some(EntityId(3));
    view.bench.fade = 1.0;
    view.bench.stance_centre = centre;
}

/// m9 (audit-client): toggling walk to fly leaves the bench view at once, so
/// toggling back cannot snap back to a stale bench pose.
#[test]
fn toggling_to_fly_leaves_the_bench_view() {
    use crate::bindings::Action;
    let mut view = joined_view();
    at_bench(&mut view);
    let camera = Camera::new(view.bench.stance_centre);
    assert!(view.act(Action::WalkOrFly, &camera));
    assert!(!view.walking, "now flying");
    assert!(!view.bench.is_active(), "the bench view is left");
    assert!(view.act(Action::WalkOrFly, &camera));
    assert!(view.walking, "walking again");
    assert!(!view.bench.is_active(), "and the bench does not snap back");
}

/// m10 entry (round 1/item 5d): down never enters — proven non-vacuously by
/// the identical standing setup entering (control). The setup is a real
/// grabbed kit board carried low as the steered load (its pose is the one
/// `try_enter_bench` measures), with a slab solid inserted for its id and
/// the aim cache seeded to that body, so every guard but `fallen` passes.
#[test]
fn a_fallen_player_never_enters_the_bench_view() {
    use creeer_net::message::Command;
    use creeer_server::client::Aimed;
    use std::time::{Duration, Instant};
    fn run(view: &mut PlanetView, secs: f64) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let mut view = joined_view();
    let terrain = std::sync::Arc::clone(&view.terrain);
    let ground =
        |p: DVec3| p.normalize() * (terrain.planet().datum.radius(p) + terrain.surface_height(p));
    let avatar = view.session.connection.avatar().expect("avatar");
    let up0 = avatar.position.normalize();
    let north = creeer_terrain::geology::deposits::tangent_frame(up0).1;
    let kit = creeer_sim::items::kit::kit(&creeer_data::Data::base()).expect("the kit");
    let board = u8::try_from(
        kit.iter()
            .position(|k| k.name == "deck board")
            .expect("a deck board"),
    )
    .expect("kit index fits");
    let drop_at = ground(avatar.position + north * 0.8) + up0 * 0.2;
    view.send(Command::Kit {
        item: board,
        at: drop_at,
    });
    run(&mut view, 1.5);
    let own = view.session.connection.welcome.as_ref().expect("joined").avatar;
    let part = view
        .session
        .connection
        .poses()
        .into_iter()
        .filter(|(id, _)| *id != own)
        .min_by(|a, b| {
            (a.1.position - drop_at)
                .length()
                .total_cmp(&(b.1.position - drop_at).length())
        })
        .map(|(id, _)| id)
        .expect("the board is there");
    let avatar = view.session.connection.avatar().expect("avatar");
    let up = avatar.position.normalize();
    let eye = reach::eye(avatar.position, up);
    let at = view
        .session
        .connection
        .poses()
        .get(&part)
        .expect("board pose")
        .position;
    let camera = crate::planet_view::place(eye, (at - eye).normalize());
    view.grab_or_drop(&camera);
    run(&mut view, 0.5);
    assert_eq!(view.session.connection.own_load(), Some(part), "board taken");
    // Carry it low and ahead, flat: the steered pose `try_enter_bench` measures.
    view.holding.set_distance(1.3);
    let heading = (at - avatar.position).reject_from(up).normalize_or(DVec3::X);
    let down = crate::planet_view::place(eye, (heading * 0.42 - up * 0.91).normalize());
    // Let the hands' plan carry the load down to the pitched target (it lags
    // a heavy board by seconds of simulated time).
    for _ in 0..300 {
        view.holding.update(&down, &mut view.session.connection);
        view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(Duration::from_millis(10));
    }
    let avatar = view.session.connection.avatar().expect("avatar");
    let up = avatar.position.normalize();
    let pose = view
        .session
        .connection
        .poses()
        .get(&part)
        .copied()
        .expect("load pose");
    let slab = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.4, 0.05, 0.25),
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        500.0,
        Some(DVec3::X),
    );
    view.session.connection.solids.insert(part, slab);
    let solid = view.session.connection.solids.get(&part).expect("slab");
    let feet = avatar.position - up * creeer_sim::character::heights().0;
    let shoulders = reach::shoulders(avatar.position, up);
    let aim_point = pose.position + up * 0.05;
    assert!(
        bench_top(solid, pose.position, pose.orientation, aim_point, feet, shoulders).is_some(),
        "setup measures as a bench top (pose {pose:?}, height {:.2}, level {:.3})",
        (aim_point - feet).dot(up),
        (pose.orientation * DVec3::Y).dot(up)
    );
    let target = crate::planet_aim::Target {
        aimed: Aimed {
            body: Some(part),
            point: aim_point,
            distance: (down.position - aim_point).length(),
            seen: view.session.connection.drawn_at(),
        },
        what: "worked timber".into(),
        from_hands: (aim_point - reach::hands(avatar.position, up)).length(),
        in_reach: true,
        loose: None,
        tree: None,
        mass: None,
    };
    *view.aim_cache.borrow_mut() = Some((
        down.position,
        down.forward(),
        view.session.connection.drawn_at().to_bits(),
        Some(target),
    ));
    assert!(!view.bench.is_active(), "inactive before any entry attempt");
    view.session.connection.fallen = true;
    assert!(!view.try_enter_bench(&down), "down: no predicted entry");
    assert!(!view.bench.is_active(), "still inactive while down");
    view.session.connection.fallen = false;
    assert!(
        view.try_enter_bench(&down),
        "standing, identical setup: entry (the control)"
    );
    assert!(view.bench.is_active(), "the control entered");
}

/// m10 stay (round 1/item 5d): falling while at the bench leaves it.
#[test]
fn a_fallen_player_does_not_stay_in_the_bench_view() {
    let mut view = joined_view();
    at_bench(&mut view);
    view.session.connection.fallen = true;
    let mut camera = Camera::new(view.bench.stance_centre);
    let live = (camera.position, DVec3::NEG_Z);
    let _ = view.follow_bench(&mut camera, 0.016, live);
    assert!(view.bench.exiting(), "falling leaves the bench view");
}
