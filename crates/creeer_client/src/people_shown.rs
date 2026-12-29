//! What of a person is drawn as they are seen from within.

use creeer_art::model_skin::Part;

/// The own body: headless; with the eyes down at its hands' work; and leant in under eyes that
/// stay.
pub(super) const FROM_WITHIN: [fn(&Part) -> bool; 3] =
    [shown_first_person, shown_at_work, shown_leant];

/// Parts kept on the player's own first-person body (head/face/hair/neck/headgear omitted).
fn shown_first_person(part: &Part) -> bool {
    !matches!(part.region.as_str(), "head" | "face" | "hair" | "neck")
}

/// And with the eyes down at the hands' work: the arms alone, or the chest hides it.
fn shown_at_work(part: &Part) -> bool {
    ["hand.", "forearm.", "upper_arm."]
        .iter()
        .any(|r| part.region.starts_with(r))
}

/// And with the trunk leant in under eyes that stay where they are: without it, or they look into
/// its collar; and without the free arm, that hung on nothing.
fn shown_leant(part: &Part) -> bool {
    const FREE: [&str; 3] = ["upper_arm.L", "forearm.L", "hand.L"];
    let trunk = matches!(part.region.as_str(), "torso" | "pelvis");
    shown_first_person(part) && !trunk && !FREE.contains(&part.region.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(piece: &str, region: &str) -> Part {
        Part {
            piece: piece.into(),
            region: region.into(),
            level: 0,
            first: 0,
            count: 3,
        }
    }

    #[test]
    fn first_person_hides_head_neck_and_headgear_but_keeps_body() {
        for (piece, region) in [
            ("body", "head"),
            ("body", "face"),
            ("body", "hair"),
            ("body", "neck"),
            ("goggles", "head"),
            ("jacket", "neck"),
        ] {
            assert!(
                !shown_first_person(&part(piece, region)),
                "{piece}:{region}"
            );
        }
        for (piece, region) in [
            ("jacket", "torso"),
            ("jacket", "forearm.R"),
            ("gloves", "hand.R"),
            ("boots", "foot.L"),
            ("base_layer", "torso"),
        ] {
            assert!(shown_first_person(&part(piece, region)), "{piece}:{region}");
        }
        assert!(!shown_leant(&part("jacket", "torso")) && shown_leant(&part("gloves", "hand.R")));
    }
}
