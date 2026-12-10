//! Blow and refusal messages read back as written (strike-timing follow-ups): a blow on
//! a standing tree carries its member; a refusal carries its kind.

use super::back;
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
