use super::tests::*;
use super::*;
use creeer_building::draft::Folio;
use creeer_math::Frame64;

#[test]
fn a_sill_does_not_capture_a_stringer_slot() {
    let (mut drafting, slot, connection) = staked();
    let eye = slot.centre + DVec3::new(0.0, 0.4, 1.6);
    let ray_dir = (slot.centre - eye).normalize();
    // A 300x300 mm sill aimed dead-on at the 150x75 mm stringer slot: the jig seat
    // is far too small for it, so it must not engage however well aimed and aligned.
    let got = drafting.snap_hold(
        slot.centre,
        slot.turn,
        DVec3::X,
        DVec3::ZERO,
        slot.length,
        DVec3::new(1.5, 0.15, 0.15),
        &connection,
        eye,
        eye,
        ray_dir,
    );
    assert!(
        got.is_none(),
        "sill section cannot seat in the stringer slot"
    );
    assert_eq!(drafting.engaged, None);
}

#[test]
fn snap_hold_overhang_target_is_idempotent() {
    let (mut drafting, slot, connection) = staked();
    let eye = slot.centre + DVec3::new(0.0, 0.4, 1.6);
    let ray_dir = (slot.centre - eye).normalize();
    // A 3.6 m part in the 3.0 m slot, brought from the start end: flush at the
    // start, its centre half the 0.6 m overhang on from the slot's centre.
    let near_start = slot.start + slot.axis() * 0.3;
    let half = DVec3::new(1.8, slot.half.y, slot.half.z);
    let (first, _, id) = drafting
        .snap_hold(
            near_start,
            slot.turn,
            DVec3::X,
            DVec3::ZERO,
            3.6,
            half,
            &connection,
            eye,
            eye,
            ray_dir,
        )
        .expect("captured");
    assert_eq!(id, (0, 0));
    assert!(
        (first - (slot.centre + slot.axis() * 0.3)).length() < 1e-9,
        "flush at the start end the part was brought from"
    );
    // Feeding the guided centre back as the aim must return the same centre: the
    // flush end chosen at capture is remembered, not rederived each frame (the
    // guided centre sits nearer the far end, so rederiving flipped it by 0.6 m).
    let (second, _, _) = drafting
        .snap_hold(
            first,
            slot.turn,
            DVec3::X,
            DVec3::ZERO,
            3.6,
            half,
            &connection,
            eye,
            eye,
            ray_dir,
        )
        .expect("still engaged");
    assert!(
        (second - first).length() < 1e-9,
        "the guided centre is a fixed point: {second:?} vs {first:?}"
    );
}

#[test]
fn editing_the_folio_releases_the_engagement() {
    use creeer_building::draft::{PlannedMember, Sheet, SheetPlane};
    let (end, _server) = creeer_net::link::memory();
    let connection = Connection::memory(end, "test", 0);
    let mut drafting = Drafting::default();
    // Seven parallel 3 m members 0.5 m apart on one Side sheet.
    let mut sheet = Sheet::new("Side", SheetPlane::Side, 0.0);
    for i in 0..7 {
        #[allow(clippy::cast_precision_loss)]
        let v = i as f64 * 0.5;
        sheet.members.push(PlannedMember {
            start: [-1.5, v],
            end: [1.5, v],
            width: 0.15,
            thickness: 0.075,
            part_name: None,
            on_edge: true,
        });
    }
    drafting.pad.folio = Folio {
        name: "Stack".into(),
        sheets: vec![sheet],
    };
    drafting.staked = Some(crate::draft_site::StakedFolio {
        origin: Frame64::IDENTITY,
        active_sheet: Some(0),
        snapping: true,
    });
    let slots = drafting.pad.folio.world_slots(Frame64::IDENTITY, Some(0));
    let target = slots[5].clone();
    let eye = target.centre + DVec3::new(0.0, 0.4, 1.6);
    let ray_dir = (target.centre - eye).normalize();
    let got = drafting
        .snap_hold(
            target.centre,
            target.turn,
            DVec3::X,
            DVec3::ZERO,
            target.length,
            target.half,
            &connection,
            eye,
            eye,
            ray_dir,
        )
        .expect("captured member 5");
    assert_eq!(got.2, (0, 5));
    assert_eq!(drafting.engaged, Some((0, 5)));
    // Erase member 0 through the pad: every later member shifts down one index, so
    // the raw (0, 5) id would now denote the former member 6.
    drafting.pad.selected = Some(crate::draft_ui::Selection::Member(0));
    drafting.pad.delete_selected();
    let camera = creeer_render::Camera::new(eye);
    drafting.update(&camera, &connection);
    assert_eq!(
        drafting.engaged, None,
        "an edit that renumbers members releases the engagement"
    );
    // A fresh capture beside the former member 5 guides to that member (now index
    // 4), never to the neighbouring member the stale id pointed at.
    let (centre, _, id) = drafting
        .snap_hold(
            target.centre,
            target.turn,
            DVec3::X,
            DVec3::ZERO,
            target.length,
            target.half,
            &connection,
            eye,
            eye,
            ray_dir,
        )
        .expect("recaptured by proximity/aim");
    assert_eq!(id, (0, 4));
    assert!((centre - target.centre).length() < 1e-9);
}

#[test]
fn a_long_slot_captures_at_its_near_end() {
    use creeer_building::draft::{PlannedMember, Sheet, SheetPlane};
    let (end, _server) = creeer_net::link::memory();
    let connection = Connection::memory(end, "test", 0);
    let mut drafting = Drafting::default();
    let mut sheet = Sheet::new("Side", SheetPlane::Side, 0.0);
    sheet.members.push(PlannedMember {
        start: [-3.0, 0.075],
        end: [3.0, 0.075],
        width: 0.15,
        thickness: 0.075,
        part_name: None,
        on_edge: true,
    });
    drafting.pad.folio = Folio {
        name: "Long".into(),
        sheets: vec![sheet],
    };
    drafting.staked = Some(crate::draft_site::StakedFolio {
        origin: Frame64::IDENTITY,
        active_sheet: Some(0),
        snapping: true,
    });
    let slot = drafting.pad.folio.world_slots(Frame64::IDENTITY, Some(0))[0].clone();
    // Eyes beside the near end of the 6 m slot (slot centre ~2.9 m away, past
    // placing reach), part beside the near segment, view aimed away: capture is
    // by the part at the near segment, which the hands can reach.
    let eye = DVec3::new(-2.6, 0.475, 1.2);
    let near = slot.start + slot.axis() * 0.6;
    let got = drafting.snap_hold(
        near,
        slot.turn,
        DVec3::X,
        DVec3::ZERO,
        slot.length,
        slot.half,
        &connection,
        eye,
        eye,
        DVec3::NEG_Z,
    );
    let (centre, _, id) = got.expect("captured at the near end of a long slot");
    assert_eq!(id, (0, 0));
    assert!((centre - slot.centre).length() < 1e-9);
}

#[test]
fn walking_away_releases_the_guide() {
    let (mut drafting, slot, connection) = staked();
    let eye = slot.centre + DVec3::new(0.0, 0.4, 1.6);
    let ray_dir = (slot.centre - eye).normalize();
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
                eye,
                eye,
                ray_dir
            )
            .is_some(),
        "engaged near"
    );
    // Walk/step 4 m away: still aiming back along the ray at the slot, part aim
    // still on it — but the slot is beyond placing reach, so the guide lets go
    // instead of twisting the part toward an unreachable orientation.
    let far_eye = slot.centre + DVec3::new(0.0, 0.0, 4.0);
    let got = drafting.snap_hold(
        slot.centre,
        slot.turn,
        DVec3::X,
        DVec3::ZERO,
        slot.length,
        slot.half,
        &connection,
        far_eye,
        far_eye,
        (slot.centre - far_eye).normalize(),
    );
    assert!(got.is_none(), "released once the slot is out of reach");
    assert_eq!(drafting.engaged, None);
}

fn test_matter() -> creeer_net::entity::Matter {
    creeer_net::entity::Matter {
        mass: 14.0,
        friction: 0.6,
        restitution: 0.1,
        surface: [1e9, 0.3, 0.002],
        predicted: false,
        colour: None,
        glow: None,
    }
}

fn body_at(
    id: creeer_net::entity::EntityId,
    kind: Kind,
    position: DVec3,
    orientation: DQuat,
) -> (
    std::collections::BTreeMap<creeer_net::entity::EntityId, Kind>,
    std::collections::BTreeMap<creeer_net::entity::EntityId, creeer_net::interp::Pose>,
) {
    (
        std::collections::BTreeMap::from([(id, kind)]),
        std::collections::BTreeMap::from([(
            id,
            creeer_net::interp::Pose {
                position,
                orientation,
            },
        )]),
    )
}

#[test]
fn a_solid_part_in_the_slot_fills_it() {
    let (_, slot, _) = staked();
    let body = creeer_sim::solid::SolidBody::from_base(
        creeer_sim::solid::SolidBase::Box {
            half: DVec3::new(1.5, 0.075, 0.0375),
            surface: creeer_sim::solid::clip::FaceSurface::CutWood,
        },
        "oak",
        600.0,
        Some(DVec3::X),
    );
    let spec = body.spec();
    let mut w = creeer_math::codec::Writer::new();
    creeer_math::codec::Encode::encode(&spec, &mut w);
    let kind = Kind::Solid(creeer_net::entity::SolidEntity {
        spec: w.finish(),
        revision: spec.revision,
        matter: test_matter(),
        foliage_seed: None,
        pieces: Vec::new(),
        local_pos: creeer_math::glam::DVec3::ZERO,
    });
    let id = creeer_net::entity::EntityId(9);
    let (kinds, poses) = body_at(id, kind, slot.centre, slot.turn);
    assert!(
        slot_filled_in(&slot, &kinds, &poses, None),
        "a solid seated in the slot fills it"
    );
}

#[test]
fn a_short_crossed_body_at_the_centre_does_not_fill() {
    let (_, slot, _) = staked();
    let id = creeer_net::entity::EntityId(10);
    // A 0.3 m offcut across the slot: its frame origin sits at the slot centre,
    // but it neither aligns with the slot nor covers it.
    let kind = Kind::Body(
        creeer_net::entity::Shape::Box(DVec3::new(0.15, 0.0375, 0.075)),
        test_matter(),
    );
    let crossed = DQuat::from_axis_angle(DVec3::Y, std::f64::consts::FRAC_PI_2) * slot.turn;
    let (kinds, poses) = body_at(id, kind, slot.centre, crossed);
    assert!(
        !slot_filled_in(&slot, &kinds, &poses, None),
        "a short crossed offcut does not fill a 3 m slot"
    );
    // A short aligned offcut at the centre does not fill it either.
    let (kinds, poses) = body_at(
        id,
        Kind::Body(
            creeer_net::entity::Shape::Box(DVec3::new(0.15, 0.075, 0.0375)),
            test_matter(),
        ),
        slot.centre,
        slot.turn,
    );
    assert!(
        !slot_filled_in(&slot, &kinds, &poses, None),
        "a 0.3 m aligned offcut does not fill a 3 m slot"
    );
}

#[test]
fn an_overhanging_part_seated_flush_fills() {
    let (_, slot, _) = staked();
    let id = creeer_net::entity::EntityId(11);
    // 3.6 m part seated flush at the start: its centre sits 0.3 m along the axis
    // from the slot centre (the guided pose), well past the old 0.12 m test.
    let kind = Kind::Body(
        creeer_net::entity::Shape::Box(DVec3::new(1.8, 0.075, 0.0375)),
        test_matter(),
    );
    let (kinds, poses) = body_at(id, kind, slot.centre + slot.axis() * 0.3, slot.turn);
    assert!(
        slot_filled_in(&slot, &kinds, &poses, None),
        "an overhanging part seated flush fills the slot"
    );
}
