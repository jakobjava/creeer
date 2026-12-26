//! The first-person eyes: they go where the drawn head does, and stay on what they should.

use super::*;

#[test]
fn the_eyes_stay_on_what_the_free_hand_steadies() {
    // A stone 0.6 m on, looked at from standing; down to it and up again.
    let standing = DVec3::new(0.0, 1.65, 0.0);
    let stone = DVec3::new(0.0, 0.05, -0.6);
    let crouched = DVec3::new(0.03, 0.75, -0.42);
    let mut eyes = Eyes::default();
    let mut camera = Camera::new(standing);
    let d = (stone - standing).normalize();
    camera.pitch = det::asin(d.y);
    let before = (camera.yaw, camera.pitch);
    let off = |down: bool, eyes: &mut Eyes, camera: &mut Camera| {
        camera.position = standing;
        let drawn = if down { crouched } else { standing };
        eyes.watch(camera, down.then_some(stone), Some(drawn), 1.0 / 144.0);
        camera.forward().angle_between(stone - camera.position)
    };
    for k in 0..288 {
        let o = off(true, &mut eyes, &mut camera);
        assert!(o < 0.01, "frame {k}: {o} rad off the stone");
    }
    assert!((camera.position - crouched).length() < 0.01);
    for _ in 0..288 {
        off(false, &mut eyes, &mut camera);
    }
    assert!((camera.yaw - before.0).abs() < 0.01 && (camera.pitch - before.1).abs() < 0.01);
    assert_eq!(eyes.watched, None, "let go of, standing");
    // Looking elsewhere, the view stays the mouse's.
    camera.pitch = 0.2;
    off(true, &mut eyes, &mut camera);
    assert!((camera.pitch - 0.2).abs() < 1e-12);
}

#[test]
fn the_eyes_stay_on_what_the_player_steps_up_to() {
    let tool = DVec3::new(0.6, 0.9, -0.9);
    let mut eyes = Eyes::default();
    let mut camera = Camera::new(DVec3::new(0.0, 1.65, 0.0));
    let d = (tool - camera.position).normalize();
    (camera.yaw, camera.pitch) = (det::atan2(-d.x, -d.z), det::asin(d.y));
    for k in 0..120 {
        let standing = DVec3::new(0.005 * f64::from(k.min(100)), 1.65, 0.0);
        camera.position = standing;
        eyes.steps = true;
        if k == 0 {
            eyes.stood = standing;
        }
        eyes.watch(&mut camera, Some(tool), Some(standing), 1.0 / 144.0);
        let off = camera.forward().angle_between(tool - camera.position);
        assert!(off < 0.01, "frame {k}: {off} rad off the tool");
    }
}

#[test]
fn a_head_leant_out_over_what_is_taken_tips_the_view_and_never_turns_it() {
    let tool = DVec3::new(0.15, 0.9, -0.5);
    let standing = DVec3::new(0.0, 1.65, 0.0);
    let mut eyes = Eyes::default();
    let mut camera = Camera::new(standing);
    let d = (tool - standing).normalize();
    (camera.yaw, camera.pitch) = (det::atan2(-d.x, -d.z), det::asin(d.y));
    let before = (camera.yaw, camera.pitch);
    eyes.watch(&mut camera, None, Some(standing), 1.0 / 144.0);
    // Out over it, to beside and beyond it, and back.
    for k in 0..400 {
        let out = if k < 200 { 1.0 } else { 0.0 };
        let was = camera.pitch;
        camera.position = standing;
        eyes.steps |= k < 200;
        let drawn = standing + DVec3::new(-0.1, -0.35, -0.7) * out;
        eyes.watch(
            &mut camera,
            (k < 200).then_some(tool),
            Some(drawn),
            1.0 / 144.0,
        );
        assert!((camera.yaw - before.0).abs() < 1e-9, "turned in frame {k}");
        assert!((camera.pitch - was).abs() < 0.1, "whipped in frame {k}");
    }
    assert!((camera.pitch - before.1).abs() < 0.02, "back where it was");
    assert_eq!((eyes.watched, eyes.steps), (None, false));
}

#[test]
fn a_head_bent_too_deep_never_looks_from_under_what_is_taken() {
    let tool = DVec3::new(0.2, 0.9, -0.5);
    let mut eyes = Eyes::default();
    let mut camera = Camera::new(DVec3::new(0.0, 1.65, 0.0));
    camera.pitch = -0.9;
    eyes.stood = camera.position;
    for _ in 0..4 {
        camera.position = DVec3::new(0.0, 1.65, 0.0);
        eyes.steps = true;
        let drawn = DVec3::new(0.1, 0.8, -0.3);
        eyes.watch(&mut camera, Some(tool), Some(drawn), 0.3);
        assert!(camera.position.y > tool.y + OVER - 1e-9);
        assert!(camera.pitch < -0.5, "looks up: {}", camera.pitch);
    }
}

/// The trunk turns with what the hand turns round, the head going out over it and aside: the
/// view stays on the place, never turns, and is aimed from as if the head had not gone. Let go,
/// it does not sway while the trunk is turned still.
#[test]
fn a_head_leant_over_what_is_put_down_keeps_the_view_on_its_place() {
    let standing = DVec3::new(0.0, 1.65, 0.0);
    let at = DVec3::new(0.0, 0.9, -0.45);
    let mut eyes = Eyes::default();
    let mut camera = Camera::new(standing);
    camera.pitch = det::asin((at - standing).normalize().y);
    let (yaw, pitch, way) = (camera.yaw, camera.pitch, camera.forward());
    eyes.watch(&mut camera, None, Some(standing), 1.0 / 144.0);
    for k in 0..900 {
        // Out over it and turned till it is let go (300), turned a while still, and back.
        let out = if k < 450 { 1.0 } else { 0.0 };
        let on = (k < 300).then_some(at);
        camera.position = standing;
        eyes.leans |= on.is_some();
        let drawn = standing + DVec3::new(0.12, -0.2, -0.3) * out;
        eyes.watch(&mut camera, on, Some(drawn), 1.0 / 144.0);
        assert!((camera.yaw - yaw).abs() < 1e-9, "turned in frame {k}");
        if k < 450 {
            assert!(camera.position.x.abs() < 1e-9, "swayed in frame {k}");
            let off = camera.forward().angle_between(at - camera.position);
            assert!(off < 0.01, "frame {k}: {off} rad off its place");
        }
        if let Some((eye, aimed)) = eyes.aims(&camera) {
            assert!((eye - standing).length() < 1e-6 && aimed.angle_between(way) < 1e-6);
        }
    }
    assert!((camera.pitch - pitch).abs() < 0.01, "back where it was");
    assert_eq!((eyes.watched, eyes.leans, eyes.leant), (None, false, None));
}

/// Nothing but the wheel moved, the view holds still, however the head goes as the body turns the
/// thing round (it swayed with it: "the camera moves even without any input from me"). The mouse
/// turns it as ever.
#[test]
fn the_view_holds_still_while_only_the_wheel_turns() {
    let standing = DVec3::new(0.0, 1.65, 0.0);
    let at = DVec3::new(0.0, 0.0, -0.9);
    let mut eyes = Eyes::default();
    let mut camera = Camera::new(standing);
    camera.pitch = det::asin((at - standing).normalize().y);
    let mut held: Option<(DVec3, f64, f64)> = None;
    for k in 0..900 {
        camera.position = standing;
        eyes.leans = true;
        eyes.stays = k >= 300;
        // Down to it, then round and round with what it turns.
        let turn = 0.02 * f64::from((k - 300).max(0));
        let goes = DVec3::new(
            det::sin(turn),
            0.5 * det::sin(2.0 * turn),
            1.0 - det::cos(turn),
        );
        let drawn = standing + DVec3::new(0.0, -0.5, -0.3) + goes * 0.1;
        eyes.watch(&mut camera, Some(at), Some(drawn), 1.0 / 144.0);
        if k >= 300 {
            let now = (camera.position, camera.yaw, camera.pitch);
            let was = *held.get_or_insert(now);
            let off = (now.0 - was.0).length() + (now.1 - was.1).abs() + (now.2 - was.2).abs();
            assert!(off < 1e-3, "frame {k}: moved {off} by itself");
        }
    }
    let yaw = camera.yaw;
    (camera.position, camera.yaw) = (standing, yaw + 0.3);
    eyes.watch(&mut camera, Some(at), Some(standing), 1.0 / 144.0);
    assert!((camera.yaw - yaw - 0.3).abs() < 1e-3, "the mouse's");
}

/// The head gone low already as it is found to be held: aimed as from where it was all along,
/// and the view comes round to the place with no jump.
#[test]
fn a_head_gone_low_before_the_view_follows_moves_no_aim() {
    let standing = DVec3::new(0.0, 1.65, 0.0);
    let at = DVec3::new(0.0, 0.9, -0.6);
    let mut eyes = Eyes::default();
    let mut camera = Camera::new(standing);
    camera.pitch = det::asin((at - standing).normalize().y);
    let way = camera.forward();
    eyes.watch(&mut camera, None, Some(standing), 1.0 / 144.0);
    for k in 0..300 {
        eyes.aiming(true);
        let (eye, aimed) = eyes.aims(&camera).expect("aimed");
        assert!((eye - standing).length() < 1e-6 && aimed.angle_between(way) < 1e-6);
        eyes.leans |= k > 36;
        let was = camera;
        camera.position = standing;
        let drawn = standing + DVec3::new(0.12, -0.5, -0.3);
        eyes.watch(
            &mut camera,
            (k > 36).then_some(at),
            Some(drawn),
            1.0 / 144.0,
        );
        assert!(
            (camera.pitch - was.pitch).abs() < 0.1,
            "whipped in frame {k}"
        );
        assert!(
            (camera.position - was.position).length() < 0.07,
            "jumped in frame {k}"
        );
    }
    let off = camera.forward().angle_between(at - camera.position);
    assert!(off < 0.01, "{off} rad off its place");
    eyes.aiming(false);
    eyes.leans = false;
    assert!(eyes.aims(&camera).is_none());
}

/// Stooping, the eyes go to the drawn head's within a few frames, no frame jumping more than
/// a stoop's speed allows; a drawn head further off than a body stoops is not followed.
#[test]
fn the_eyes_follow_the_stooping_head() {
    let standing = DVec3::new(0.0, 1.68, 0.0);
    let drawn = standing + DVec3::new(0.0, -0.6, -0.45);
    let mut eyes = Eyes::default();
    let mut last = standing;
    for _ in 0..72 {
        let at = eyes.follow(standing, Some(drawn), 1.0 / 144.0);
        assert!(
            (at - last).length() < 0.07,
            "a jump of {}",
            (at - last).length()
        );
        last = at;
    }
    assert!((last - drawn).length() < 0.01, "{last}");
    // (Two seconds: at the eyes' 0.08 s the stoop's 0.75 m is under a micrometre by then.)
    for _ in 0..288 {
        last = eyes.follow(standing, Some(standing + DVec3::Y * 3e8), 1.0 / 144.0);
    }
    assert!((last - standing).length() < 1e-6, "{last}");
}

/// A full squat-and-stoop with the first-person look-down eye shift can exceed 1.0 m from the
/// standing eyes: it must follow and clamp smoothly instead of snapping back to standing.
#[test]
fn deep_stoop_past_one_metre_never_snaps_back_to_standing() {
    let standing = DVec3::new(0.0, 1.68, 0.0);
    let deep = standing + DVec3::new(0.0, -0.82, -0.78); // 1.13 m from standing
    let mut eyes = Eyes::default();
    let mut last = standing;
    for _ in 0..144 {
        let at = eyes.follow(standing, Some(deep), 1.0 / 144.0);
        assert!(
            (at - last).length() < 0.11,
            "jump of {} while stooping",
            (at - last).length()
        );
        assert!(
            (at - deep).length() <= (last - deep).length() + 1e-12,
            "snapped away from deep stoop"
        );
        last = at;
    }
    assert!((last - deep).length() < 0.01, "expected {deep}, got {last}");
    // Beyond STOOPS (but still finite and plausible): clamps smoothly at STOOPS, never snaps.
    let extreme = standing + DVec3::new(0.0, -1.2, -1.0); // 1.56 m
    for _ in 0..144 {
        let at = eyes.follow(standing, Some(extreme), 1.0 / 144.0);
        assert!(
            (at - last).length() < 0.05,
            "jump of {} while clamping",
            (at - last).length()
        );
        last = at;
    }
    assert!(
        ((last - standing).length() - STOOPS).abs() < 0.01,
        "expected clamped length {STOOPS}, got {}",
        (last - standing).length()
    );
}

#[test]
fn what_is_put_down_next_is_aimed_from_where_the_eyes_are_now() {
    // A sheet laid on the ground, the head leant out over it; then, not yet quiet, the next thing.
    let mut eyes = Eyes::default();
    let mut camera = Camera::new(DVec3::new(0.0, 1.65, 0.0));
    camera.pitch = -1.0;
    let goes =
        |camera: &mut Camera, eyes: &mut Eyes, aimed: Option<DVec3>, drawn: DVec3, frames: u32| {
            for _ in 0..frames {
                camera.position = DVec3::new(0.0, 1.65, 0.0);
                eyes.aiming(aimed.is_some());
                eyes.leans |= aimed.is_some();
                let drawn = Some(camera.position + drawn);
                eyes.watch(camera, aimed, drawn, 1.0 / 144.0);
            }
        };
    let sheet = DVec3::new(0.0, 0.0, -1.0);
    goes(
        &mut camera,
        &mut eyes,
        Some(sheet),
        DVec3::new(0.0, -0.3, -0.4),
        200,
    );
    // (Its head goes on to something else at once.)
    goes(
        &mut camera,
        &mut eyes,
        None,
        DVec3::new(0.0, -0.1, -0.5),
        60,
    );
    eyes.aiming(true);
    let (eye, way) = eyes.aims(&camera).expect("it is aimed");
    let off = (eye - camera.position).length();
    assert!(off < 1e-6, "aimed from {off:.2} m beside the eyes");
    assert!(way.angle_between(camera.forward()) < 1e-6);
}

/// A piece let go of at a vice goes in between the jaws and the head goes down after it: the view
/// stays, till the head is back up as high, by whatever way, and then goes with it again.
#[test]
fn the_view_stays_while_the_head_goes_down_after_what_sinks_in() {
    let standing = DVec3::new(0.0, 1.65, 0.0);
    let mut eyes = Eyes::default();
    let mut camera = Camera::new(standing);
    let over = standing + DVec3::new(0.0, -0.15, -0.2);
    let mut stood = DVec3::ZERO;
    for k in 0..700 {
        let sinks = (300..360).contains(&k);
        eyes.bent |= sinks;
        eyes.stays = sinks;
        // Leant over it; down for a second; up again farther back than they were.
        let head = match k {
            0..300 => over,
            300..450 => over - DVec3::Y * 0.5,
            _ => standing,
        };
        camera.position = standing;
        eyes.watch(&mut camera, None, Some(head), 1.0 / 144.0);
        if k == 299 {
            stood = camera.position;
        } else if (300..450).contains(&k) {
            let off = (camera.position - stood).length();
            assert!(off < 1e-9, "went {off} m in frame {k}");
        }
    }
    assert!((camera.position - standing).length() < 0.01, "stuck");
}
