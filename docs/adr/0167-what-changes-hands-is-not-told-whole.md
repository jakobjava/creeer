# ADR-0167: What changes hands is not told whole again

- **Status:** Accepted, 2026-12-31. Amends the replication of solids (ADR-0057) and the wait for the player to lead what they took (ADR-0156). Protocol 84.
- **Context:** the user, 2026-12-30: "the players grabbing and handling almost feels violent. it seems to yank things".

## What was wrong

Whether a client may predict a body is part of what the body is told with. Taking a thing in hand changes that, so the whole thing was told again, its carved shape with it: 30.6 kB for a cog of 43 cells. The line to a client carries 32 kB a second (ADR-0113), and messages go in their order. The one that says "you have it now" stood behind the shape. It came 0.50 to 0.54 s after the key, also on one computer, and the more a piece had been worked the later.

The server holds a thing still for 26 ticks (0.43 s) until its player leads it (ADR-0156). For a cog that was over 0.1 s too early: the server drew it to the body by itself, and when the player's game learned of it, it had to be fetched back. That is a yank.

## Decision

`ServerMessage::Matter` tells what a body is made of now, without its shape. It is sent for a carved piece when it is taken or let go of, held fast or freed by a vice, or taken off a shaft. All else is told whole, as before: it is small, and may be told in another form in the hands. The order of the messages is unchanged, so it always follows the shape it belongs to.

## Prior work

[Unreal Engine](https://dev.epicgames.com/documentation/en-us/unreal-engine/replicate-actor-properties-in-unreal-engine) sends a replicated property only when it has changed, each by itself. Here the lines drawn on a solid were taken out of its shape for the same reason on 2026-12-25 (`ServerMessage::Marks`).

## Measured

| Taking up the cog | before | after |
|---|---|---|
| Sent | 30 579 bytes | 55 bytes |
| From the key to having it | 0.54 s | 0.02 to 0.04 s |

Test: `what_is_taken_in_hand_is_not_told_whole_again`.

## Measured and rejected

| Considered | Why not |
|---|---|
| The server waits longer for the player to lead it | It hides the late message and leaves the half second in the player's hands |
| The same for everything that changes hands (built) | A pole's form changes as it is taken, and dividers are set anew in the hands: the player's game kept the old one (two tests found it) |
| No limit on what is sent within one computer | The same fault would stay for everyone who plays over a network |
