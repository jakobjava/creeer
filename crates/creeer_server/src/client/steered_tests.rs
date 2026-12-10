use super::free_step;
use creeer_math::glam::DVec3;

#[test]
fn free_space_steps_whole_and_a_block_keeps_the_load_at_the_surface() {
    let down = -DVec3::Y;
    // In free space (the shown law within the tether): the step whole, however far
    // past the tether the newest law has run (legitimate travel-to-come).
    let err = down * 0.04;
    assert!((free_step(err, down * 0.03, 0.08) - down * 0.03).length() < 1e-12);
    assert!((free_step(err, down * 0.30, 0.08) - down * 0.30).length() < 1e-12);
    // Pressed in (shown 15 cm past the server's load, tether 8 cm: engagement
    // 7/8): stepping further in keeps next to nothing (the load rests where the
    // server has it); stepping back out but still in keeps next to nothing too —
    // it lifts as the aim leaves the block, and then at once (stepping clear:
    // the whole exit, less the engaged share of the lead already spent).
    let blocked = down * 0.15;
    assert!(free_step(blocked, down * 0.05, 0.08).length() < 0.01);
    assert!(free_step(blocked, -down * 0.05, 0.08).length() < 0.01);
    let clear = free_step(blocked, -down * 0.20, 0.08);
    assert!((clear + down * 0.14).length() < 0.01, "{clear}");
    // Sideways motion kept while blocked downward, downward next to nothing.
    let side = free_step(blocked, DVec3::X * 0.05 + down * 0.05, 0.08);
    assert!(side.x > 0.01 && side.y.abs() < 0.02, "{side}");
    // No lead at all (just taken, law and load together): the step whole.
    assert!((free_step(DVec3::ZERO, down * 0.05, 0.08) - down * 0.05).length() < 1e-12);
}
