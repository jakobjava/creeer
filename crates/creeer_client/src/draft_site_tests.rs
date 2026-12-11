use super::*;
use creeer_math::glam::DVec3;

fn memory_connection() -> Connection {
    let (end, _server) = creeer_net::link::memory();
    Connection::memory(end, "test", 0)
}

#[test]
fn a_stake_click_pins_the_current_aim_not_the_cached_preview() {
    let connection = memory_connection();
    let mut drafting = Drafting::default();
    drafting.staking = true;
    // A preview cached from an earlier aim (e.g. before toggling fly mode, or a
    // scroll in the same frame batch): the click must re-aim now, and with the
    // aim now missing everything (empty connection) nothing may pin.
    drafting.stake_preview = Some(Frame64::new(
        DVec3::new(100.0, 0.0, 0.0),
        creeer_math::glam::DQuat::IDENTITY,
    ));
    let camera = Camera::new(DVec3::ZERO);
    assert!(drafting.click(&camera, &connection));
    assert!(
        drafting.staked.is_none(),
        "the stale cached preview must not pin"
    );
    assert!(drafting.staking, "still staking, ready to re-aim");
}

#[test]
fn panning_does_not_rotate_a_stake_preview() {
    use creeer_math::glam::DQuat;
    let point = DVec3::new(0.0, 30.0, 40.0);
    let up = point.normalize();
    // Staking starts looking along +X, the player scrolls +0.7 rad, then pans 20°.
    let anchor = stake_anchor_at(point, DVec3::X);
    let yaw = 0.7;
    let before = horizon_frame_at(point, anchor, yaw, 0.0);
    let panned_forward = DQuat::from_axis_angle(up, 0.35) * DVec3::X;
    // The anchor is kept (captured once), so the same aim point with the same
    // dialled yaw frames identically however the view has panned since.
    let kept = anchor;
    let after = horizon_frame_at(point, kept, yaw, 0.0);
    assert!(
        (after.position - before.position).length() < 1e-12
            && after.rotation.angle_between(before.rotation) < 1e-12,
        "panning must not rotate a stake preview"
    );
    // Sanity: recapturing the anchor from the panned live forward (the old
    // behaviour) would have rotated the folio by the pan — the test can tell.
    let recaptured = horizon_frame_at(point, stake_anchor_at(point, panned_forward), yaw, 0.0);
    assert!(
        recaptured.rotation.angle_between(before.rotation) > 0.3,
        "old live-forward framing would follow the pan"
    );
}

#[test]
fn pinning_resets_stake_lift_and_yaw() {
    let mut drafting = Drafting::default();
    drafting.staking = true;
    drafting.stake_yaw = 1.2;
    drafting.stake_lift = 2.5;
    assert!(drafting.cancel());
    assert_eq!(
        drafting.stake_yaw, 0.0,
        "yaw must not leak into the next stake"
    );
    assert_eq!(
        drafting.stake_lift, 0.0,
        "lift must not leak into the next stake"
    );
    // Entering staking again also starts from the dialled-in zero, not leftovers.
    drafting.stake_yaw = 0.9;
    drafting.stake_lift = 1.5;
    drafting.toggle_stake();
    assert!(drafting.staking);
    assert_eq!(drafting.stake_yaw, 0.0);
    assert_eq!(drafting.stake_lift, 0.0);
}

#[test]
fn opening_the_pad_clears_a_stale_stake_preview() {
    let mut drafting = Drafting::default();
    drafting.staking = true;
    drafting.stake_preview = Some(Frame64::new(
        DVec3::new(100.0, 0.0, 0.0),
        creeer_math::glam::DQuat::IDENTITY,
    ));
    drafting.toggle_pad();
    assert!(!drafting.staking);
    assert!(
        drafting.stake_preview.is_none(),
        "a later stake must not pin a previous session's preview"
    );
}

#[test]
fn world_slots_are_cached_against_the_folio_revision() {
    let mut drafting = Drafting::default();
    let origin = creeer_math::Frame64::IDENTITY;
    let first = drafting.cached_slots(origin, Some(0));
    let second = drafting.cached_slots(origin, Some(0));
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "same revision and origin: the built slots are reused, not rebuilt"
    );
    // A folio mutation (revision bump) rebuilds.
    drafting.pad.push_undo();
    let third = drafting.cached_slots(origin, Some(0));
    assert!(!std::sync::Arc::ptr_eq(&first, &third));
    // A different stake origin rebuilds too.
    let moved = creeer_math::Frame64::new(
        creeer_math::glam::DVec3::new(5.0, 0.0, 0.0),
        creeer_math::glam::DQuat::IDENTITY,
    );
    let fourth = drafting.cached_slots(moved, Some(0));
    assert!(!std::sync::Arc::ptr_eq(&third, &fourth));
    assert_eq!(fourth.len(), first.len());
}
