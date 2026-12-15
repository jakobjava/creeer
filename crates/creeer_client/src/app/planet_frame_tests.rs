//! m14(d): a fly frame refreshes the drafting (stake preview, measuring tape)
//! once, aimed with the post-move camera — never re-aimed with the pre-move
//! camera the duplicate refresh used. The app shell cannot run headless, so
//! this drives the same helper the fly branch calls (`fly_move_and_draft_refresh`).

use super::fly_move_and_draft_refresh;

#[test]
fn a_fly_frame_aims_the_tape_with_the_post_move_camera() {
    use crate::bindings::Action;
    use crate::fly_camera::FlyCamera;
    use crate::planet_view::PlanetView;
    use creeer_math::glam::DVec3;
    let view = PlanetView::singleplayer(true).expect("a game");
    let spawn = creeer_server::world::spawn_point(&view.terrain);
    let up = spawn.normalize();
    let heading = DVec3::X.reject_from(up).normalize();
    let mut camera = view.ground_camera(up, 4.0, heading, 0.6);
    let pre_move = view.ground_camera(up, 4.0, heading, 0.6);
    let mut draft = crate::draft_site::Drafting::default();
    draft.measure.active = true;
    draft.measure.point_a = Some(spawn);
    let mut fly = FlyCamera::default();
    fly.key(Action::Forward, true);
    fly.mouse_motion(200.0, 0.0); // the yaw the fly move applies this frame
    fly_move_and_draft_refresh(
        &mut fly,
        10.0,
        &mut draft,
        &mut camera,
        &view.session.connection,
        0.5,
    );
    let c = &view.session.connection;
    let post = c
        .aim(camera.position, camera.forward(), 25.0)
        .map(|h| h.point);
    let pre = c
        .aim(pre_move.position, pre_move.forward(), 25.0)
        .map(|h| h.point);
    assert!(post.is_some(), "the post-move camera aims at the ground");
    assert_eq!(
        draft.measure.point_b, post,
        "the tape's live end is aimed with the post-move camera"
    );
    assert_ne!(
        draft.measure.point_b, pre,
        "and not with the pre-move camera's aim"
    );
}
