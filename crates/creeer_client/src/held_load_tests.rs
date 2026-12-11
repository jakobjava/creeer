use super::*;
use creeer_math::glam::DQuat;
use creeer_net::entity::Matter;

fn solid_kind(half: DVec3) -> Kind {
    let body = creeer_sim::solid::SolidBody::from_base(
        creeer_sim::solid::SolidBase::Box {
            half,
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
    Kind::Solid(creeer_net::entity::SolidEntity {
        spec: w.finish(),
        revision,
        matter: Matter {
            mass: 14.0,
            friction: 0.6,
            restitution: 0.1,
            surface: [1e9, 0.3, 0.002],
            predicted: false,
            colour: None,
        },
    })
}

#[test]
fn guide_shape_for_a_solid_is_cached() {
    // Unique extents so no other test's solid shares this cache entry: the second
    // call must return the very same cached bounds (Arc identity), proving the
    // spec was decoded and replayed once, not every frame.
    let kind = solid_kind(DVec3::new(1.234, 0.111, 0.055));
    let Kind::Solid(sol) = &kind else {
        panic!("solid");
    };
    let first = solid_bounds_cached(&sol.spec).expect("bounds");
    let second = solid_bounds_cached(&sol.spec).expect("bounds again");
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "second call reuses the cached decode"
    );
    let (centre, half, _, _) = bounds(None, &kind).expect("bounds");
    assert!((centre - DVec3::ZERO).length() < 1e-12);
    assert!((half - DVec3::new(1.234, 0.111, 0.055)).length() < 1e-12);
}

#[test]
fn a_held_box_and_a_pole_are_bounded_by_their_shapes() {
    let matter = Matter {
        mass: 20.0,
        friction: 0.6,
        restitution: 0.1,
        surface: [1e9, 0.3, 0.002],
        predicted: false,
        colour: None,
    };
    let (id, pose) = (
        EntityId(4),
        Pose {
            position: DVec3::new(1.0, 2.0, 3.0),
            orientation: DQuat::from_rotation_y(0.3),
        },
    );
    let poses = BTreeMap::from([(id, pose)]);
    let held = Carried::new(id, DVec3::new(0.0, 0.2, 0.0), false);
    let kinds = BTreeMap::from([(id, Kind::Body(Shape::Box(DVec3::splat(0.2)), matter))]);
    let got = super::load(&held, &kinds, &poses).expect("in view");
    assert_eq!((got.centre, got.half), (DVec3::ZERO, DVec3::splat(0.2)));
    assert_eq!(got.frame.position, pose.position);
    // A pole's hull: off its node, 3 m along x and 12 cm round.
    let corners = vec![DVec3::new(-1.4, -0.06, -0.06), DVec3::new(1.6, 0.06, 0.06)];
    let kinds = BTreeMap::from([(id, Kind::Body(Shape::Hull(corners), matter))]);
    let got = super::load(&held, &kinds, &poses).expect("in view");
    assert!((got.centre - DVec3::new(0.1, 0.0, 0.0)).length() < 1e-12);
    assert!((got.half - DVec3::new(1.5, 0.06, 0.06)).length() < 1e-12);
    // Out of view: nothing to reach for.
    assert!(super::load(&held, &kinds, &BTreeMap::new()).is_none());
}

#[test]
fn a_pickup_is_predicted_until_the_server_confirms_or_refuses_it() {
    let holding = crate::holding::Holding::default();
    assert!(!holding.predicted_carrying(false, None));
    // Grabbed: carrying at once (the reach and the swing click work before the
    // round trip), until the server confirms; a second press in between is a drop.
    holding.predict_grab(Some(EntityId(4)), None);
    assert!(holding.predicted_carrying(false, None));
    holding.predict_drop();
    assert!(!holding.predicted_carrying(true, None));
    // The server's let-go confirms the drop and clears the intent.
    assert!(!holding.predicted_carrying(false, None));
    assert!(holding.intent.get().is_none());
    // A refusal since the grab clears it: the server's word (not carrying) stands.
    holding.predict_grab(Some(EntityId(4)), None);
    let Intent::Grab { at, .. } = holding.intent.get().expect("grab") else {
        panic!("a grab");
    };
    assert!(!holding.predicted_carrying(false, Some(at)));
    assert!(holding.intent.get().is_none());
    // Confirmed by the server carrying: cleared, carrying true on the server's word.
    holding.predict_grab(Some(EntityId(4)), None);
    assert!(holding.predicted_carrying(true, None));
    assert!(holding.intent.get().is_none());
}

#[test]
fn a_refused_or_timed_out_grab_stops_the_predicted_reach() {
    // (Review minor 3: the drawn predicted reach consulted no refusal, so a
    // refused grab left the arms reaching indefinitely until the next click.)
    let holding = crate::holding::Holding::default();
    holding.predict_grab(Some(EntityId(4)), None);
    let Intent::Grab { at, .. } = holding.intent.get().expect("grab") else {
        panic!("a grab");
    };
    // Still live unrefused and unconfirmed.
    assert!(holding.live_intent(false, None).is_some());
    // A refusal since the grab: intent cleared at once (the reach stops), and a
    // refusal from before the grab does not clear a later one.
    assert!(holding.live_intent(false, Some(at)).is_none());
    assert!(holding.intent.get().is_none());
    holding.predict_grab(Some(EntityId(5)), None);
    let Intent::Grab { at: later, .. } = holding.intent.get().expect("grab") else {
        panic!("a grab");
    };
    assert!(holding.live_intent(false, Some(at)).is_some());
    // Confirmation clears it; so does the two-second bound, backdated here.
    assert!(holding.live_intent(true, None).is_none());
    holding.intent.set(Some(Intent::Grab {
        body: Some(EntityId(6)),
        loose: None,
        at: Instant::now() - Duration::from_secs(3),
    }));
    assert!(holding.live_intent(false, None).is_none());
    assert!(holding.intent.get().is_none());
    let _ = later;
}
