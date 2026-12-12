# ADR-0064: The dedicated bench view (a stance at a measured surface)

- **Status:** Accepted for implementation (G3.1 phase 2, step 4 replaced; user decision 2026-12-12, `docs/milestones/g3-plan.md`). The lead renumbers this file at merge.
- **Builds on:** `docs/research/g3-drafting-jig.md` §0, §3.4, §3.6, §3.7, §4 step 4; ADR-0044 (drafting), ADR-0046 (one contact path), ADR-0053 (no magic HUD knowledge), LAWS 6, 7, 12.
- **Evidence:** `crates/creeer_sim/src/bench_top.rs`, `crates/creeer_server/src/world/bench_stance.rs`, `crates/creeer_client/src/bench_camera.rs`; tests cited under Measured.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Research §3.4 proposal 1 (Fine-key lean-in + boom assist, step 4 as written) | Standing close plus `Action::Fine` slowing the look and pulling the boom in; no protocol, no new action. | **Superseded by the user's 2026-12-12 decision** (`g3-plan.md`): "A dedicated bench view for close work on small parts; later the same seated view hosts CAD. Cuts stay ordinary contacts (law 7); only the camera and input change." The step-4 numbers (sensitivity x0.35, 0.15 s smooth) are kept; the Fine-key assist is not built. |
| Vintage Story (knapping/clay forming) | In-world grid on a real surface; sit (`G`) to get closer; free mouse while working. | **Taken in spirit:** the work happens on a real surface in the world, and getting closer is a body stance, not a menu. Its fixed template grid, prevented mistakes and inventory pop-in remain refused (LAWS 6–8). |
| Kingdom Come: Deliverance (smithing) | Close over-shoulder camera framing hands, tool and workpiece together. | **Taken:** the framing (workpiece fills the view, hands at its edge). Its timing-window quality scoring is refused (hidden knowledge, LAWS 8). |
| Car Mechanic Simulator (workshop interaction mode) | Camera cuts to a canned close angle of the part. | **Refused as a canned angle** — its lesson, kept, is that fine work deserves its own framing reached by aiming at the work. Here the framing is measured from the aimed surface itself (`BenchTop::view_from`), the avatar never moves cinematically, and the aim path is shared (below). |
| Hardspace: Shipbreaker / Teardown | Keep the world and move the camera; cuts land where aimed through shaped tools. | **Taken:** one aim path, camera-only change (§3.4's own conclusion). |
| This engine's eye-remap aim (`planet_aim.rs`) | Third-person games trace camera-then-character: what blocks the eye renames the target. | **Kept as the one path, parameterised:** the bench camera stands where the leaning eyes are, so its aim skips only that remap (the standing eye's ray meets the bench's near edge and would rename the workpiece as the bench). One inner pass serves both (`target` / `target_bench`). |

## Decision

1. **A surface is measured, never named** (`creeer_sim::bench_top`, pure `f64`,
   deterministic). `bench_top(body, position, turn, aim, feet, shoulders)`
   takes the solid's cells in its world pose (the same pose transform the aim
   raycast uses) and returns a `BenchTop` when the aimed solid's topmost
   near-horizontal face cluster is: normal within 10° of world up (the planet's
   radial up from `feet`), coplanar within 5 mm, total area >= 0.10 m², surface
   height 0.70–1.10 m above `feet`, and the aim within `reach::ARM` (0.75 m) of
   `shoulders`. `BenchTop { point (aim on the plane), up, tangent, area,
   span_min, span_max }`; the caller pairs it with the body id it aimed at
   (the sim crate has no entity ids, and `SolidBody` carries no pose — hence
   the pose arguments, where the brief's sketch had the body alone).
   The tangent (principal axis) is computed over the cluster's face
   *vertices*, not only its centres: a one-face top (one slab) has exactly one
   centre and no axis, while its corners still run longest the long way.
   Height is the cluster plane's height over the feet along world up.
   Shape only: no material, item or tool ids are ever consulted (LAWS 7), so
   the parallel bench-content branch's bench qualifies by these numbers alone.
2. **The stance is a server-held transient anchor, touching no physics.**
   `Command::Stance { target, on }` (explicit and idempotent, so a lost race
   cannot toggle it back on) is judged as the player saw it (`reached`):
   the server measures with the same predicate, requires the hands to hold no
   body (a held tool is fine — it is how the work gets done), and records
   `{ BenchTop }` per player. Take again (`on: false`), any movement input
   (`walk != 0` or `jump` in `steer()`, then processed normally), or a refusal
   leaves it standing as it was. The stance is told back to its owner only
   (`ServerMessage::Stance(Option<StanceView>)`); it is never saved.
   Protocol 50 (46 at the g3 tip; 47–49 claimed by parallel branches — the
   lead renumbers). Entering on the client is predicted exactly as a grab is
   and corrected by that message.
3. **The bench camera is client-only, on the one aim path.** Take while the
   crosshair qualifies (and the hands hold no body — a made tool held at its
   balance is what the server told in `ItemLook::grip`) toggles the view
   instead of grabbing the bench top: grabbing a nailed bench top slab is not
   a player outcome, and every other Take behaves as before. The camera
   stands `view_from`: 0.52 m above the anchor and 0.30 m back toward the
   player (about 0.60 m off, pitched down about 60°) — back toward the avatar
   generally, which is along the tangent at a bench end and across it at the
   long edge. The wheel slides the anchor along `tangent`, clamped to the
   measured span. The mouse looks about the anchor (yaw <= 0.7 rad, pitch
   <= 0.4 rad) at sensitivity x0.35, smoothed over 0.15 s in and out; the
   camera pose blends over the same 0.15 s. Ending up over 0.5 m from where
   the stance was taken (the avatar's centre at entry) also leaves the view.
   `planet_aim` is parameterised (`target_inner(view, camera, from_eye)`),
   `aimed_now` dispatches on the view being up, and every caller (strike,
   dig, prompts, sounds) shares that one pass — no forked aim logic.
   Nothing in this branch knows about cuts, tools or activities: tools in
   hand behave exactly as anywhere else, judged by the same contacts.
4. **Later, seated CAD reuses this anchor:** `BenchTop` (point, up, tangent,
   span) is a general measured surface, not a bench-shaped type, and the
   camera pose is derived from it alone.

## Measured

- **Predicate** (`bench_top::tests`, 6 tests): a 0.90 m, 0.40 m² top qualifies
  (area, point height, level up, long-axis tangent, span width 0.80 m exact);
  a 20° slope refuses; 0.05 m² refuses; tops at 1.40 m and 0.50 m refuse; an
  aim beyond `ARM` from the shoulders refuses; a quarter-turned pose measures
  its tangent along the turned long axis and its camera stands 0.60 m off
  pitched down cos = 0.866 (60°).
- **Server stance** (`world::bench_tests`, 3 tests, analytic bench solid
  spawned test-only): Take-on-qualifying sets the stance at the aimed body
  with the anchor within 5 cm of the aim; Take-off clears it; both told to
  the player in order. **Physics invariance:** every solid's pose bits,
  revision and mass are bit-identical before enter+exit (snapshot compared
  exactly). A movement key clears the stance and the avatar still walks
  (> 0.2 m in 0.5 s of steer+step from this staging); jump alone clears it
  too. Holding a box is refused ("the hands hold a body") with the stance
  unchanged; holding a tool takes the stance.
- **Aim accuracy at the bench** (`client::aim::tests`, 25-ray grid from the
  bench camera pose onto a workpiece solid on the measured top): the client's
  `Connection::aim` point against the solid's world-pose raycast — **median
  0.261 mm, max 0.298 mm** (the snapshot pose quantisation, ~0.25 mm), inside
  the 5 mm gate. The client-side seam grid (`bench_camera::tests`) agrees
  exactly (0.000 mm, same transform both sides).
- **Same inputs, view on/off:** supported at the aim seam plus the accuracy
  test above, as the brief allows when no replay harness fits — but not
  literally identical outcomes, and the earlier wording claiming so is
  withdrawn (REVIEW #4): `target` and `target_bench` are one inner function
  differing only in the eye-remap, so their results agree exactly when the
  eye ray is unblocked, and differ exactly when it is blocked — which is the
  intended bench behaviour (the standing eye's ray meets the bench's near
  edge where the bench camera's does not; Decision 3). Every caller still
  goes through the one `aimed_now`, and the server judges whatever `Target`
  either path sends by the same reach/contact rules. A recorded-play replay
  of a full bench session is not run (below).
- **Cost:** the predicate runs once per Take press over the aimed body's
  cells (faces of one solid; the stance tick itself is a map insert/erase and
  one branch in `steer()`), the camera is client-frame only. No per-tick or
  per-frame measurement beyond the existing aim pass, which the bench pose
  feeds exactly as the boom did.

## Measured and rejected

| Experiment | Result |
|---|---|
| Principal axis from face centres only (as briefed) | Degenerate on a one-slab top (one centre, axis undefined — measured tangent came out as the arbitrary basis vector). Replaced by face vertices (above); centres still dominate a multi-slab top's spread. |
| Tangent-back camera offset only (the brief's example) | At a bench's long edge (where a player mostly stands) the camera would sit sideways along the bench, not between player and work. Generalised to back-toward-the-avatar; identical at a bench end. |
| Exit measured from the bench point itself | A qualifying aim can already be ~0.52 m from the avatar's centre (ARM geometry at 0.90 m height), so the view would eject players at entry. Measured instead from the avatar's centre where the stance was taken (0.5 m of travel/push ends it), as recorded in Decision 3. |

## Limits / not verified

- No interactive playtest (headless agent): the 0.15 s blends, the look-about
  the anchor and the wheel slide are unit-tested geometry, not felt. The
  own-body hide while the view is up follows the boom's near rule.
- The bench-content branch's bench is not in this tree; qualifying is by the
  numbers above (a top slab solid at 0.70–1.10 m). A bench built as a
  fastened structure (not a `SolidBody`) will not measure until it is a solid
  the aim can decode — the predicate's contract, stated for that branch.
- Stance while holding a made tool predicts entry from `ItemLook::grip`
  (the server's own tool flag is authoritative and refuses bodies either way).
- Save: none (transient). Protocol: 50, flagged for the lead's renumber.
