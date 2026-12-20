use super::*;

fn held() -> Holding {
    Holding {
        load: Some(EntityId(5)),
        ..Holding::default()
    }
}

#[test]
fn nothing_held_takes_no_keys_wheel_or_mouse() {
    let mut h = Holding::default();
    assert!(!h.key(Action::Turn, true) && !h.key(Action::StandOrLay, true));
    assert!(!h.key(Action::Roll, true) && !h.key(Action::Brace, true));
    assert!(!h.wheel(1.0));
    assert_eq!(h.mouse((10.0, 0.0)), (false, 1.0));
}

#[test]
fn r_queues_stand_or_lay_and_z_rolls_a_quarter_turn() {
    let mut h = held();
    assert!(h.key(Action::StandOrLay, true));
    assert!(h.pending_stand_or_lay);
    assert!(h.key(Action::Roll, true));
    assert!((h.pending_roll - FRAC_PI_2).abs() < 1e-12);
}

#[test]
fn wheel_moves_distance_closer_and_farther_or_rolls_with_q() {
    let mut h = held();
    let start = h.distance();
    assert!(h.wheel(1.0));
    assert!((h.distance() - (start + DIST_NOTCH)).abs() < 1e-12);
    h.key(Action::Fine, true);
    assert!(h.wheel(1.0));
    assert!((h.distance() - (start + DIST_NOTCH * (1.0 + FINE))).abs() < 1e-12);
    assert_eq!(h.mouse((0.0, 0.0)), (false, FINE));
    // Q + wheel rolls smoothly without changing distance.
    let dist_before_roll = h.distance();
    h.key(Action::Turn, true);
    assert!(h.wheel(2.0));
    assert!((h.distance() - dist_before_roll).abs() < 1e-12);
    assert!((h.pending_roll - 2.0 * ROLL_NOTCH * FINE).abs() < 1e-12);
    // Bounds respected.
    h.key(Action::Turn, false);
    h.key(Action::Fine, false);
    for _ in 0..100 {
        h.wheel(-1.0);
    }
    assert!((h.distance() - MIN_HOLD_DIST).abs() < 1e-12);
    for _ in 0..100 {
        h.wheel(1.0);
    }
    assert!((h.distance() - reach::PLACING).abs() < 1e-12);
}

#[test]
fn h_toggles_brace_and_frees_mouse() {
    let mut h = held();
    h.key(Action::Turn, true);
    assert_eq!(h.mouse((50.0, -25.0)), (true, 1.0));
    assert!((h.pending_yaw - 50.0 * PER_PIXEL).abs() < 1e-12);
    assert!((h.pending_pitch + 25.0 * PER_PIXEL).abs() < 1e-12);
    // Braced: mouse is free to aim at crossings, even if Q is pressed.
    assert!(h.key(Action::Brace, true));
    assert!(h.braced());
    assert_eq!(h.mouse((50.0, 0.0)), (false, 1.0));
    assert!(h.key(Action::Brace, true));
    assert!(!h.braced() && h.resync);
}

#[test]
fn q_let_go_of_with_nothing_held_does_not_stick_for_next_part() {
    let mut h = held();
    h.key(Action::Turn, true);
    h.load = None;
    assert!(!h.key(Action::Turn, false));
    h.load = Some(EntityId(6));
    assert_eq!(h.mouse((10.0, 0.0)), (false, 1.0));
}

fn run(view: &mut crate::planet_view::PlanetView, secs: f64) {
    let end = Instant::now() + std::time::Duration::from_secs_f64(secs);
    while Instant::now() < end {
        view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn joined_view() -> crate::planet_view::PlanetView {
    let mut view = crate::planet_view::PlanetView::singleplayer(true).expect("a singleplayer game");
    view.walking = true;
    let joined = Instant::now();
    while view.session.connection.status() != &creeer_server::client::Status::Joined {
        assert!(
            joined.elapsed() < std::time::Duration::from_secs(15),
            "never joined"
        );
        run(&mut view, 0.05);
    }
    view
}

fn drop_kit(view: &mut crate::planet_view::PlanetView, name: &str, drop_at: DVec3) -> EntityId {
    use creeer_net::message::Command;
    let kit = creeer_sim::items::kit::kit(&creeer_data::Data::base()).expect("the kit");
    let item =
        u8::try_from(kit.iter().position(|k| k.name == name).expect(name)).expect("kit index fits");
    view.send(Command::Kit { item, at: drop_at });
    run(view, 1.5);
    let own = view
        .session
        .connection
        .welcome
        .as_ref()
        .expect("joined")
        .avatar;
    view.session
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
        .expect("dropped item present")
}

fn eye_aim(view: &crate::planet_view::PlanetView, at: DVec3) -> (DVec3, DVec3, Camera) {
    let avatar = view.session.connection.avatar().expect("avatar");
    let up = avatar.position.normalize();
    let eye = creeer_sim::reach::eye(avatar.position, up);
    (
        avatar.position,
        up,
        crate::planet_view::place(eye, (at - eye).normalize()),
    )
}

fn pose_of(
    view: &crate::planet_view::PlanetView,
    part: EntityId,
) -> Option<creeer_net::interp::Pose> {
    view.session.connection.poses().get(&part).copied()
}

/// A stringer carried to a staked slot is guided in by the outline (the jig) and,
/// let go there, settles flush in it (LAWS 8/9, review blockers 1–4): the whole live
/// path stake → kit part → grab → aim at the slot → guided travel → drop → flush rest.
#[test]
fn a_stringer_carried_to_a_staked_slot_is_guided_in_and_settles_flush() {
    use crate::draft_site::StakedFolio;
    use creeer_building::draft::Folio;
    use creeer_math::glam::{DMat3, DVec3};
    use std::time::Duration;

    let mut view = joined_view();
    let terrain = std::sync::Arc::clone(&view.terrain);
    let ground =
        |p: DVec3| p.normalize() * (terrain.planet().datum.radius(p) + terrain.surface_height(p));
    let avatar = view.session.connection.avatar().expect("avatar");
    let (east, north) =
        creeer_terrain::geology::deposits::tangent_frame(avatar.position.normalize());
    // Stake the starter footbridge with its origin on the ground 1.7 m east: its first
    // slot (the 3 m stringer, centre 75 mm up) then rests on the ground along east.
    let origin_pos = ground(avatar.position + east * 1.7);
    let up = origin_pos.normalize();
    let origin = creeer_math::Frame64::new(
        origin_pos,
        DQuat::from_mat3(&DMat3::from_cols(east, up, east.cross(up))).normalize(),
    );
    view.draft.pad.folio = Folio::starter_footbridge();
    view.draft.staked = Some(StakedFolio {
        origin,
        active_sheet: Some(0),
        snapping: true,
    });
    let slot = view.draft.pad.folio.world_slots(origin, Some(0))[0].clone();
    // Drop the kit stringer 0.8 m north of the avatar and let it settle.
    let drop_at = ground(avatar.position + north * 0.8) + avatar.position.normalize() * 0.2;
    let part = drop_kit(&mut view, "stringer", drop_at);
    fn flush_of(
        view: &crate::planet_view::PlanetView,
        part: EntityId,
        slot: &creeer_building::draft::WorldSlot,
    ) -> Option<(f64, f64)> {
        let pose = pose_of(view, part)?;
        Some((
            (pose.position - slot.centre).length(),
            (pose.orientation * DVec3::X).dot(slot.axis()).abs(),
        ))
    }
    // Take it as a player does: aim at it and press Take.
    let (_, _, camera) = eye_aim(&view, pose_of(&view, part).expect("stringer pose").position);
    view.grab_or_drop(&camera);
    run(&mut view, 0.5);
    assert_eq!(
        view.session.connection.own_load(),
        Some(part),
        "the stringer is taken"
    );
    // Aim at the slot and carry: the jig engages and draws the part in, flush. The
    // budget is in simulated iterations, not wall time (the suite runs in parallel;
    // a wall deadline flakes under load while sim time crawls).
    let mut engaged_seen = false;
    let mut seated_iters = 0_u32;
    for _iter in 0..6000 {
        let (_, up, camera) = eye_aim(&view, slot.centre);
        // Turn the part to the slot with Q (pending yaw), as a player would, until the
        // jig captures it (the kit part lies at the planet frame's yaw, not the slot's).
        if view.draft.engaged.is_none()
            && let Some(pose) = pose_of(&view, part)
        {
            let axis_now = pose.orientation * DVec3::X;
            let dir = if axis_now.dot(slot.axis()) < 0.0 {
                -slot.axis()
            } else {
                slot.axis()
            };
            let angle = creeer_math::det::atan2(axis_now.cross(dir).dot(up), axis_now.dot(dir));
            view.holding.pending_yaw = -angle;
        }
        view.holding.update_with_draft(
            &camera,
            &mut view.session.connection,
            Some(&mut view.draft),
        );
        view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(Duration::from_millis(10));
        engaged_seen |= view.draft.engaged == Some((0, 0));
        // Seated in the jig for a second (the hands' plan at rest, as a player waits
        // a beat before letting go), not merely passing through the slot pose.
        let seated = flush_of(&view, part, &slot).is_some_and(|(d, a)| d < 0.04 && a > 0.98);
        seated_iters = if seated { seated_iters + 1 } else { 0 };
        if seated_iters >= 100 {
            break;
        }
        assert!(
            _iter < 5999,
            "never guided in: engaged {engaged_seen} (now {:?}), at {:?}",
            view.draft.engaged,
            flush_of(&view, part, &slot)
        );
    }
    assert!(engaged_seen, "the jig engaged on the way in");
    assert_eq!(view.draft.engaged, Some((0, 0)), "still engaged seated");
    // Let go there: it settles flush in the slot and stays.
    let (_, _, camera) = eye_aim(&view, slot.centre);
    view.grab_or_drop(&camera);
    run(&mut view, 1.5);
    let settled = pose_of(&view, part).expect("stringer pose");
    run(&mut view, 0.5);
    let later = pose_of(&view, part).expect("stringer pose");
    let (dist, align) = flush_of(&view, part, &slot).expect("stringer pose");
    assert!(
        dist < 0.08 && align > 0.97,
        "flush in the slot: dist {dist}, align {align}, off {}",
        later.position - slot.centre
    );
    assert!(
        (later.position - settled.position).length() < 0.01,
        "settled, not still moving"
    );
}

/// Blocker (review of fix-carry): a board the two-hands rule claims (3.5 kg deck board,
/// bounding radius 0.58 m) but the grab at its balance point tells one-handed must stay
/// across both hands after one client `Holding` update — the one-hand diagonal in
/// `holding.rs` must not re-tilt what `initial_hold` (`place.rs`) turned across.
#[test]
fn a_two_hand_board_grabbed_end_on_stays_across_after_one_holding_update() {
    let mut view = joined_view();
    let terrain = std::sync::Arc::clone(&view.terrain);
    let ground =
        |p: DVec3| p.normalize() * (terrain.planet().datum.radius(p) + terrain.surface_height(p));
    let avatar = view.session.connection.avatar().expect("avatar");
    let up0 = avatar.position.normalize();
    // The board's long axis as it spawns (world +x levelled), dropped end-on ahead.
    let long = DVec3::X.reject_from(up0).normalize();
    let drop_at = ground(avatar.position + long * 0.9) + up0 * 0.2;
    let part = drop_kit(&mut view, "deck board", drop_at);
    let at = pose_of(&view, part).expect("pose").position;
    let (_, _, camera) = eye_aim(&view, at);
    view.grab_or_drop(&camera);
    run(&mut view, 0.5);
    assert_eq!(
        view.session.connection.own_load(),
        Some(part),
        "the board is taken"
    );
    // One client holding update, looking along the board as taken (end-on).
    let at = pose_of(&view, part).expect("pose").position;
    let (pos, up, camera) = eye_aim(&view, at);
    let heading = (at - pos).reject_from(up).normalize();
    view.holding.update(&camera, &mut view.session.connection);
    let axis = view.holding.orientation * DVec3::X;
    assert!(
        axis.dot(heading).abs() < 0.35 && axis.dot(up).abs() < 0.35,
        "held axis {axis} re-tilted off across (heading {heading}, up {up})"
    );
}

#[test]
fn compact_handheld_max_distance_clamps_wheel_within_arm_reach() {
    let mut h = held();
    h.max_distance = 0.72;
    for _ in 0..50 {
        h.wheel(1.0);
    }
    assert!((h.distance() - 0.72).abs() < 1e-12);
}

/// M4 (audit-client): opening the inventory while Q-turning lets the turn keys go.
#[test]
fn mouse_motion_over_the_inventory_does_not_turn_the_held_part() {
    use crate::bindings::Action;
    use crate::planet_view::PlanetView;
    let mut view = PlanetView::singleplayer(true).expect("a singleplayer game");
    view.holding.load = Some(EntityId(5));
    assert!(view.holding.key(Action::Turn, true));
    assert!(view.holding.key(Action::Fine, true));
    let camera = creeer_render::Camera::new(DVec3::ZERO);
    assert!(view.act(Action::Inventory, &camera), "inventory toggles");
    assert!(view.inventory, "the inventory is open");
    assert!(
        !view.holding.turning && !view.holding.fine,
        "turn keys let go"
    );
    let (turned, _) = view.holding.mouse((100.0, 50.0));
    assert!(!turned && view.holding.pending_yaw == 0.0 && view.holding.pending_pitch == 0.0);
}

#[test]
fn made_tool_in_hand_is_not_steered_or_braced_by_holding() {
    use creeer_net::entity::{Carried, Kind};
    use creeer_net::message::{Hold, ItemLook, ItemView};
    let mut view = joined_view();
    let c = &mut view.session.connection;
    let own = c.welcome.as_ref().expect("joined").avatar;
    let tool = EntityId(99);
    let Some(Kind::Character { carries, .. }) = c.kinds.get_mut(&own) else {
        panic!("own character missing");
    };
    *carries = Some(Carried::new(tool, DVec3::ZERO, true));
    let camera = Camera::new(DVec3::ZERO);
    let stale = Hold {
        offset: DVec3::X,
        turn: DQuat::IDENTITY,
        steady: true,
    };
    let tool_view = ItemView {
        text: "bow frame".into(),
        word: "tool".into(),
        colour: None,
        mass: 1.0,
        room: 0.0,
        swing: 0.0,
    };
    for has_look in [true, false] {
        c.items.clear();
        c.inventory.hands = (!has_look).then(|| tool_view.clone());
        if has_look {
            c.items.insert(
                tool,
                ItemLook {
                    word: "bow frame".into(),
                    parts: vec![],
                    mass: 1.0,
                    grip: Some(DVec3::ZERO),
                    swing: None,
                    drag_engages: false,
                },
            );
        }
        view.holding.load = Some(tool);
        view.holding.manual_brace = true;
        view.holding.nailed = Some(Instant::now());
        view.holding.pending_roll = 1.0;
        c.record();
        c.set_hold(Some(stale));
        c.input(DVec3::ZERO, false, DVec3::ZERO);
        assert_eq!(c.take_recording().last().and_then(|a| a.hold), Some(stale));
        view.holding.update(&camera, c);
        assert!(!view.holding.holding() && !view.holding.braced() && !view.holding.pinned());
        assert!(!view.holding.manual_brace && view.holding.nailed.is_none());
        assert_eq!(view.holding.pending_roll, 0.0);
        assert!(
            !view.holding.key(Action::Turn, true) && !view.holding.key(Action::StandOrLay, true)
        );
        assert!(!view.holding.key(Action::Roll, true) && !view.holding.key(Action::Brace, true));
        assert!(!view.holding.wheel(1.0) && view.holding.mouse((10.0, 0.0)) == (false, 1.0));
        c.input(DVec3::ZERO, false, DVec3::ZERO);
        assert_eq!(c.take_recording().last().and_then(|a| a.hold), None);
    }
}
