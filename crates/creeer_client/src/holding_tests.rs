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

/// A stringer carried to a staked slot is guided in by the outline (the jig) and,
/// let go there, settles flush in it (LAWS 8/9, review blockers 1–4): the whole live
/// path stake → kit part → grab → aim at the slot → guided travel → drop → flush rest.
#[test]
fn a_stringer_carried_to_a_staked_slot_is_guided_in_and_settles_flush() {
    use crate::draft_site::StakedFolio;
    use crate::planet_view::PlanetView;
    use creeer_building::draft::Folio;
    use creeer_math::glam::{DMat3, DVec3};
    use creeer_net::message::Command;
    use std::time::{Duration, Instant};

    fn run(view: &mut PlanetView, secs: f64) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    let mut view = PlanetView::singleplayer(true).expect("a singleplayer game");
    view.walking = true;
    let joined = Instant::now();
    while view.session.connection.status() != &creeer_server::client::Status::Joined {
        assert!(joined.elapsed() < Duration::from_secs(15), "never joined");
        run(&mut view, 0.05);
    }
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
    let kit = creeer_sim::items::kit::kit(&creeer_data::Data::base()).expect("the kit");
    let stringer = u8::try_from(
        kit.iter()
            .position(|k| k.name == "stringer")
            .expect("a stringer in the kit"),
    )
    .expect("kit index fits");
    let drop_at = ground(avatar.position + north * 0.8) + avatar.position.normalize() * 0.2;
    view.send(Command::Kit {
        item: stringer,
        at: drop_at,
    });
    run(&mut view, 1.5);
    let own = view
        .session
        .connection
        .welcome
        .as_ref()
        .expect("joined")
        .avatar;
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
        .expect("the stringer is there");
    fn pose_of(view: &PlanetView, part: EntityId) -> Option<creeer_net::interp::Pose> {
        view.session.connection.poses().get(&part).copied()
    }
    fn flush_of(
        view: &PlanetView,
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
    let avatar = view.session.connection.avatar().expect("avatar");
    let up = avatar.position.normalize();
    let eye = creeer_sim::reach::eye(avatar.position, up);
    let at = pose_of(&view, part).expect("stringer pose").position;
    let camera = crate::planet_view::place(eye, (at - eye).normalize());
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
        let avatar = view.session.connection.avatar().expect("avatar");
        let up = avatar.position.normalize();
        let eye = creeer_sim::reach::eye(avatar.position, up);
        let camera = crate::planet_view::place(eye, (slot.centre - eye).normalize());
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
    let avatar = view.session.connection.avatar().expect("avatar");
    let up = avatar.position.normalize();
    let eye = creeer_sim::reach::eye(avatar.position, up);
    let camera = crate::planet_view::place(eye, (slot.centre - eye).normalize());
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
    use crate::planet_view::PlanetView;
    use creeer_net::message::Command;
    use std::time::{Duration, Instant};

    fn run(view: &mut PlanetView, secs: f64) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    let mut view = PlanetView::singleplayer(true).expect("a singleplayer game");
    view.walking = true;
    let joined = Instant::now();
    while view.session.connection.status() != &creeer_server::client::Status::Joined {
        assert!(joined.elapsed() < Duration::from_secs(15), "never joined");
        run(&mut view, 0.05);
    }
    let terrain = std::sync::Arc::clone(&view.terrain);
    let ground =
        |p: DVec3| p.normalize() * (terrain.planet().datum.radius(p) + terrain.surface_height(p));
    let avatar = view.session.connection.avatar().expect("avatar");
    let up0 = avatar.position.normalize();
    // The board's long axis as it spawns (world +x levelled), dropped end-on ahead.
    let long = DVec3::X.reject_from(up0).normalize();
    let kit = creeer_sim::items::kit::kit(&creeer_data::Data::base()).expect("the kit");
    let board = u8::try_from(
        kit.iter()
            .position(|k| k.name == "deck board")
            .expect("a deck board"),
    )
    .expect("kit index fits");
    let drop_at = ground(avatar.position + long * 0.9) + up0 * 0.2;
    view.send(Command::Kit {
        item: board,
        at: drop_at,
    });
    run(&mut view, 1.5);
    let own = view
        .session
        .connection
        .welcome
        .as_ref()
        .expect("joined")
        .avatar;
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
    let pose = |view: &PlanetView| {
        view.session
            .connection
            .poses()
            .get(&part)
            .copied()
            .expect("pose")
    };
    let avatar = view.session.connection.avatar().expect("avatar");
    let up = avatar.position.normalize();
    let eye = creeer_sim::reach::eye(avatar.position, up);
    let camera = crate::planet_view::place(eye, (pose(&view).position - eye).normalize());
    view.grab_or_drop(&camera);
    run(&mut view, 0.5);
    assert_eq!(
        view.session.connection.own_load(),
        Some(part),
        "the board is taken"
    );
    // One client holding update, looking along the board as taken (end-on).
    let heading = (pose(&view).position - avatar.position)
        .reject_from(up)
        .normalize();
    let camera = crate::planet_view::place(eye, (pose(&view).position - eye).normalize());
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

/// M4 (audit-client): opening the inventory while Q-turning a held part lets the
/// turn keys go, so mouse travel over the inventory window cannot rotate it.
#[test]
fn mouse_motion_over_the_inventory_does_not_turn_the_held_part() {
    use crate::bindings::Action;
    use crate::planet_view::PlanetView;
    use std::time::{Duration, Instant};

    let mut view = PlanetView::singleplayer(true).expect("a singleplayer game");
    view.walking = true;
    let joined = Instant::now();
    while view.session.connection.status() != &creeer_server::client::Status::Joined {
        assert!(joined.elapsed() < Duration::from_secs(15), "never joined");
        view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(Duration::from_millis(10));
    }
    view.holding.load = Some(EntityId(5));
    assert!(view.holding.key(Action::Turn, true));
    assert!(view.holding.key(Action::Fine, true));
    let avatar = view.session.connection.avatar().expect("avatar");
    let camera = crate::planet_view::place(
        avatar.position + avatar.position.normalize() * 1.0,
        DVec3::NEG_Z,
    );
    assert!(view.act(Action::Inventory, &camera), "inventory toggles");
    assert!(view.inventory, "the inventory is open");
    assert!(!view.holding.turning, "opening it let Q go");
    assert!(!view.holding.fine, "and Ctrl with it");
    let (turned, _) = view.holding.mouse((100.0, 50.0));
    assert!(!turned, "mouse over the inventory is not a turn");
    assert_eq!(view.holding.pending_yaw, 0.0);
    assert_eq!(view.holding.pending_pitch, 0.0);
}

/// m13 (audit-client): a wheel choice that opens an overlay releases the held
/// keys and buttons exactly as the key path to the same overlay does.
#[test]
fn wheel_opened_overlays_release_held_keys_like_the_key_paths() {
    use crate::action_wheel::WheelChoice;
    use crate::bindings::Action;
    use crate::planet_view::PlanetView;

    let mut view = PlanetView::singleplayer(true).expect("a singleplayer game");
    view.holding.load = Some(EntityId(5));
    assert!(view.holding.key(Action::Turn, true));
    assert!(view.holding.key(Action::Fine, true));
    view.shift = true;
    view.swing_held = true;
    view.mech.left_held = true;
    view.mech.open = true;
    let mut screen = crate::menu::Screen::default();
    crate::hud::apply_wheel(WheelChoice::DraftPaper, &mut view, &mut screen);
    assert!(view.draft.pad.open, "the pad opened");
    assert!(!view.mech.open, "and the mech palette closed (one path)");
    assert!(!view.holding.turning, "Q let go");
    assert!(!view.holding.fine, "Ctrl let go");
    assert!(!view.shift, "Shift let go");
    assert!(!view.swing_held, "the held swing let go");
    assert!(!view.mech.left_held, "the crank button let go");
}
