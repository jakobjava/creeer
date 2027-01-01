//! What the player can do right now, with what the hands hold and what the crosshair is on
//! (G2.11 A3, ADR-0038): the prompts beside the crosshair, each an action of the controls' table
//! (`bindings.rs`) with a verb, its key named from the table when drawn. Only what a person on
//! site would know: what a thing is, that it is too far, that it is too heavy to lift. No label
//! names the coming action and no number weighs what the eye has not lifted (LAWS.md law 8,
//! ADR-0053, plan.md principle 13).
//!
//! TO ADD A PROMPT: a line in [`prompts`] under the case it applies to, with its action and verb.

use crate::bindings::Action;

/// What the crosshair is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum What {
    /// The ground.
    #[default]
    Ground,
    /// A standing tree's trunk.
    Tree,
    /// A thing: a body, a part, a stone or a stick.
    Thing,
}

/// What the crosshair is on, as the prompts need it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aimed {
    pub what: What,
    /// Within the hands' reach.
    pub in_reach: bool,
    /// Its mass (kg), if it is a thing.
    pub mass: Option<f64>,
    /// What the hands hold.
    pub in_hands: bool,
    /// A part to build with (timber: fastened, set in the ground), and whether it stands.
    pub part: bool,
    pub standing: bool,
    /// Fastened to something: taken apart with U.
    pub built: bool,
    /// Small enough for a pocket with room left.
    pub pocketable: bool,
    /// A container one looks into.
    pub container: bool,
    /// A bench to work at: it stays where it is.
    pub bench: bool,
    /// A stone (a tool's head).
    pub stone: bool,
}

/// What the player has and sees.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    /// Walking (else the camera flies free, and a click is the sandbox tool's).
    pub walking: bool,
    /// The word for what the hands hold, if anything.
    pub hands: Option<String>,
    /// Whether what the hands hold is steered by the mouse (the holding keys apply), and
    /// whether it is a part to build with (too big for a pocket).
    pub holding: bool,
    /// Whether it is braced still in world space (`H` or after `J`).
    pub braced: bool,
    /// Whether it is kept still where it is (a nail was driven into it while held: G lets go).
    pub pinned: bool,
    pub hands_part: bool,
    /// Whether what the hands hold is small enough for a pocket (a 25 kg block is not).
    pub hands_pocketable: bool,
    /// A tool in hand (1 to 4).
    pub tool: bool,
    /// One that is swung, and rolled in the hand to turn its edge.
    pub rolls: bool,
    /// If it is being put down: whether it is aimed yet, G held.
    pub placing: Option<bool>,
    /// And at a vice that has something in its way there.
    pub vice_taken: bool,
    /// Or at an empty one.
    pub vice: bool,
    /// Or on a shaft: whether that goes through its hole.
    pub on_shaft: Option<bool>,
    /// It has a blade that is laid on wood and drawn (`work_view.rs`), and what the crosshair
    /// is on is wood to lay it on.
    pub blade: bool,
    pub to_lay: bool,
    /// What the hands hold is hollow: it can be emptied by tipping it.
    pub vessel: bool,
    /// It is being tipped.
    pub tipping: bool,
    /// What the hands hold is a sheet: laid down, not built with.
    pub sheet: bool,
    /// The hands are empty, and what the crosshair is on is a drawing to rub down.
    pub rubs: bool,
    /// That blade is a point, which draws lines.
    pub point: bool,
    /// The aimed body and the held working end accept a continuous stroke.
    pub stroke: bool,
    /// A swing of the player's own is in progress (its arm raised or falling, seen): no
    /// strike is offered until it is through, as the server refuses a second inside it.
    pub swinging: bool,
    /// What the crosshair is on, near enough to be named.
    pub aimed: Option<Aimed>,
    /// The other hand is free, and what the crosshair is on is something for it.
    pub beside: bool,
    /// Whether there are others to fasten with.
    pub choice: bool,
    /// The fastener chosen, if any is at hand.
    pub fastener: Option<String>,
    /// Flying: the sandbox tool a click uses.
    pub fly_tool: Option<String>,
    /// The most a person lifts (kg), and what they can raise one end of, here.
    pub lifts: (f64, f64),
}

/// A prompt: an action and what it does now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub action: Action,
    pub verb: String,
}

/// The prompts: what is told of the aim (too far, too heavy), what can be done with what the
/// crosshair is on (shown beside it), and with what the hands hold (shown at the bottom, near
/// the hands), each in order of how likely it is wanted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompts {
    pub state: Vec<String>,
    pub aimed: Vec<Prompt>,
    pub hands: Vec<Prompt>,
}

fn prompt(action: Action, verb: &str) -> Prompt {
    Prompt {
        action,
        verb: verb.to_owned(),
    }
}

/// What the player can do now.
pub fn prompts(seen: &Seen) -> Prompts {
    let mut out = Prompts::default();
    if !seen.walking {
        if let Some(tool) = &seen.fly_tool {
            out.aimed
                .push(prompt(Action::Use, &format!("{tool} at the crosshair")));
        }
        out.hands.push(prompt(Action::WalkOrFly, "Walk"));
        return out;
    }
    if seen.tipping {
        out.hands
            .push(prompt(Action::Pour, "Let go: hold it upright again"));
        return out;
    }
    if let Some(aiming) = seen.placing {
        // (Nothing else is told of what it is put on: it is not worked on now.)
        if aiming && seen.vice_taken {
            out.state
                .push("something else is in the vice or lies on it".to_owned());
            out.hands
                .push(prompt(Action::Take, "Let go: keep it in hand"));
        } else if aiming {
            let verb = match seen.on_shaft {
                Some(true) => "Let go: it stays on the shaft",
                Some(false) => "Let go: keep it in hand",
                None => "Let go: put it down",
            };
            if seen.on_shaft == Some(false) {
                out.state.push("its hole does not fit this shaft".into());
            }
            out.hands.push(prompt(Action::Take, verb));
            out.hands.push(prompt(Action::Slide, "Turn it round"));
            if seen.vice {
                out.hands.push(prompt(Action::StandOrLay, "Flip it over"));
            }
        }
        return out;
    }
    // (The kinematic placement prompts are gone with the placement carry: what the
    // hands hold is steered, and laid down by letting go — below.)
    if seen
        .aimed
        .is_some_and(|a| !a.in_reach && a.what != What::Ground)
    {
        out.state.push(if seen.blade {
            "too far to work on: step closer".to_owned()
        } else {
            "too far".to_owned()
        });
    }
    if let Some(a) = seen.aimed.filter(|a| a.in_reach) {
        aimed(seen, a, &mut out);
    }
    if let Some(word) = &seen.hands {
        if seen.beside {
            // (Take is that now: what is held is put down where nothing else is to be taken.)
            out.aimed
                .push(prompt(Action::Take, "Take in the other hand"));
            return out;
        }
        let mut add = |action, verb| out.hands.push(prompt(action, verb));
        if seen.tool {
            let at_bench = seen.aimed.is_some_and(|a| a.bench);
            if seen.blade || !at_bench {
                add(Action::Take, "Put down (hold: aim and turn it)");
            } else {
                add(Action::Take, "Focus / leave work surface");
                add(Action::ToolAway, "Put down");
            }
            if seen.rolls {
                add(Action::Roll, "Roll it: its edge turns");
            }
            return out;
        }
        if seen.vessel {
            add(Action::Pour, "Tip it over what you aim at (hold)");
        }
        if seen.sheet {
            add(
                Action::Take,
                "Lay it down where you aim (hold: aim and turn it)",
            );
            return out;
        }
        if seen.pinned {
            add(Action::Take, "Let go: the nails hold it");
            add(Action::Brace, "Unbrace (move again)");
        } else if seen.braced {
            add(Action::Brace, "Unbrace (move again)");
            add(Action::Take, "Put down");
        } else {
            add(
                Action::Take,
                "Put down where you aim (hold: aim and turn it)",
            );
        }
        if seen.holding && !seen.braced {
            add(Action::Slide, "Hold out / draw in");
            add(Action::Turn, "Turn (hold + mouse; wheel rolls)");
        }
        // (A pot is carried upright: no more is told of it than that needs.)
        if seen.holding && !seen.braced && !seen.vessel {
            add(Action::StandOrLay, "Stand up or lay down");
            // (A squared part lies two ways: flat or on edge. A round one rolls alike.)
            if !["pole", "stick", "stone"].contains(&word.as_str()) {
                add(Action::Roll, "Roll onto its edge, or flat");
            }
            add(Action::Brace, "Hold still (brace for nailing)");
        }
        if seen.hands_part {
            add(Action::SetPost, "Set it in the ground");
        } else if seen.hands_pocketable {
            add(Action::Pocket, "Put in a pocket");
        }
        add(Action::Throw, "Throw");
        if seen.holding && !seen.braced && !seen.vessel {
            add(Action::Fine, "Finer & lock angle (hold)");
        }
    }
    out
}

/// What can be done with `a`, within reach.
fn aimed(seen: &Seen, a: Aimed, out: &mut Prompts) {
    // (An empty name is the hand's own choice: the shortest nail that holds, ADR-0036.)
    let fastener = match seen.fastener.as_deref() {
        Some("") => "a nail at hand",
        Some(f) => f,
        None => "",
    };
    // (With nothing to fasten with, none is offered: bare hands read of a nail at hand that
    // there was not; ADR-0170.)
    let at_hand = seen.fastener.is_some();
    let fasten = format!("Fasten ({fastener})");
    // (A part to build with is laid and fastened, not swung: G2.11 Q, a stringer carried to the
    // gully offered to dig the ground with it.)
    let armed = seen.tool || (seen.hands.is_some() && !seen.hands_part && !seen.sheet);
    let empty = seen.hands.is_none();
    let mut add = |action, verb: &str| out.aimed.push(prompt(action, verb));
    // A click: strike with what is in hand, or dig. What the strike does is the wood's
    // answer, seen as it happens; no prompt names it beforehand (law 8, ADR-0053).
    match a.what {
        _ if seen.blade => {
            if seen.to_lay {
                let lay = [
                    "Lean in and lay the blade on it",
                    "Lean in to draw a line on it",
                ];
                add(Action::Use, lay[usize::from(seen.point)]);
            } else if a.what != What::Ground {
                // (Beside the board the crosshair is on the bench, and a click did nothing: the
                // user asked how to begin, 2026-12-24.)
                out.state
                    .push("not on this: aim at a loose piece of wood".to_owned());
            }
        }
        // Also on what the hands hold, aimed at while braced: a graze along
        // it peels its bark (GS-14); the strike is the only peel there is.
        What::Thing | What::Tree if armed && !seen.swinging => {
            add(
                Action::Use,
                if seen.stroke {
                    "Hold and drag"
                } else {
                    "Strike"
                },
            );
        }
        What::Ground if armed && !seen.swinging => add(Action::Use, "Dig"),
        What::Thing if seen.rubs => add(Action::Use, "Rub it down onto what is under it"),
        What::Ground if empty && !seen.swinging => add(Action::Use, "Dig with your hands"),
        _ => {}
    }
    if a.what == What::Thing && empty && !a.bench {
        // Heavy or not is felt in the reaching; its kilograms are not known by sight
        // (law 8, ADR-0053), so no number is shown here.
        match a.mass {
            Some(m) if m > seen.lifts.1 => out.state.push("too heavy".to_owned()),
            Some(m) if m > seen.lifts.0 => {
                out.state.push("heavy".to_owned());
                add(Action::Take, "Lift one end");
            }
            _ => add(Action::Take, "Take"),
        }
        if a.pocketable {
            add(Action::Pocket, "Put in a pocket");
        }
    }
    if a.container {
        add(
            Action::PutIn,
            if empty { "Look inside" } else { "Put inside" },
        );
    }
    if a.stone && at_hand && seen.hands.as_deref().is_some_and(|h| h != "stone") {
        // A head aimed at with a haft in the hands: fastening it there with
        // a lashing winds it on (GS-14); the fastener chosen decides.
        add(Action::Fasten, &fasten);
    }
    // Fastening where parts touch (a part or built frame against another, or to a tree's trunk).
    let fastens = at_hand && (a.part || a.built || (a.what == What::Tree && seen.holding));
    if fastens {
        add(Action::Fasten, &fasten);
    }
    if a.part && a.standing && empty {
        add(Action::SetPost, "Set it in the ground");
    }
    if a.built && empty {
        add(Action::Unfasten, "Take apart");
    }
    if fastens && seen.choice {
        add(Action::NextFastener, "Another fastener");
    }
}

#[cfg(test)]
#[path = "prompts_tests.rs"]
mod tests;
