//! Blow and refusal messages read back as written (strike-timing follow-ups): a blow on
//! a standing tree carries its member; a refusal carries its kind.

use super::back;
use super::*;
use crate::entity::EntityId;
use crate::message::ServerMessage;
use creeer_math::glam::DVec3;

#[test]
fn blows_and_refusals_read_back_as_written() {
    // A blow on a standing tree: no entity, but the member it struck (its wood, the stem
    // about the blow, its radius), so the blow sounds on wood, not the ground.
    back(&ServerMessage::Blow {
        who: EntityId(7),
        on: None,
        at: DVec3::new(4.0, 5.0, 6.0),
        missed: false,
        member: Some(crate::message::StruckMember {
            material: "spruce".into(),
            a: DVec3::new(4.0, 5.0, 5.2),
            b: DVec3::new(4.0, 5.0, 6.8),
            radius: 0.11,
        }),
    });

    // A refused strike's kind travels with its reason: the client stops its drawn swing
    // short on the kind, never on the reason's English.
    for kind in [
        crate::message::RefusalKind::StrikeStopped,
        crate::message::RefusalKind::StillSwinging,
    ] {
        back(&ServerMessage::Refusal("taken".into(), kind));
    }
}

#[test]
fn profiles_read_back() {
    use creeer_core::profile::{Frame as Ticked, Span};
    back(&ClientMessage::Profile(true));
    back(&ClientMessage::Profile(false));
    let frame = |tick, duration| Ticked {
        tick,
        duration,
        names: vec!["physics: group".into(), "machines".into()],
        threads: vec!["server".into(), "thread 3".into()],
        spans: vec![
            Span {
                name: 1,
                thread: 0,
                depth: 0,
                start: 10,
                end: 2_000,
            },
            Span {
                name: 0,
                thread: 1,
                depth: 2,
                start: 3_000,
                end: 9_000_000,
            },
        ],
    };
    let frames = [
        frame(7, 16_000_000),
        frame(8, 21_500_000),
        frame(9, 16_700_000),
    ];
    let report = ProfileReport::of(&frames).expect("frames");
    assert_eq!(report.durations, vec![16_000, 21_500, 16_700]);
    assert_eq!(report.worst.tick, 8);
    back(&ServerMessage::Profile(report));
    assert!(ProfileReport::of(&[]).is_none());
    // A span naming what the frame does not have is refused.
    let mut bad = frame(1, 1);
    bad.spans[0].name = 5;
    let bytes = to_bytes(&ServerMessage::Profile(ProfileReport {
        durations: vec![1],
        worst: bad,
    }));
    assert!(from_bytes::<ServerMessage>(&bytes).is_err());
}

#[test]
fn turn_blade_tag_31_is_refused_at_protocol_63() {
    // GS-3 (protocol 55 on its branch; 57 after the round-2 g3 merge;
    // 59 at the merge seam above g3's 58; 60 with GS-14; 61 pattern
    // transfer, 62 GS-13, 63 hand-strokes DragAim above g3's 62): tag 31
    // was the blade-turn toggle; the mode is deleted (the edge follows
    // the held tool's pose), so its bytes are refused as an unknown
    // command at the new protocol.
    assert_eq!(crate::PROTOCOL_VERSION, 63);
    let mut r = creeer_math::codec::Reader::new(&[31, 1]);
    assert!(<Command as creeer_math::codec::Decode>::decode(&mut r).is_err());
}

#[test]
fn strip_bind_tags_20_21_23_are_refused_at_protocol_63() {
    // GS-14 (ADR-0071 D2g): tags 20 (strip), 21 (bind) and 23 (bind a lying
    // head) named outcomes, not contacts, and are deleted: peeling is a
    // graze Strike on the piece, binding enters the timed joining queue by
    // a Fasten contact. Their old bytes decode-error as unknown commands.
    assert_eq!(crate::PROTOCOL_VERSION, 63);
    for tag in [20u8, 21, 23] {
        let mut bytes = vec![tag];
        bytes.extend_from_slice(&[0u8; 32]);
        let mut r = creeer_math::codec::Reader::new(&bytes);
        assert!(
            <Command as creeer_math::codec::Decode>::decode(&mut r).is_err(),
            "tag {tag} must be refused"
        );
    }
}
