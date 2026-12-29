# ADR-0139: A thing is laid down by the hand that holds it

- **Status:** Built, 2026-12-24. Played and approved, 2026-12-25: "wow, 10x better".
- **Context:** the user on putting tools down: "the player moves the arm there but wrist turns by like 90 degrees", "if i place the saw on the table it kinda float there (with my hand almost like guiding it but not actually holding it)", "twists his hand and dislocates a shoulder".

## What was wrong

1. The tool flew by itself along straight pieces, turned as it had happened to hang, and the arm ran after it. Beyond the arm's reach it glided on alone.
2. It was drawn in the fist one way as it was carried, and turned another way by the game: as the put-down began, the wrist was wrung half round to meet it.
3. It stood still for about 0.07 s and then leapt 20 cm: the movement's clock ran before the server had said that the player steers it.
4. **A thing aimed at a gap between two bench boards was pressed 20 cm and more into the bench**, which could break. The place came from the one point under the crosshair.
5. A place aimed at was worked out from the standing eyes, not from where the player looked: the saw landed 20 to 25 cm nearer.
6. **Drawn things flew off when the machine stuttered**, up to 130 m, while the server had them where they belong. When a snapshot comes after the drawn moment, playback (ADR-0050) eases its guess out; it matched the guess's speed and acceleration over up to 5 s. A hand's steps are uneven: snapshots told 0.5 and 3.4 m/s by turns for one steady movement, so each guess of a tick threw the tool, and the next began before the last was gone.
7. **Aimed farther than the arm goes, the place was brought within reach, then forgotten**: told again from the near place, it was laid at the far one, 27 cm out of the hand.

## Prior work

Looked up 2026-12-24.

- **Reaching:** a hand goes from place to place in one movement, its speed a bell, the peak 1.87 times the mean (Flash and Hogan 1985, least jerk; Rosenbaum 2001).
- **End-state comfort** (Rosenbaum et al. 1990): people take hold and turn a thing so that the hand is at ease where it *ends*.
- **Games and VR:** recorded motion for the legs, solved arms for the hands (arXiv 2209.11478). A recording cannot know where the thing lies.

## Decision

1. **One movement, led by the hand** (`creeer_server::client::laying`): least jerk, up, over and down, about 1 to 1.5 s.
2. **How it is laid is what the arm has easiest** (`animate/laying.rs`, `lays`): every firm side it rests on, every way round, the handle rolled a little in the fingers, chosen once by the strain of the arm's joints. The palm is not under it.
3. **The tool stays in the fist.** Hand and tool turn as one from how it is carried to how it is laid; on the way the hand turns off the straight way as far as the arm has it easier (`eased`), and the elbow gives way before the hand does (`giving`).
4. **The trunk goes over with the arm**, up to 60 degrees forward and 34 to a side. What is still too far is laid as near to it as the arm goes.
5. **It rests on what is under all of it** (`spot.rs`, `lies_over`): its real underside is moved along the line of sight, then down, until any of it touches.
6. **The movement begins when it is drawn as steered**, and the place is worked out from the eyes that aimed.
7. **A guess is eased out in proportion to how long it lasted** (`interp/easing.rs`, `Blend::quick`): the speed over twice the ticks guessed, 4 to 24, the acceleration over half that; the place itself over 24 or more as before. **What the player holds is not guessed at all** (`Playback::knows`): from the newest snapshot on, the client's own plan for the hands carries it.
8. **Within reach is always judged from where it is aimed.**

Nothing here names a tool.

## Measured

The whole path is one test, server and client, on the bench of `--board`: `a_tool_put_down_is_in_the_hand_till_it_lies_on_the_bench`.

| | Before | Now |
|---|---|---|
| Hand off the scribe, saw, knife on the way, at most | 11 to 17 cm, 10 to 13 cm, 0.1 cm | under 1 cm, 1.7 cm, 2.4 cm |
| Strain of the arm at worst (1: a joint at its range) | 400 and more | 1.3 |
| Aimed at a gap in the bench, the saw is put | 93 cm below the top | on it |
| Bench after a saw laid on it 16 ways round | broke in some | whole |
| Drawn off its 2 m way, the worst of 126 kinds of stutter | 210 m | 0.14 m |
| The tool in the hand off the hands' plan, client and server at 25 to 60 frames a second | 0.85 m | 0.03 to 0.07 m |
| The knife aimed too far, out of the hand where it lies | 0.27 m | 0.015 to 0.024 m |
| Choosing how to lay it | | 1.2 to 3 ms, once |

## Measured and rejected

| Tried | Result |
|---|---|
| The eyes watching the spot on the way | looking steeply down, the view spun |
| The pieces' boxes as the underside | the body is one hull: laid over the knife, the saw was thrown off |
| Straight pieces at one speed | the machine-like halts the user saw |
| Leading by the tool's middle | the handle, and so the hand, swung wide round it |
| The straight turn from carried to laid | both ends easy, the middle at the joints' limits |
| Playback: the acceleration over 24, 12, 8 ticks, the speed as before | 31, 3.5, 2.4 m off |
| Playback: no acceleration matched | 3.5 m off |
| Playback: the speed over 24 ticks, the acceleration over 12, always | 0.21 m in the small test, 0.53 m in play |
| The guess eased in proportion, but what is held guessed too | 0.8 m once in play: run on for 8 ticks at a momentary 5.4 m/s |
| Playback: the speed over 12 ticks always | real stalls pop: 390 m/s² against a bound of 260 |
| Playback: once, not twice, the ticks guessed | a real stall's jerk 1,956 m/s³ against a bound of 1,500 |
| The elbow giving way in every hold, not only here | a hand sprang when looking about with a thing held |

## Left open

- **The player cannot choose which way round a thing is laid.** It is what the arm has easiest. (Since ADR-0143 the wheel turns it.)
- A made tool is one hull: a saw does not lie round a knife, it lies on it.
- Below 30 frames a second the elbow comes late for some frames of the quickest part of the swing: the hand was up to 26 cm off the tool for about 0.2 s, once. It is on it again well before the tool is down.
- `looking_about_the_hands_move_no_faster_than_a_reach` steps 10 ms a frame against a real clock: on a machine that stalls it reads a leap. Seen once in 16 runs of this code; it passed the other 15.
