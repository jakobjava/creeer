# ADR-0140: A tool is taken up by the hand that has gone to it

- **Status:** Built, 2026-12-25. Approved by the user, 2026-12-25 ("nailed it!").
- **Context:** the user, after putting down (ADR-0139): "picking up does not have an animation, can we just use a similar system to putting down (i guess jus in reverse)".

## What was wrong

G sprang the tool from the bench into the hand at the side. The arm ran after it. Nothing reached, nothing closed, nothing lifted.

## Prior work

The same as ADR-0139's: one movement with a bell-shaped speed (Flash and Hogan 1985), a hold chosen for where it ends (Rosenbaum et al. 1990). The eyes go to a thing before the hand does and stay on it until it is had (Land, Mennie and Rusted 1999), with the vestibulo-ocular reflex against the head's movement (ADR-0128).

## Decision

1. **The hand goes first** (`taking.rs`): it reaches to the handle in 0.35 to 0.75 s, closes on it, and only then is the server asked for the tool. Refused, the hand comes back empty.
2. **The way to the side is the way of putting down, backwards** (`creeer_server::client::laying`), from the very place and turn the tool lay in.
3. **Too far for the arm, the player steps up to it**, round what stands between, and stops when no nearer. Their own walking always comes first.
4. **How the hand takes it is what the arm has easiest there**, chosen once (`animate/laying.rs`, `takes`).
5. **The server holds a tool where it lay** for up to 20 ticks, until its player leads it away (`Carry::waits`), and has it by its handle again once it is at the side (`Carry::grips`).
6. **The way a player faces is told** (protocol 72, `AvatarInput::facing`): the server had guessed it from the walking, so after a step to the side it held the tool at another side than the one drawn. It costs a bit where nothing changed.
7. **The eyes stay on the handle** as the body steps (`planet_eyes.rs`): its steps turn the view, its lean only tips it, and the eyes never go below 0.35 m above it.
8. **What is asked for on the way is done after it:** G puts the tool down again, a click works with it; G before the hand has it calls the hand back.

Nothing here names a tool: whatever has a handle is taken so.

## Measured

`a_tool_is_taken_up_by_the_hand_that_has_gone_to_it`: scribe, saw and knife, each from where it lies on the bench of `--board`, server and client.

| | |
|---|---|
| Hand on the handle after G | 0.4 to 0.8 s; the saw, with steps, about 1.0 s |
| Tool at the side after G | 1.2 to 1.45 s; the saw 1.8 s |
| Tool moved before the hand is on it | under 1 cm |
| Hand off the handle on the way | under 2.5 cm |
| Tool below the bench's top | under 1 cm |

A tree test (`a_branch_bond_holds_under_load…`) counted untouched neighbour trees, gone back to the forest's record, as branches torn off; an axe carried a little differently brought that into its time. It now tells the two apart and asks as much of every other bond.

## Measured and rejected

| Tried | Result |
|---|---|
| The server lifting the tool as soon as it is taken | it hopped 3.5 cm up, then back to where the hand led it |
| The balance point as the grip after taking | the saw hung 25 cm too low |
| Straight to the tool | the player walked into the bench's end |
| Two searches for the elbow, each with its own steps | they disagreed at a gap in the shoulder's range: the hand slipped 4 to 17 cm for a frame. One search, looking 0.15 s ahead |
| The elbow's strain weighed three times; only steps the arm can follow; the way bowed out round the body | no better, or slower |
| The view turned by all the head's movement | leaning over the tool spun the view round, and the body after it |

## Left open

- What has no handle (a board, a stone) is still taken as before.
- Where the machine stands still for 0.3 s and more on the way, the player steps too far and leans back over it.

**Amended 2026-12-30:** the hand goes at 2.1 m/s at the most, not 2.6; laying down (ADR-0139) at 1.6, not 2.2, and no faster round than 8 rad/s ([ADR-0161](0161-what-is-held-is-moved-as-arms-move.md)).
