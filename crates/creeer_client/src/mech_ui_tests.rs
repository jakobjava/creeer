use super::*;
use creeer_math::glam::DVec3;
use creeer_render::Camera;
use creeer_server::Connection;

/// B1 (audit-client): a click while the Tab wheel is open only chooses from the
/// wheel; it must never also reach the mech click path (brake toggle, mount).
#[test]
fn clicking_a_wheel_sector_does_not_use_the_tool() {
    let (end, _other) = creeer_net::link::memory();
    let mut c = Connection::memory(end, "player", 0);
    c.update(std::time::Duration::from_millis(1));
    let camera = Camera::new(DVec3::new(0.0, 10.0, 0.0));
    let mut placer = MechPlacer::default();
    placer.wheel.open = true;
    assert!(
        placer.click(&camera, &c),
        "a wheel-open click is handled by the wheel, not the crosshair"
    );
    assert!(
        placer.queue.is_empty(),
        "no mech command from a wheel click"
    );
    assert!(!placer.left_held, "a wheel click does not hold the button");
}
