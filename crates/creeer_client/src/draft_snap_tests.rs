use super::*;
use creeer_building::draft::Folio;
use creeer_math::Frame64;

#[test]
fn snap_centre_aligns_overhang_and_exact_lengths() {
    let folio = Folio::starter_footbridge();
    let slot = folio.world_slots(Frame64::IDENTITY, Some(0))[0].clone();
    // The guided centre a capture chooses: flush sign from the reference point,
    // then the fixed-point centre for that sign.
    let guided = |slot: &WorldSlot, at: DVec3, len: f64| {
        snap_centre_fixed(slot, len, flush_sign(slot, at, len))
    };
    // Exact 3.0 m stringer: centred.
    assert!((guided(&slot, slot.centre, 3.0) - slot.centre).length() < 1e-9);
    // Longer 3.6 m timber brought from the start: flush to the start (its centre
    // half the 0.60 m overhang on from the slot's centre, along the axis).
    let over = guided(&slot, slot.start, 3.6);
    assert!((over - (slot.centre + slot.axis() * 0.3)).length() < 1e-9);
    // Shorter: centred.
    assert!((guided(&slot, slot.start, 2.0) - slot.centre).length() < 1e-9);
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
        glow: None,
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
fn ray_to_segment_collinear_overlap() {
    // Sighting along the slot from its own end (the natural way to check a
    // stringer line): ray and segment parallel, overlapping. The closest point
    // is the segment's near end at ray_t = 3, distance 0 — the old parallel
    // branch returned ray_t = 0, so a dead-on collinear aim never captured.
    let (t, pt, d) = ray_to_segment(
        DVec3::new(-3.0, 0.0, 0.0),
        DVec3::X,
        DVec3::ZERO,
        DVec3::new(2.0, 0.0, 0.0),
    );
    assert!((t - 3.0).abs() < 1e-9, "ray_t {t}");
    assert!(d < 1e-9, "distance {d}");
    assert!((pt - DVec3::ZERO).length() < 1e-9, "segment point {pt:?}");
    // Parallel but offset sideways: distance is the lateral offset, at the near end.
    let (t, _, d) = ray_to_segment(
        DVec3::new(-3.0, 0.1, 0.0),
        DVec3::X,
        DVec3::ZERO,
        DVec3::new(2.0, 0.0, 0.0),
    );
    assert!(
        (t - 3.0).abs() < 1e-9 && (d - 0.1).abs() < 1e-9,
        "t {t} d {d}"
    );
    // Segment wholly behind the ray origin, collinear: closest pair is the
    // origin with the segment's near end, ray_t = 0.
    let (t, pt, d) = ray_to_segment(
        DVec3::new(3.0, 0.0, 0.0),
        DVec3::X,
        DVec3::ZERO,
        DVec3::new(2.0, 0.0, 0.0),
    );
    assert!(t.abs() < 1e-9 && (pt - DVec3::new(2.0, 0.0, 0.0)).length() < 1e-9);
    assert!((d - 1.0).abs() < 1e-9, "distance {d}");
}

#[test]
fn a_body_in_front_of_the_slot_blocks_ray_capture() {
    // The game's own first hit along the view ray (connection.aim_skipping,
    // skipping the held part): a hit clearly nearer than the slot point is an
    // occluder between the eyes and the slot; a hit at the slot (a built member
    // at its seat) or none at all is not.
    assert!(
        ray_blocked_by(Some(1.0), 2.0),
        "wall 1 m ahead of a 2 m slot"
    );
    assert!(!ray_blocked_by(Some(1.98), 2.0), "at the slot");
    assert!(!ray_blocked_by(Some(2.5), 2.0), "beyond the slot");
    assert!(!ray_blocked_by(None, 2.0), "nothing hit");
}

#[test]
fn no_guide_shape_computed_when_nothing_is_staked() {
    // Carrying a solid with nothing staked must not decode/replay its spec every
    // frame just to learn a guide shape nobody will use: the jig asks only when
    // a folio is staked and snapping.
    let body = creeer_sim::solid::SolidBody::from_base(
        creeer_sim::solid::SolidBase::Box {
            half: DVec3::new(1.357, 0.12, 0.06),
            surface: creeer_sim::solid::clip::FaceSurface::CutWood,
        },
        "oak",
        600.0,
        Some(DVec3::X),
    );
    let spec = body.spec();
    let revision = spec.revision;
    let mut w = creeer_math::codec::Writer::new();
    creeer_math::codec::Encode::encode(&spec, &mut w);
    let bytes = w.finish();
    let kind = Kind::Solid(creeer_net::entity::SolidEntity {
        spec: bytes.clone(),
        revision,
        matter: creeer_net::entity::Matter {
            mass: 14.0,
            friction: 0.6,
            restitution: 0.1,
            surface: [1e9, 0.3, 0.002],
            predicted: false,
            colour: None,
            glow: None,
        },
        foliage_seed: None,
        pieces: Vec::new(),
        local_pos: creeer_math::glam::DVec3::ZERO,
    });
    let mut drafting = Drafting::default();
    assert!(
        drafting.guide_shape_for(&kind).is_none(),
        "nothing staked: no guide shape"
    );
    // (Decode-once itself is held_load's a_solids_bounds_are_decoded_once.)
    // Staked but snapping off: still nothing.
    drafting.staked = Some(crate::draft_site::StakedFolio {
        origin: Frame64::IDENTITY,
        active_sheet: None,
        snapping: false,
    });
    assert!(drafting.guide_shape_for(&kind).is_none());
    drafting.staked.as_mut().expect("staked").snapping = true;
    let got = drafting
        .guide_shape_for(&kind)
        .expect("staked and snapping");
    assert!(
        (got.3 - 2.714).abs() < 1e-9,
        "length along the long axis: {got:?}"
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
