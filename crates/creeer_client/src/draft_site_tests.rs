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
