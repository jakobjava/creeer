use super::*;

fn walking() -> Seen {
    Seen {
        walking: true,
        choice: true,
        fastener: Some("bast lashing".into()),
        lifts: (58.6, 117.2),
        ..Seen::default()
    }
}

fn actions(prompts: &[Prompt]) -> Vec<Action> {
    prompts.iter().map(|p| p.action).collect()
}

fn pole(in_reach: bool, mass: f64) -> Aimed {
    Aimed {
        what: What::Thing,
        in_reach,
        mass: Some(mass),
        part: true,
        ..Aimed::default()
    }
}

#[test]
fn a_part_in_reach_with_empty_hands_is_taken_or_fastened() {
    let seen = Seen {
        aimed: Some(pole(true, 27.0)),
        ..walking()
    };
    let p = prompts(&seen);
    assert!(p.state.is_empty() && p.hands.is_empty());
    assert_eq!(
        actions(&p.aimed),
        [Action::Take, Action::Fasten, Action::NextFastener]
    );
    assert_eq!(p.aimed[0].verb, "Take");
    assert_eq!(p.aimed[1].verb, "Fasten (bast lashing)");
}

#[test]
fn out_of_reach_it_is_named_too_far_and_nothing_is_offered() {
    let seen = Seen {
        aimed: Some(pole(false, 27.0)),
        ..walking()
    };
    let p = prompts(&seen);
    assert_eq!(p.state, ["too far"]);
    assert!(p.aimed.is_empty() && p.hands.is_empty());
}

#[test]
fn a_thing_too_heavy_is_not_offered_to_be_taken_and_is_named_without_its_kilograms() {
    // Law 8 (ADR-0053): heavy is felt in the reaching; how many kilograms are not known
    // by sight, so the state names no number.
    let heavy = Seen {
        aimed: Some(pole(true, 200.0)),
        ..walking()
    };
    let p = prompts(&heavy);
    assert_eq!(p.state, ["too heavy"]);
    assert!(!actions(&p.aimed).contains(&Action::Take));
    let one_end = Seen {
        aimed: Some(pole(true, 70.0)),
        ..walking()
    };
    let p = prompts(&one_end);
    assert_eq!(p.state, ["heavy"]);
    assert_eq!(p.aimed[0].verb, "Lift one end");
}

#[test]
fn an_armed_aim_is_a_strike_and_no_prompt_names_the_coming_cut() {
    // Law 8 (ADR-0053): there is no predicted cut to name ("Notch wood", "Cleave along
    // grain", ...) and no edge-turn prompt hangs on such a prediction (GS-3: the
    // edge is turned by rolling what is held, a holding act, never an aimed one).
    // The strike is named; what it does is the wood's answer, seen as it happens.
    for what in [What::Thing, What::Tree] {
        let seen = Seen {
            tool: true,
            aimed: Some(Aimed {
                what,
                in_reach: true,
                ..Aimed::default()
            }),
            ..walking()
        };
        let p = prompts(&seen);
        assert_eq!(p.aimed[0].verb, "Strike", "{what:?}");
        assert!(!actions(&p.aimed).contains(&Action::Roll), "{what:?}");
        for prompt in p.aimed.iter().chain(p.hands.iter()) {
            let verb = prompt.verb.to_lowercase();
            for word in ["notch", "cleave", "kerf", "peel", "chip", "bore", "grain"] {
                assert!(!verb.contains(word), "{what:?}: {:?}", prompt.verb);
            }
        }
    }
}

#[test]
fn while_swinging_no_strike_is_offered_the_arm_shows_it() {
    // The prompt never promises a blow the server will refuse as still swinging: while the
    // player's own swing is in progress (seen in their raised arm) no Strike/Dig is offered.
    let seen = Seen {
        tool: true,
        swinging: true,
        aimed: Some(Aimed {
            what: What::Thing,
            in_reach: true,
            ..Aimed::default()
        }),
        ..walking()
    };
    let p = prompts(&seen);
    assert!(
        !actions(&p.aimed).contains(&Action::Use),
        "no strike while swinging: {:?}",
        p.aimed
    );
    let ground = Seen {
        swinging: true,
        aimed: Some(Aimed {
            in_reach: true,
            ..Aimed::default()
        }),
        ..walking()
    };
    assert!(!actions(&prompts(&ground).aimed).contains(&Action::Use));
}

#[test]
fn holding_a_part_offers_the_holding_keys_by_the_hands_and_fastening_at_the_crosshair() {
    let seen = Seen {
        hands: Some("stick".into()),
        holding: true,
        hands_part: true,
        aimed: Some(Aimed {
            in_hands: true,
            ..pole(true, 10.0)
        }),
        ..walking()
    };
    let p = prompts(&seen);
    assert_eq!(
        actions(&p.aimed),
        [Action::Fasten, Action::NextFastener],
        "where it touches"
    );
    assert_eq!(
        actions(&p.hands),
        [
            Action::Take,
            Action::Slide,
            Action::Turn,
            Action::StandOrLay,
            Action::Brace,
            Action::SetPost,
            Action::Throw,
            Action::Fine
        ]
    );
    assert_eq!(
        p.hands[0].verb,
        "Put down where you aim (hold: aim and turn it)"
    );
}

#[test]
fn a_stick_in_hand_strikes_and_fastens_a_stone_aimed_at() {
    // GS-14: no strip/bind keys remain — a graze strike peels the held stick,
    // and fastening the aimed stone with a lashing winds it on as a head.
    let stone = Aimed {
        what: What::Thing,
        in_reach: true,
        mass: Some(0.7),
        stone: true,
        pocketable: true,
        ..Aimed::default()
    };
    let seen = Seen {
        hands: Some("stick".into()),
        hands_pocketable: true,
        aimed: Some(stone),
        ..walking()
    };
    let p = prompts(&seen);
    assert_eq!(actions(&p.aimed), [Action::Use, Action::Fasten]);
    let hands = actions(&p.hands);
    assert!(!hands.contains(&Action::Use) && hands.contains(&Action::Pocket));
    // A 25 kg granite block is not offered a pocket (G2.11 Q).
    let block = Seen {
        hands: Some("granite block".into()),
        hands_pocketable: false,
        ..walking()
    };
    assert!(!actions(&prompts(&block).hands).contains(&Action::Pocket));
}

#[test]
fn the_ground_is_dug_with_bare_hands_or_a_tool() {
    let ground = Aimed {
        in_reach: true,
        ..Aimed::default()
    };
    let bare = Seen {
        aimed: Some(ground),
        ..walking()
    };
    assert_eq!(prompts(&bare).aimed[0].verb, "Dig with your hands");
    let armed = Seen {
        tool: true,
        ..bare.clone()
    };
    assert_eq!(prompts(&armed).aimed[0].verb, "Dig");
    // A part to build with in the hands is not dug with, nor are bare hands offered (G2.11 Q).
    let part = Seen {
        hands: Some("stringer".into()),
        holding: true,
        hands_part: true,
        ..bare
    };
    assert!(!actions(&prompts(&part).aimed).contains(&Action::Use));
}

#[test]
fn a_standing_post_is_set_and_a_built_part_taken_apart() {
    let post = Aimed {
        standing: true,
        built: true,
        ..pole(true, 10.0)
    };
    let seen = Seen {
        aimed: Some(post),
        ..walking()
    };
    let a = actions(&prompts(&seen).aimed);
    assert!(
        a.contains(&Action::SetPost) && a.contains(&Action::Unfasten),
        "{a:?}"
    );
}

#[test]
fn flying_a_click_is_the_sandbox_tools() {
    let seen = Seen {
        fly_tool: Some("dig".into()),
        ..Seen::default()
    };
    let p = prompts(&seen);
    assert_eq!(p.aimed[0].verb, "dig at the crosshair");
    assert_eq!(p.hands[0].action, Action::WalkOrFly);
}

/// With a blade in hand, whatever a click cannot do is said before it is tried (the user, before
/// the board: "how to focus?", 2026-12-24).
#[test]
fn with_a_blade_it_is_told_whether_a_click_leans_in_and_why_not() {
    let at = |in_reach, to_lay, what| {
        prompts(&Seen {
            hands: Some("saw".into()),
            tool: true,
            blade: true,
            to_lay,
            aimed: Some(Aimed {
                what,
                ..pole(in_reach, 1.0)
            }),
            ..walking()
        })
    };
    let wood = at(true, true, What::Thing);
    assert!(wood.state.is_empty());
    assert_eq!(wood.aimed[0].action, Action::Use);
    assert_eq!(wood.aimed[0].verb, "Lean in and lay the blade on it");
    let line = prompts(&Seen {
        point: true,
        ..Seen {
            hands: Some("scribe".into()),
            tool: true,
            blade: true,
            to_lay: true,
            aimed: Some(pole(true, 1.0)),
            ..walking()
        }
    });
    assert_eq!(line.aimed[0].verb, "Lean in to draw a line on it");
    let bench = at(true, false, What::Thing);
    assert_eq!(bench.state, ["not on this: aim at a loose piece of wood"]);
    assert!(actions(&bench.aimed).iter().all(|a| *a != Action::Use));
    let far = at(false, false, What::Thing);
    assert_eq!(far.state, ["too far to work on: step closer"]);
    // (Walking about with the saw, the ground is not remarked on.)
    assert!(at(true, false, What::Ground).state.is_empty());
}

#[test]
fn being_put_down_a_thing_is_told_to_be_turned_and_nothing_else() {
    let seen = Seen {
        hands: Some("bow saw".into()),
        tool: true,
        blade: true,
        placing: Some(true),
        aimed: Some(pole(true, 1.0)),
        ..walking()
    };
    let p = prompts(&seen);
    assert_eq!(actions(&p.hands), [Action::Take, Action::Slide]);
    assert!(p.state.is_empty() && p.aimed.is_empty());
    // At a vice with something in it: told why it does not go there, and that it is kept.
    let p = prompts(&Seen {
        vice_taken: true,
        ..seen
    });
    assert_eq!(p.state, ["something else is in the vice or lies on it"]);
    assert_eq!(p.hands[0].verb, "Let go: keep it in hand");
    // At an empty one: that it can be flipped.
    let p = prompts(&Seen {
        vice: true,
        placing: Some(true),
        ..walking()
    });
    let flips = [Action::Take, Action::Slide, Action::StandOrLay];
    assert_eq!(actions(&p.hands), flips);
    // On a shaft: that it stays there, or why it does not.
    let at = |fits| {
        prompts(&Seen {
            on_shaft: Some(fits),
            placing: Some(true),
            ..walking()
        })
    };
    assert_eq!(at(true).hands[0].verb, "Let go: it stays on the shaft");
    assert!(at(true).state.is_empty());
    assert_eq!(at(false).hands[0].verb, "Let go: keep it in hand");
    assert_eq!(at(false).state, ["its hole does not fit this shaft"]);
}
