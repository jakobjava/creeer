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
    let box_solid = |half| {
        SolidBody::from_base(
            SolidBase::Box {
                half,
                surface: FaceSurface::CutWood,
            },
            "spruce_c24",
            500.0,
            Some(DVec3::X),
        )
    };
    let (slab, piece) = (
        box_solid(DVec3::new(0.4, 0.05, 0.25)),
        box_solid(DVec3::new(0.15, 0.026, 0.15)),
    );
    let measured = bench_top(
        &slab,
        DVec3::new(0.0, 0.85, 0.0),
        DQuat::IDENTITY,
        DVec3::new(0.0, 0.9, 0.0),
        DVec3::ZERO,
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
    let (pos, fwd) = cam.pose(DVec3::new(0.0, 1.0, -0.55)).expect("bench pose");
    assert!(fwd.dot(measured.up) < -0.8, "pitched down: {fwd}");
    let piece_pos = measured.point + measured.up * 0.026;
    let depth = measured.up.cross(measured.tangent).normalize();
    let mut errors: Vec<f64> = Vec::new();
    for a in [-0.12, -0.06, 0.0, 0.06, 0.12] {
        for b in [-0.1, -0.05, 0.0, 0.05, 0.1] {
            let aim_at = piece_pos + measured.up * 0.026 + depth * a + measured.tangent * b;
            let dir = (aim_at - pos).normalize();
            if let Some(h) = piece.raycast(pos - piece_pos, dir, 2.0) {
                errors.push((piece_pos + h.point - aim_at).length());
            }
        }
    }
    errors.sort_by(|a, b| a.total_cmp(b));
    assert_eq!(errors.len(), 25, "every grid ray met the workpiece");
    assert!(errors[errors.len() / 2] <= 0.005, "median over 5 mm gate");
    assert!(*errors.last().unwrap() <= 0.005, "max over 5 mm gate");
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
            twist: 0.0,
        }],
        mass: 1.0,
        grip: None,
        swing: None,
        drag_engages: false,
        edge: None,
        jaws: None,
        head: String::new(),
        hollow: None,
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
        drag_engages: false,
        edge: None,
        jaws: None,
        head: String::new(),
        hollow: None,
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

#[test]
fn frame_boxes_measures_slatted_structure_and_skips_broken_members() {
    let mut nodes = Vec::new();
    let mut members = Vec::new();
    let mut radii = Vec::new();
    let mut boxes = Vec::new();
    // 10 slatted top boards (0.11 x 0.055 x 0.56 m) at y = 0.90 m top.
    for i in 0u8..10 {
        let x = -0.595 + f64::from(i) * 0.132;
        let a = u32::try_from(nodes.len()).unwrap();
        nodes.push(DVec3::new(x, 0.8725, -0.28));
        nodes.push(DVec3::new(x, 0.8725, 0.28));
        members.push([a, a + 1]);
        radii.push(0.055);
        boxes.push(Some(([0.055, 0.0275], DVec3::X)));
    }
    // Small hook batten at y = 0.92 m top (area 0.011 m² < 0.10 m²).
    let h = u32::try_from(nodes.len()).unwrap();
    nodes.push(DVec3::new(-0.225, 0.91, -0.2675));
    nodes.push(DVec3::new(0.225, 0.91, -0.2675));
    members.push([h, h + 1]);
    radii.push(0.0125);
    boxes.push(Some(([0.0125, 0.01], DVec3::Z)));
    // One broken board above the bench that must be ignored.
    let b = u32::try_from(nodes.len()).unwrap();
    nodes.push(DVec3::new(0.0, 0.95, -0.28));
    nodes.push(DVec3::new(0.0, 0.95, 0.28));
    members.push([b, b + 1]);
    radii.push(0.055);
    boxes.push(Some(([0.2, 0.02], DVec3::X)));
    let frame = Frame {
        nodes,
        members,
        radius: 0.055,
        radii,
        boxes,
    };
    let pose = Pose {
        position: DVec3::ZERO,
        orientation: DQuat::IDENTITY,
    };
    let mut broken = BTreeSet::new();
    broken.insert(11);
    let measured = frame_boxes(&frame, pose, Some(&broken));
    assert_eq!(measured.len(), 11, "broken member skipped");
    let top = bench_top_boxes(
        &measured,
        DVec3::new(0.0, 0.90, -0.10),
        DVec3::ZERO,
        DVec3::new(0.0, 1.45, -0.50),
    )
    .expect("slatted structure frame qualifies");
    assert!((top.point.y - 0.90).abs() < 1e-9);
    assert!((top.area - 0.616).abs() < 1e-6);
    assert!(top.tangent.x.abs() > 0.99);
}

#[test]
fn failed_focus_tells_player_to_step_closer_or_aim_at_a_surface() {
    use creeer_net::message::ItemView;
    use creeer_server::client::Aimed;
    let mut view = joined_view();
    for _ in 0..500 {
        if !view.session.connection.poses().is_empty() {
            break;
        }
        view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let c = &mut view.session.connection;
    let (id, pose) = c.poses().into_iter().next().expect("pose arrived");
    let centre = c.avatar().expect("avatar").position;
    let up = centre.normalize();
    let (u, v) = up.any_orthonormal_pair();
    let top_at = centre - up * (creeer_sim::character::heights().0 - 0.90) + u * 1.4;
    let inv = pose.orientation.inverse();
    let (lc, lu, lv) = (inv * (top_at - up * 0.02 - pose.position), inv * u, inv * v);
    let frame = Frame {
        nodes: vec![lc - lu * 0.5, lc + lu * 0.5],
        members: vec![[0, 1]],
        radius: 0.05,
        radii: vec![0.05],
        boxes: vec![Some(([0.30, 0.02], lv))],
    };
    c.solids.remove(&id);
    c.kinds.insert(id, Kind::Structure(frame));
    let (camera, tick) = (Camera::new(centre), c.drawn_at());
    let key = (camera.position, camera.forward(), tick.to_bits());
    let note_of = |v: &mut PlanetView| v.session.connection.noted.take().map(|n| n.0);
    *view.aim_cache.borrow_mut() = Some((
        key.0,
        key.1,
        key.2,
        Some(crate::planet_aim::Target {
            aimed: Aimed {
                body: Some(id),
                point: top_at,
                distance: 1.4,
                seen: tick,
            },
            what: String::new(),
            from_hands: 1.4,
            in_reach: true,
            loose: None,
            tree: None,
            mass: None,
        }),
    ));
    assert!(!view.try_enter_bench(&camera));
    assert_eq!(note_of(&mut view).as_deref(), Some("Step closer to focus"));
    view.session.connection.inventory.hands = Some(ItemView {
        text: String::new(),
        word: "tool".into(),
        colour: None,
        mass: 1.0,
        room: 0.0,
        swing: 0.0,
    });
    assert!(view.tool_in_hand(), "hands word fallback detects a tool");
    *view.aim_cache.borrow_mut() = Some((key.0, key.1, key.2, None));
    assert!(!view.try_enter_bench(&camera));
    assert_eq!(
        note_of(&mut view).as_deref(),
        Some("Aim at a work surface to focus")
    );
    view.session.connection.inventory.hands = None;
    assert!(!view.try_enter_bench(&camera));
    assert!(note_of(&mut view).is_none(), "no note empty-handed");
}
