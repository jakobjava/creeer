use super::*;
use creeer_building::draft::Folio;
use creeer_math::Frame64;

#[test]
fn snap_centre_aligns_overhang_and_exact_lengths() {
    let folio = Folio::starter_footbridge();
    let slot = folio.world_slots(Frame64::IDENTITY, Some(0))[0].clone();
    // Exact 3.0 m stringer: centred.
    assert!((snap_centre(&slot, slot.centre, 3.0) - slot.centre).length() < 1e-9);
    // Longer 3.6 m timber brought from the start: flush to the start (its centre
    // half the 0.60 m overhang on from the slot's centre, along the axis).
    let over = snap_centre(&slot, slot.start, 3.6);
    assert!((over - (slot.centre + slot.axis() * 0.3)).length() < 1e-9);
    // Shorter: centred.
    assert!((snap_centre(&slot, slot.start, 2.0) - slot.centre).length() < 1e-9);
}

/// A drafting with the starter folio staked at the identity origin, and a bare
/// connection (nothing in view): slot 0 is the 3 m stringer along +X at y = 0.075.
pub(super) fn staked() -> (Drafting, WorldSlot, Connection) {
    let (end, _server) = creeer_net::link::memory();
    let connection = Connection::memory(end, "test", 0);
    let mut drafting = Drafting::default();
    drafting.pad.folio = Folio::starter_footbridge();
    drafting.staked = Some(crate::draft_site::StakedFolio {
        origin: Frame64::IDENTITY,
        active_sheet: Some(0),
        snapping: true,
    });
    let slot = drafting.pad.folio.world_slots(Frame64::IDENTITY, Some(0))[0].clone();
    (drafting, slot, connection)
}

#[test]
fn the_guide_captures_by_ray_and_holds_until_steered_away() {
    let (mut drafting, slot, connection) = staked();
    let eye = slot.centre + DVec3::new(0.0, 0.4, 1.6);
    let ray_dir = (slot.centre - eye).normalize();
    // Aligned part at the slot centre, aimed at the slot from 1.65 m: captured by
    // the ray, engaged, and still engaged converged into the slot (centre on the
    // segment) — the guide must not drop off as the part arrives.
    let got = drafting.snap_hold(
        slot.centre,
        slot.turn,
        DVec3::X,
        DVec3::ZERO,
        slot.length,
        slot.half,
        &connection,
        eye,
        eye,
        ray_dir,
    );
    let (centre, turn, id) = got.expect("captured");
    assert_eq!(id, (0, 0));
    assert_eq!(drafting.engaged, Some((0, 0)));
    assert!((centre - slot.centre).length() < 1e-9);
    assert!(turn.angle_between(slot.turn) < 1e-9);
    // Steered 0.5 m off the segment (past capture, within release): still held.
    let off = slot.centre + DVec3::new(0.0, 0.0, 0.5);
    assert!(
        drafting
            .snap_hold(
                off,
                slot.turn,
                DVec3::X,
                DVec3::ZERO,
                slot.length,
                slot.half,
                &connection,
                eye,
                eye,
                ray_dir
            )
            .is_some(),
        "hysteresis holds the engagement"
    );
    // Steered 0.9 m off: released, and stays released this frame.
    let away = slot.centre + DVec3::new(0.0, 0.0, 0.9);
    assert!(
        drafting
            .snap_hold(
                away,
                slot.turn,
                DVec3::X,
                DVec3::ZERO,
                slot.length,
                slot.half,
                &connection,
                eye,
                eye,
                (away - eye).normalize()
            )
            .is_none()
    );
    assert_eq!(drafting.engaged, None);
}

#[test]
fn the_guide_ignores_a_misaligned_part_and_an_unreachable_slot() {
    let (mut drafting, slot, connection) = staked();
    let eye = slot.centre + DVec3::new(0.0, 0.4, 1.6);
    let ray_dir = (slot.centre - eye).normalize();
    // Turned 90° across the slot: no capture, however close and well aimed.
    let cross = DQuat::from_axis_angle(DVec3::Y, std::f64::consts::FRAC_PI_2) * slot.turn;
    assert!(
        drafting
            .snap_hold(
                slot.centre,
                cross,
                DVec3::X,
                DVec3::ZERO,
                slot.length,
                slot.half,
                &connection,
                eye,
                eye,
                ray_dir
            )
            .is_none()
    );
    assert_eq!(drafting.engaged, None);
    // Aligned and aimed dead-on, but the slot is beyond placing reach of the eyes
    // (4 m): the hands cannot bring a part there, so the jig does not engage.
    let far_eye = slot.centre + DVec3::new(0.0, 0.0, 4.0);
    assert!(
        drafting
            .snap_hold(
                slot.centre,
                slot.turn,
                DVec3::X,
                DVec3::ZERO,
                slot.length,
                slot.half,
                &connection,
                far_eye,
                far_eye,
                (slot.centre - far_eye).normalize()
            )
            .is_none()
    );
    assert_eq!(drafting.engaged, None);
}

#[test]
fn a_slot_is_not_filled_by_the_held_part_itself() {
    // (Review blocker 3: the held part converging read as filling its own slot and
    // switched the guide off.)
    let (_, slot, _) = staked();
    let id = creeer_net::entity::EntityId(7);
    let matter = creeer_net::entity::Matter {
        mass: 14.0,
        friction: 0.6,
        restitution: 0.1,
        surface: [1e9, 0.3, 0.002],
        predicted: false,
        colour: None,
    };
    let kinds = std::collections::BTreeMap::from([(
        id,
        Kind::Body(
            creeer_net::entity::Shape::Box(DVec3::new(1.5, 0.075, 0.0375)),
            matter,
        ),
    )]);
    let poses = std::collections::BTreeMap::from([(
        id,
        creeer_net::interp::Pose {
            position: slot.centre,
            orientation: slot.turn,
        },
    )]);
    assert!(
        slot_filled_in(&slot, &kinds, &poses, None),
        "filled by a body there"
    );
    assert!(
        !slot_filled_in(&slot, &kinds, &poses, Some(id)),
        "not filled by the held part itself"
    );
}

#[test]
fn ray_to_segment_hits_midair_rail() {
    let (t, pt, d) = ray_to_segment(
        DVec3::new(0.0, 1.5, 2.0),
        DVec3::NEG_Z,
        DVec3::new(-1.5, 1.5, 0.0),
        DVec3::new(1.5, 1.5, 0.0),
    );
    assert!((t - 2.0).abs() < 1e-9);
    assert!(d < 1e-9);
    assert!((pt - DVec3::new(0.0, 1.5, 0.0)).length() < 1e-9);
}
