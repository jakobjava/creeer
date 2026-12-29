# The body's movement: what is unnatural, and how each is mended

**Status: plan, 2026-12-25.** The user, 2026-12-24, after the knife's grip ("pretty good"): "there remains the rest "yankness" to the entire movement of the player [...] robot like (for example how the arms swing when walking), unnatural and just unhuman", and: "walking is not completely bad (it has been a lot worse before), i do not think the system is fundamentally flawed". Putting things down is done (ADR-0139) and approved by the user, 2026-12-25: "wow, 10x better. picking up does not have an animation, can we just use a similar system to putting down (i guess jus in reverse)".

## Fix it ourselves, or take recorded movement?

Both, each where it is better.

- **Ours:** everything the hands do with a thing (hold, lay down, saw, cut, steady the board) and where the feet stand. A recording does not know where the thing lies. Games solve these the same way.
- **Recorded:** the whole body's rhythm where it touches nothing: jump, landing, sprint jump, the trunk and arms walking and running. Ours are formulas (one sine for each arm in one plane, one fixed tuck for every jump). That is what reads as a robot.
- **How:** curves of the joints' angles by phase are taken from the recording into a data file, and drive `upper.rs` and `aloft.rs`. Our feet, hands and joint ranges stay on top. No clip is played as it is, so nothing has to fit our skeleton.

| Source | Licence | What for |
|---|---|---|
| [Quaternius Universal Animation Library](https://quaternius.itch.io/universal-animation-library) | CC0 (public domain) | jump, landing, sprint; made by an animator |
| [100STYLE](https://zenodo.org/record/8127870) | CC BY 4.0 (free, the authors named) | walking, running, starting, stopping; recorded from a person |
| LAFAN1, AMASS | no commercial use | not taken |

The Quaternius library was downloaded with the user's yes, 2026-12-25 (Standard, 15.9 MB, SHA-256 `cc73fc4e…d537724`; its own licence file says CC0). Looked at as stick figures: walk, jog, sprint and landing are good; the jump's arms go straight out sideways as a hero's, so its rhythm and split legs are taken and its arms kept low; there is no running jump in it.

## In this order

| | Seen | Cause | Mended by | Seen to be right when |
|---|---|---|---|---|
| 1 (done) | The left hand flies through the face to the board | it goes straight from the hip to the board as the head comes down (`working.rs`, `blend_arm`) | led by the hand, low over the bench from the left, begun when the head is nearly there; it stays away where the right hand can do alone | never within 25 cm of the eyes, never in the middle of the view |
| 1b (done, ADR-0140) | Picking up has no movement: the thing is at once on its way to the hand | the hold begins at the click | the same system in reverse: the hand reaches, closes on the handle where it lies, then lifts it | the thing lies still until the hand is on it |
| 2 (done, ADR-0142) | The wrist bent oddly at the knife | bent forward and sideways at once, each inside its own range | the two ranges joined as the ellipse they are in people; the forearm behind the tool | bend and sideways together inside the ellipse in every stroke |
| 3 (done, ADR-0141) | Jump very bad, sprint jump weird | no crouch before, both legs tucked alike, no give on landing; standing and sprinting the same (`aloft.rs`) | recorded: crouch and arm swing, stretch, landing in the knees; sprinting, one leg leads and one pushes off | films beside the recording; the jump comes as soon as the key is pressed |
| 4 (done, ADR-0141) | Arms swing like a robot's | one plane, both sides alike, the trunk never turns against the hips (`upper.rs`) | recorded: trunk against hips, arms a little across the body, the elbow late, the wrist loose | films beside the recording; the range-of-motion test |
| 5 (done, ADR-0143, all the way round and on the ground since ADR-0144) | Which way round a thing is laid cannot be chosen | always what the arm has easiest | G held: it hangs over its place in the hand, and the wheel turns it | laid as shown |

Each is filmed from the eyes and from outside before it is handed over, and goes into the range-of-motion test (ADR-0128). The saw's feel is approved and stays.

A jump may not wait for its crouch: the body leaves the ground at the key press, as now, and the crouch is what the first moment shows.
