# ADR-0033: Fastened joints

- **Status:** In progress (G2.1 built 2026-10-23; G2.2 adds the laws from the fasteners' data)
- **Context:** G2 (`docs/milestones/done/g2-plan.md`). Buildings are built by hand: parts are fastened where they touch, with nails, pegs and lashings, and later bolts and welds. A building stands or falls by its members and its joints. Each joint's stiffness, slip, strength and failure must come from what fastens it.
- **Builds on:** ADR-0004 (the implicit structure step as an energy minimisation), ADR-0005 (members' plasticity and fracture)
- **Evidence:** `creeer_physics::structure::fastened` (law → equivalent member), `element.rs` (a joint's measures), `plastic.rs` (withdrawal), tests `structure/fastened_tests.rs` and `element_tests.rs` (gradients of a joint against finite differences)

## Prior work

The survey is in `docs/milestones/done/g2-plan.md` ("Prior work"); what decided this ADR:

| Source | What it does | For Creëer |
|---|---|---|
| KSP, Besiege, Garry's Mod | Rigid parts on joints that break at a force or torque limit | Rejected: a limit is not a law; nothing slips or yields first |
| Valheim, 7 Days to Die, Rust | Support values that decay along a graph from the ground | Rejected: no forces at all |
| EN 1995-1-1 §7.1, §8.2–8.3 (Eurocode 5) | Dowel-type fasteners: slip modulus K_ser (Table 7.1), the lateral capacity by Johansen's yield modes (eq. 8.6), withdrawal (§8.3.2), their interaction (§8.3.3, eq. 8.27–8.28) | Taken: the law's numbers (G2.2), the interaction's form |
| Foschi (1974); Folz & Filiatrault (2001, CASHEW) | A nail's load–slip backbone: P = (P₀ + K₁δ)(1 − e^(−K₀δ/P₀)), then a peak and a fall | Adapted: elastic at K, yield, a linear rise to the peak, slip at the peak until failure (the members' own hardening law) |
| Multibody bushings (e.g. MSC Adams' BUSHING) | A 6-DOF spring between two frames, its offsets measured in the first frame | Taken for the joint's measures (below) |
| Sandberg, Bulleit & Reid (2000); Schmidt & Daniels (1999) | Pegged timber joints: yield theory with peg modes within −16 %/+2 % | The same law shape fits pegs (G2.2) |
| EN 1993-1-8 | Welds and bolts: capacity, bearing, friction grip | They fit the same law shape: later data entries |

## Decision

**A fastener is a short member.** It runs from one member's axis to the other's, across the faces where they touch. So a joint is an `Element` between a node of each member, of length L (the distance between the two axes), with a section and material made equivalent to its law (`JointLaw::equivalent`). Members' whole machinery then serves joints too: the step, its matrix and factorisation, plasticity within the step, fracture, damping, saving and splitting a structure. No second element type runs beside them.

- **Slip across** is the short member's shear. A lateral offset δ gives the force 12·EI/(L³·(1 + Φ))·δ. With Φ = 12·EI/(κGAL²) = 100 (`SHEAR_DOMINATED`) that is the slip modulus: κGA/L is set to K·(1 + 1/Φ), exactly.
  - Its end moments are F·L/2, so the members' plastic hinges cap F: plastic modulus Z = F_y·L/(2σ).
  - The flow stress then hardens to the peak at the peak's slip, holds there, and the joint breaks at its last slip. Elongation = plastic slip/L, since both ends' hinges turn by δ_p/L, each straining by half of it.
  - These are Johansen's ductile modes, as the members' own plasticity.
- **Along the fastener:**
  - In compression the joint bears on the wood: stiff, with the bearing capacity as its axial capacity (A = bearing/σ).
  - In tension the fasteners pull out. This is brittle: after each step a joint with (F_ax/R_ax)^e + (F_la/R_la)^e ≥ 1 breaks at once (EN 1995-1-1 §8.3.3; e = 1 for smooth nails, 2 for others), its slip force F_la taken from its end moments.
- **About the fastener:** GJ/L is its twist stiffness, yielding at its torque. One nail is close to a pin; a group holds Σ K·r².
- **A joint measures as a bushing, in the first member's frame.**
  - Its stretch is the separation along the fastener: d·t_a − L, with t_a member a's axis carried by its node's turn.
  - Its other measures use d/L where a member uses the unit chord.
  - Measured with the chord, a joint slipping 5 mm read as a stretch of δ²/2L, and its slip force turned with the chord. Both became 65 N of pull on a 600 N withdrawal: a nailed joint failed by withdrawal at a third of its last slip. Two members slipping past each other do not move apart.
  - Exact gradients (d(d·t_a) = t_a·dd + δθ_a·(t_a × d)) are checked against finite differences. Rigid motions measure nothing.
- **No mass, no buckling, no shape.** Density 0 (a nail's grams are the members'), never split by `buckling.rs`, extent 0 (members' collision balls and drawing ignore it).
- **Saves:** a member's `crooked` byte becomes a flags byte: bit 0 crooked, bit 1 a joint's capacities follow. Members save bit for bit as before, old saves load unchanged, and no save version is raised.

## Measured and rejected

| What | Measured | Why rejected |
|---|---|---|
| A separate joint element type beside the members | Not built | Every pass (evaluation, assembly, factorisation, plasticity, fracture, save, splitting) would need a second path. The equivalent member needs only its measures and a withdrawal check |
| The chord's stretch and direction for a joint (a plain short member) | A nailed joint (7·10⁵ N/m, 1,300 N peak, 15 mm last slip) failed by withdrawal at 4.8 mm of slip: 65 N of pull from the chord tilting 3° | Two members slipping past each other do not move apart: the bushing measures |
| Asymmetric axial stiffness (bearing stiffer than withdrawal) | Not built | A kink in the energy at zero; withdrawal's slip before its peak is small. One axial stiffness, the bearing's, with withdrawal as a capacity |

## Validation

`structure/fastened_tests.rs`, with a law of a few nails in softwood (orders of EN 1995-1-1's values):

| Test | Result |
|---|---|
| Slip under 200 N, bearing under 500 N (statics) | F/K to 10⁻⁹ |
| Twist under 1 N·m | T/K to 10⁻⁹ |
| Ramped to 0.9 of its yield | No yield; elastic slip within 2 % |
| Ramped to 1.5 of its peak | Fails at its last slip, within 15 % (the ramp's last tick) |
| Pulled to 0.9 / 1.1 of its withdrawal; pressed with 10× | Holds / lets go / holds |
| Pull and slip each at 0.6 of capacity | Smooth nails (e = 1) let go; e = 2 holds |
| Undamped elastic swing, 4 s | Energy within 10⁻⁶ |
| Save and load | Bit for bit; a member's flags byte is a bool's |

**Stiff joints and the step.** A joint of 7·10⁵ N/m across and 5·10⁶ along, on 10 kg, rings at ω·h ≈ 4.4 and 12 at 60 Hz. As with stiff members, the step cannot resolve it, and the energy guard's dissipative fallbacks take its ringing. The same section as a plain member lost even more (99.6 % against 93 % of a 0.2 m/s swing in 2 s). In a building, joints sit between members of hundreds of kilograms, and the step's damping of vibrations it cannot resolve is the solver's (ADR-0004), not the joint's.

## Limits

- A joint's rotation about its lateral axes (members rocking on each other) is resisted by its equivalent bending stiffness and capped at F_y·L/2, not by the members bearing on each other. Members colliding with each other come in G2.5.
- The backbone is piecewise linear (elastic, linear hardening, plateau), not Foschi's exponential, and has no falling branch (failure at the last slip). There is no cyclic pinching (CASHEW).
- Withdrawal is brittle at its capacity, with no slip before it. (Replaced in G2.11: a fastener pulled yields and draws out along a falling curve, below.)

## G2.2: the laws from the fasteners (2026-10-23)

`creeer_building` (`fasteners.rs`, `law.rs`; tests `tests.rs`) works out each joint's `JointLaw` from its catalogue entry (`data/fasteners.ron`) and the two parts' woods:

- **Nails and pegs** (dowel-type, EN 1995-1-1):
  - **Embedment:** f_h = 0.082·ρ·d^−0.3 driven, 0.082·(1 − 0.01·d)·ρ bored.
  - **Yield moment:** M_y = 0.3·f_u·d^2.6 for a nail; a peg's plastic moment, f_m·d³/6.
  - **Lateral yield:** the least of Johansen's six modes (eq. 8.6, without its 1.05 and 1.15).
  - **Rope effect** (smooth nails, modes c–f): min(F_ax/4, 15 %).
  - **Withdrawal:** 20·10⁻⁶·ρ²·d·t_pen, scaled from 8·d to full at 12·d, capped by head pull-through 70·10⁻⁶·ρ²·d_h². Pegs: a tenth of their slip capacity (an estimate).
  - **Slip moduli:** ρ_m^1.5·d^0.8/30 and ρ_m^1.5·d/23 (Table 7.1), with ρ_m = √(ρ₁ρ₂).
  - **Penetration:** a nail must reach 6·d into the second part. A peg, which runs through, must reach past the shear plane by its own diameter.
- **Lashings** (derived; no published law was found):
  - n turns press the parts together with 2n times their tension, and they slip by friction on that. The slip starts at the hand-drawn tension (a quarter of the cord's strength) and peaks at the cord's strength as slipping draws it tight.
  - Pulled apart, the 2n strands break.
  - Stiffness: the strands' E·A over a turn's length.
- **Shared by all:** bearing as compression across the grain over the contact area, f_c,90·A. Axial stiffness from the two woods' E₉₀ = E₀/30 (EN 338) in series over the distance between the axes.
- **Wood's density** is EN 1995's: at 12 % moisture. Green woods' `density` holds their water (800 kg/m³ for spruce), so they now carry a `seasoned` density: red spruce 450, red pine 515, paper birch 620 kg/m³ (Wood Handbook Table 5-3a, specific gravity at 12 % × 1.12).
- **The catalogue:** `nail_75` (3.1 × 75 mm), `nail_100` (4 × 100 mm), `peg_25` (birch), `bast_lashing` (spruce bast, four turns). Its header says how to add entries; `creeer_tools validate` checks them.

| Test | Reference | Result |
|---|---|---|
| 3.1 mm nail in C24, slip modulus | 708.7 N/mm (Table 7.1) | within 0.1 % |
| 4 × 100 mm nail through 50 + 50 mm C24 | mode (f) 1,097 N; withdrawal 706 N (head 1,000 N); rope 165 N | within 0.2 % |
| 75 mm nail with 15 mm in the second part | under 6·d | refused |
| Two nails 4 cm off the middle | twice the slip capacity; twist (2·0.04² + 2·d²)/d² = 202 × one | exact |
| Bast lashing, four turns | breaks at 3,840 N apart; slips at 0.25 to 1 × 0.4 × that | exact |
| Every catalogue entry on green spruce | valid, and its law builds an equivalent member | all |
| Green spruce's density for fastening | 450 kg/m³ seasoned | exact |

## G2.3: building by hand (2026-10-23, in progress)

**Growing a structure in place** (`creeer_physics::structure::grow`):
- `insert_node(e, t)` puts a node into a member as it lies now, on the cubic through its ends and their tangents. Its plastic deformation is shared, and mass and momentum are kept.
- `append(other)` takes another structure in as it is: moving, bent, loaded.
- `join(a, b, law)` makes a joint between two nodes as they lie. A joint keeps b's rest frame relative to a's (`Fastened::to_b`), so a joint made between nodes that have turned apart measures nothing.
- Building onto a loaded structure keeps its sag (tested): nothing springs back.

**Parts** (`creeer_building::assembly`): a wooden rod or block item, or a felled log with no branches on, becomes a member where it lies, moving as it moved.
- Split into elements at its joints and at least every metre.
- Collides as a prism round its axis (a twelve-sided one for round parts, a box for boards), split in halves on each element's two nodes.

**The fasten command** (`Command::Fasten { target, fastener }`, protocol 26; `creeer_server::world::building`, `building_parts`):
- The aimed part and the part touching it nearest the aim are fastened after the fastener's time (`seconds` in `data/fasteners.ron`: estimates), if the player's hands still reach the point (kept in the part's frame while the work goes on).
- Both hands must be free: a part is propped or held by someone else.
- On a creative server any fastener is at hand. In survival a lashing takes a bast strip from the pockets; nails need iron and pegs a bored hole (G3).
- The second structure is taken into the first; the joint goes between nodes put into both members where they touch.
- The joint's law comes from the two members' woods and thicknesses. The bearing area is taken as the narrower member's thickness squared (an estimate).

**Records:** each built structure keeps the items it was made of (for salvage, G2.6) and each element's wood, saved in the section `BILT` (save version 13).

**Replication:** `Frame` carries each member's own radius (joints 0, not drawn).

**Found: face patches on multi-node structures.** Until now structures collided only as balls on their nodes. Hulls and boxes on a structure's nodes diverge in its first step on the ground, while rigid bodies with the same shapes are fine.
- **What was found so far:** a face's corners have no stiffness of their own, only coupled blocks built for rigid bodies; and a lifted corner's friction gave negative stiffness in a node's block.
- **Status:** both are addressed in the structures' contact blocks, and the divergence remains. It is being worked on (`faces_on_structures_nodes_repro`). The tests that need it are ignored until then.

Client: J fastens what the crosshair is on with the chosen fastener; K chooses the next.

## G2.4: posts in the ground (2026-10-23, the law)

`creeer_building::soil` makes a post's buried length a row of soil springs, one per node: each a joint to a fixed node in the ground beside it (`Structure::anchor`). This is the Winkler model of laterally loaded piles (Reese & Van Impe 2011).
- **Across:** subgrade reaction n_h·z/d (Terzaghi 1955: 2.2 to 7.0 MN/m³ from 30° to 40°) plus 67·c/d (Davisson 1970). It yields at Broms' ultimate pressure 3·K_p·σ'_v·d, plus 9·c·d below 1.5·d, over the node's span.
- **Along:** skin friction by Fellenius' β-method, β = (1 − sin φ)·tan(⅔φ), plus half the cohesion. Pressed, the foot bears N_q·σ' + N_c·c (Meyerhof; `tip`).
- **Soil never snaps:** no brittle withdrawal, and a spring flows on at its pressure.

**Found on the way, fixed for every joint:**
- A joint's slip and its bearing do not share a section. The members' N–M interaction (N/N_p)² + |M/M_p| ≤ 1 had cut a soil spring's hold as soon as the post pressed along it: skin friction is far below the pressure across. Joints have their own interaction, the fasteners'.
- A joint fails by its slip only. Its bearing crushing and its turning flow on; counted, a turned post's springs broke long before they slipped.
- The withdrawal interaction breaks *beyond* 1, not on it. A joint at its peak slip (ratio 1 to rounding) broke at the first trace of pull.

**Validation** (`soil_tests.rs`): a 150 mm timber post, 0.8 m in sand (1,800 kg/m³, 30°), loaded across 1.6 m above the ground.
- The reference is the rigid short post's limit with the soil's pressure on both sides of where it turns (Brinch Hansen 1961), 548 N. Broms' toe force gives 848 N, the cruder bound.
- At 0.9 of the limit it leans 15 cm and comes to rest; at 1.1 it is pushed over.

**Measured and rejected:** a ground node 5 mm instead of 5 cm from its post node (to shrink any shear the turning post's node might cause in the equivalent member). No change in the collapse load; the cause was the three rules above.

**Not yet:** setting a post in a dug hole and backfilling it, in the game.

## G2.5 and G2.6: falling apart, taking apart, cutting (2026-10-23)

**Falling apart** (`World::fall_apart`, server `world/apart.rs`).
- After each step, a structure whose broken members or joints leave pieces no longer held together (`Structure::pieces`) becomes one body per piece, as it is: moving, bent, loaded. Its first piece keeps its body and entity; the others are new.
- Mass and momentum are kept exactly (tested). One body's shapes never collide with each other, so this is how a collapse's pieces meet.
- What the world kept for the body is renumbered (joints) or dropped and found again next step (anchors, contacts, contact energies). Air and water forget it (`Surroundings::forget`).
- Pieces that are only fixed nodes are dropped.
- Each piece's record takes its elements' woods. The items stay with the first piece.

**Replication:** Plastic deltas now carry a structure's node count (a split shrinks it; before, the client kept drawing the nodes that had left) and, when its members change, their radii.

**Taking apart** (`Command::Unfasten`, protocol 27; `world/unbuilding.rs`): the joint nearest the aim on a built structure has its fasteners taken out after 10 s (an estimate), if the hands still reach it. It is severed (`Structure::sever`), and what it held may fall apart.

**Cutting a built member:** an edged blow on a built member cuts into the one nearest the point as wood is cut (`chop::chopped`, with the wood's strength across the grain). Its binding bears the cutting force, as for trees. Once the notch reaches through the member's thickness (`chop::notch_volume`), the member is cut there: `Structure::cut_at` makes a node on each side of the cut, each piece of the member whole on its own side with its own mass and turning inertia.

**Aiming at a built structure** (client): the ray meets each member as a capsule round its axis.

**Tests:**
- The joint pulled from two nailed poles: two bodies, mass and momentum to 10⁻¹²; in the server, two entities each with its record.
- Taken apart by command after 10 s: two poles.
- An axe cuts a built pole through: it falls apart.
- `cut_at`: two pieces, mass kept, nothing broken.
- The crash scene's frame: either drawn broken or in pieces, and drawn as the server has it.

All stress and play hashes are unchanged at both lengths: in those scenes, members break but nothing comes fully apart.

**Limits:**
- Salvage gives no items back yet: a piece that fell apart stays a member body.
- Cuts under way are not saved.
- Undoing a joint takes the same 10 s whatever fastens it, and returns no fastener.

## G2.4 in the game: setting a post (2026-10-23)

`Command::SetPost` (protocol 28, the P key; `world/posts.rs`): a part standing with its foot in a dug hole is backfilled after 30 s (an estimate) if the hands still reach it. In survival this takes a scoop of dug ground from the pockets.
- **Nodes:** every member reaching below the ground gets nodes along its buried length, every 0.1 m at most.
- **Springs:** each buried node gets its soil spring (`Soil::spring`) for its depth, span and thickness. The deepest node also bears on its foot (`Soil::tip`).
- **The soil:** the ground's own rock 0.6 m beside the post (a hole dug for a post is air; the backfill is that ground put back): its bulk density, cohesion and friction from `rocks.ron`. Solid rock holds no post this way.

Test: a 100 mm green spruce pole stood 0.28 m down in a hole. Let go, it falls over (more than 30°). Set, it stands within 3° after 3 s.

**Limits:**
- The hole is still drawn open after backfilling. The fill is the springs, not the terrain: filling the terrain would push the post out of the ground.
- The ground beside is judged in one direction only.
- A post's soil springs lean on the post's axis taken as the plumb.

## G2.8's log bridge: what it found (2026-10-24)

The *log bridge* scene (`play/log_bridge.rs`: two players nail a plank across two sills, then crates fall on its middle until it fails) found four things before it held:
- **A pole laid across two poles rolls off one, and round logs under a plank are rollers.** On ground sloping 2–3 % they rolled out from under it. Real builders hew sills square or chock them, so the scene uses squared sills and a sawn plank. That's a play matter, not a bug.
- **Work under way kept its point in the part's node-0 frame.** When the other end's nail made the part a built structure, its node 0 moved from the plank's middle to its end, and the second nail's point went astray. Points are now kept in the world: parts settle by millimetres in the seconds the work takes.
- **Faces lying on each other touch over their whole overlap,** and the contact's point can be anywhere in it: up to 16.5 cm from where the player aimed, on a 15 cm plank on a 15 cm sill. Fastening now takes the touching parts nearest the aim within 30 cm (was 15 cm).
- **Parts resting on each other rock by millimetres,** so they count as touching within 1 cm (was 5 mm): as near as a nail draws them together.

The scene's test (both ends nailed by tick 899; under the crates, the bridge breaks or comes apart) passes. At full length it takes 35 s in release, so it is run by hand.

## G2.9: fastened to standing trees (2026-10-26)

The user asked to build with the trees that stand ("nail something to it"). A part (or a built structure) touching a standing tree's trunk is now lashed, pegged or nailed to it as to another part: J aimed at the part or at the trunk, after the fastener's time.

**Prior work:**

| Source | What it does | For Creëer |
|---|---|---|
| Treehouse practice: the treehouse attachment bolt (TAB, Garnier limb; Nelson Treehouse, treehousesupplies.com) | One large bolt with a collar bearing on the stem, the beam on a long perch away from the trunk, so the tree can grow and few holes wound it. Builders warn that trees moving in wind shear nails, screws and bolts | The tree as a fixed support is what a single tree with a TAB is. Sway is not modelled (a limit), so that failure is absent. A TAB is a bolt: a fastener kind of its own with G3's iron |
| Wood Handbook FPL-GTR-282, ch. 8 | Nails driven into green wood and pulled before it dries hold about as in seasoned wood; the withdrawal equation holds for seasoned wood or unseasoned wood that stays wet. Wood drying round a nail, or wetted and dried, can drop it to a quarter | A living stem stays wet: its side is taken at its species' density as EN 1995 takes it (12 %), as a felled log's is. The loss on drying is a limit for every green part |
| EN 1995-1-1 §8.3.2 | Cuts withdrawal by a third for timber fastened near fibre saturation that will dry under load | Not applied to the stem (it never dries); see the limit above |
| Shigo (1977), CODIT | A tree walls off a wound, and grows round a fastener over the years | Not modelled: trees do not grow in the game |
| Survival builders (The Forest, Sons of the Forest) | Pieces snap onto trunks as fixed anchors | Snapping rejected (principle 13). Kept: the tree as a fixed support, now with a law |

**Decision:**
- **The tree is the other member.** Its side (`fasteners::side`) is the species' living wood (`data/flora/trees.ron`'s `wood`, e.g. `birch_green`), as thick along the fastener as the stem is there (2·r(z)); a lashing goes round that. The part's side is its member's wood and thickness. The law is the fastener's as between two parts (Johansen's modes, K_ser, withdrawal; a lashing's friction clamp): one fastener, the contact the thinner's thickness squared.
- **It does not bend.** The joint runs from the part's node (put into its member where it meets the stem) to the stem's axis at that height, axis to axis as between two parts, so the law's `between` is the real distance. The axis end is held fast to the world (`Structure::fix_to`, which `Structure::anchor` is now built on).
- **Nothing more is kept.** A node held fast on a tree's axis (within 0.1 mm) is a joint to that tree. That holds through saves, pieces falling apart and nodes put in, since the forest grows the same trees from the seed. The save version is unchanged and old saves load as before. No protocol change either: `Fasten` and `Unfasten` with a target on no body name a point on a trunk (`creeer_net`'s docs say so), and the server finds the tree and the part touching it there.
- **Touching a tree:** the world reports a contact of the part on a trunk's box, its normal within 60° of level in the tree's frame (the ground's is along the stem). The joint's place is the round stem's side facing the part's axis where the two axes come nearest (segment to segment), within 30 cm of the aim.
- **Felled, it lets go.** `fell` severs every joint fixed to the tree above the cut, and what they held falls (or comes apart next step). Joints below the cut hold to the stump.
- **Taking it apart:** U at the part or at the trunk. A tree joint is found by its end on the part, since its middle lies inside the stem.
- **Survival as for parts:** a lashing takes a strip of bast from the pockets; nails and pegs wait for G3.
- **Client:** J and U aimed at a standing tree's trunk send the trunk's point (`fastening.rs`), as strikes aim at trees.

**Measured and rejected:**

| Tried | What happened | Why rejected |
|---|---|---|
| The contact's own point as the joint's place (as between parts) | A pole leant on a trunk touched its box with a side face, whose patch pressed at its middle: the point lay 0.8 m down from the pole's top, which was what touched, and the joint went to the pole's middle | Replaced by the axes' nearest points |

**Tests** (`world/tree_joints_tests.rs`, `structure/grow_tests.rs`). A 50 mm green spruce pole is leant like a ladder on a 15–30 cm tree near the spawn (green birch), its top 1.6 m up, and nailed with `nail_100` by a player's command.
- The law: slip modulus 1,227 kN/m, yield 1,222 N, peak 1,405 N, withdrawal 1,148 N.
- 490 N down and 196 N along the trunk's face on its top: it moves 0.3 mm and nothing breaks. Not nailed, the same push along the face slides it off.
- 2.5 kN along the face: the nail lets go within 2 s, and the pole falls more than 0.3 m.
- The tree felled at 0.5 m: the joint lets go at once, and the pole falls more than 0.5 m once the trunk is gone.
- Saved and loaded: the same bytes, the joint kept, and it still holds 2 s on.
- U aimed at the trunk: not before its 10 s, gone after.
- End to end in survival: bark stripped into a pocket, the branch put down, nails refused, then J at the trunk with `bast_lashing`. Lashed after 30 s, the strip gone into the structure's items.
- Physics: a bar fixed to the world at one end by `fix_to` and pinned at the other slips by half its weight over K, its fixed node unmoved.

The play and stress hashes are unchanged at both lengths: their scenes keep within the spawn's clearing, where no tree stands, and *lumberjack*'s felling has nothing fastened to let go. (*toolmaking*'s differs from its golden at both lengths, as it did before this change, from the made tools' commits since the goldens were last renewed: left for that work to renew.)

**Limits** (also in `docs/future-improvements.md`):
- The tree does not bend, sway, grow or take the load: nothing fastened to it pulls it over or breaks it, and wind does not work its joints loose.
- Felled, its joints let go: the trunk does not carry down what was nailed to it. Nothing new can be fastened to a stump, though joints below a cut hold.
- A notch cut into the stem beside a joint does not weaken it, and bark is taken as wood.
- The part rests on the trunk's box (a square of the disc's area) while the joint is measured to the round stem.
- A lashing round a trunk takes one strip whatever the girth.

## G2.11: nails where parts cross, by hand (2026-11-14, stream B2)

Found building the bridge site's deck (ADR-0039): a player's J could not nail two parts already of one structure (the third crossing of a board whose first made the deck one), and a nail went through whichever part was aimed at (up through a 150 mm stringer, 25 mm into the board above it: under the 8 diameters a smooth nail needs to resist pulling, accepted by the 6 diameters `law.rs` asked, and let go at once).

**Prior work** (for what is decided here; the laws' sources are G2.2's above):
- EN 1995-1-1 §8.3.1.2 and §8.3.2(7): a smooth nail's pointside penetration at least 8·d; its withdrawal cut by (t_pen/4d − 2) below 12·d, to nothing at 8·d. §7.1 and §8.3.1.1: a group's slip moduli and capacities add per fastener.
- Carpenters' practice (framing and decking guides; BTCV *Footpaths*): a deck board is nailed down through the board into the joist or stringer, two nails at each crossing, the nail two and a half to three times the board's thickness, driven from the side the carpenter stands on.
- Games: The Enjenir nails pieces where they meet, one nail a joint, chosen by the game; Besiege and KSP join parts rigidly at attachment points. None nails through a part the player chooses.

**Decision:**
1. **What touches at the aim** (`world/building_crossing.rs`): another body (the world's contacts), a standing tree, or another member of the same built structure. A built structure's members do not collide with each other, so where two touch is found from how they lie: their axes' nearest points, each section about its axis (`Structure::member_frame`), touching within 3 cm and across both (two pieces of one member, end to end, are no crossing).
2. **Which way:** from the side the player stands on (the part between their eyes and the other), through it into the other; seen edge-on (the eyes within a fifth of the way of the crossing's plane), through the thinner. A scene's world nails through the part it names first, as before.
3. **How thick along it:** each part's section's reach along the nail (`MemberFrame::reach`: a round part's radius, a box's |n·y|·h_y + |n·z|·h_z): a stringer on edge is 150 mm down a nail, 75 mm across one. The bearing is still the thinner's thickness squared (an estimate, as before).
4. **Several nails at a crossing are one joint**, the law of their number and spread (Σr² about the crossing, `Placement`): the joint stays between the two axes at the crossing's middle where the first was made; each further nail remakes its law in place (`Structure::refasten`: its frames and slip so far kept). How many it holds and their spread are read back from the joint itself (its withdrawal is n nails', its twist k·(Σr² + n·d²): `Structure::joint_twist`), so nothing more is saved (the count to within 15 %: the parts settle by a millimetre between nails, and a nail just reaching 12 diameters into the part behind loses some of its grip by it). A nail goes in nearest where aimed within the crossing, two diameters inside both parts' edges. A crossing fastened with another fastener already is refused. Between two bodies, the two members taken are those that touch nearest where they touch (a deck board laid beside one nailed already: the nailed board's member, nearest the touch on the stringer under it, was taken at first, and the two boards were to be pegged side by side).
5. **A smooth nail reaches 8·d** into the second part (was 6·d), or is refused, before any blow, in the player's words ("too short: a 100 mm nail does not come through the 151 mm of this part. Nail from the other side"). The hand reaches for the shortest nail that grips fully (12·d), else the one reaching deepest (the shortest that held at all reached 8·d into a stringer through a deck board and held nothing against pulling).

**Validation** (`world/building_crossing_tests.rs`, `structure/nails_tests.rs`):

| Test | Result |
|---|---|
| J aimed at a stringer's side under a deck board (no fastener named) | down through the board: a 100 mm nail, 50 mm into the stringer, 706 N of withdrawal (20·10⁻⁶·420²·4·50) |
| A board nailed to one stringer, then J at its crossing with the next | nailed there too: a joint at each crossing |
| A second nail 4 cm along the stringer at that crossing | one joint still; twice the withdrawal (within 1 %: the crossing as it lies then), turning over ten times stiffer |
| A stringer on edge across a board, J at its top with the 100 mm nail | refused in words, nothing made one |
| A joint refastened with the law of two, loaded | moves as a joint made with that law, to 10⁻¹² m; turns by T/k (0.0100 rad, then 0.0025) |

**Limits:** a joint's nails are known by their count and spread only, so a third nail driven where the second was is not refused for its spacing (only the first's place is known). A joint of nails of two sizes is refused another. The joint is at the crossing's middle: nails off it stiffen its turning, they do not shift it.

## G2.11: a fastener pulled yields and draws out (2026-11-15, stream A6)

**Why.** At the bridge site a builder's held post struck the built footbridge, and in one server tick sixteen or more deck nails let go, pulled with 583–1,616 N against a withdrawal of 706 N (`client::bridge_bench`, ADR-0043's gate: a client's work 514 against 52). A nail's withdrawal was checked only after the step and let go at once (`Fastened::withdrawn`): a strike carried many nails to up to 2.3 times their capacity in one step, before any of them gave, and each took only its elastic energy (about 0.03 J) with it. The joints' damping had hidden this until wood's damping became its own (ADR-0005, G2.11: 120 % of critical at 20 Hz before).

**Prior work** (for what is decided here; the laws' sources are G2.2's above):

| Source | What it says | For Creëer |
|---|---|---|
| EN 1995-1-1 §8.3.2 | Smooth nails: F_ax = f_ax·d·t_pen with f_ax = 20·10⁻⁶·ρ_k², from 8·d (nothing) to 12·d (all); head pull-through 70·10⁻⁶·ρ_k²·d_h²; two thirds for timber nailed near fibre saturation that dries under load | The capacity (G2.2, `law.rs`), unchanged |
| EN 1995-1-1 §8.3.3 (eq. 8.27, 8.28) | Pull and slip together: F_ax/R_ax + F_la/R_la ≤ 1 for smooth nails, squared terms for others | A capacity, so it lessens what the fastener holds in pull while it slips across, rather than breaking it |
| *Wood Handbook* (FPL-GTR-282, 2021), ch. 8 (Rammer) | Withdrawal of bright smooth nails from side grain p = 54.12·G^2.5·D·L (N, mm; a mean); the maximum load "occurs at relatively small values of displacement" (its Fig. 8-2); green wood pulled at once holds as seasoned | The peak within a small slip: here the joint's elastic rise, a tenth of a millimetre at the bearing's stiffness. EN's value is used (about 0.6 of the handbook's mean for C24) |
| Zhang et al. (2024), "Experimental investigation on withdrawal resistance performance of nails in southern pine", *Eng. Struct.* (doi 10.1016/j.engstruct.2024.117755) | Smooth-shank nails' load–slip in three stages: a linear rise, a plunge of 70–90 % of the load after the peak, then failure; they fail by the shank sliding in the wood (from its abstract: the full text could not be read here) | The falling branch: past the peak a fastener holds a fifth of it (`SLIDING`) |
| Skulteti et al. (1997), FPL; *Wood Handbook* ch. 8 | Smooth nails hold by friction on the shank, greatest just after driving; ring-shank nails about twice | Friction: what it holds falls with what is still in the wood |
| Gečys, Bader, Olsson & Kajėnas (2019), *Constr. Build. Mater.* 228:116702 | Laterally loaded nails and screws: the withdrawal capacity (rope effect) does not change the initial slip modulus but shapes the slip curve at large slips, up to 15 mm | What pulling does to a slipping nail is §8.3.3's interaction (kept); the rope effect is G2.2's |
| Members' plasticity (ADR-0005, `plastic.rs`) | Capacities from the start of the step, yielding within the step's minimisation, its work dissipated | The same machinery for the pull |

**Decision** (`structure/fastened.rs`, `plastic.rs`, `step_flows.rs`):
- **In tension a joint yields within the step at what its fasteners hold**, perfectly plastic within the step as members' hinges are, scaled for the series damper as they are (`Element::pulled`): it draws. What they hold is the withdrawal while undrawn, then their sliding friction, a fifth of it (`SLIDING`), falling with what is still in the wood to nothing when drawn by the joint's last slip (`Element::pull_hold`), lessened by the slip force by §8.3.3's interaction (`Element::pull_capacity`): a joint slipping at its peak holds no pull.
- **What it holds is the step's start's** (drawn as far as the last step left it), as members' capacities are: within a step the incremental potential stays convex. A falling branch inside the step makes it non-convex (the step's matrix indefinite); stepped, the fall lags by a step (Limits).
- **Out at a slip, not at a force**: drawn by its last slip, the joint lets go (`Element::drawn_free`). The check after the step at a force is gone.
- **Pressed back, a drawn fastener slides back in at the same hold** until the parts bear again; undrawn, the bearing flows as before.
- **Its work is plastic work** (`StepFlows::work`), booked with the members' (`ImplicitSolver::plastic_work`); a drawing joint counts as flowing.
- **A soil spring's tension is its skin friction**, its bearing both ways: not a withdrawal, it never pulls out (G2.4), bit for bit as before.
- **The step's matrix stays the elastic one** (ADR-0004): the yielding's tangent enters the solve through its quasi-Newton (L-BFGS) updates, as members' hinges and the joints' slip across do.
- **Nothing more is kept**: the drawn length is the joint's axial plastic offset, and its last slip is read back from its equivalent member: no save or protocol change.
- The stress overlay (`Structure::carried`) measures a joint's pull against what it holds drawn as it is, and how far it is drawn towards out.

**Measured and rejected:**

| Tried | Measured | Why rejected |
|---|---|---|
| The fall within the step (the hold falling with the draw inside the step's minimisation) | Not built: softening makes the incremental potential non-convex where the fall is steeper than the masses' β²-stiffness (a 1 kg node at 60 Hz: 14 kN/m against 35 kN/m for a nail's fall to nothing over its last slip; a plunge is a vertical fall) | Stepped instead (Limits); members' hardening is in the step because it keeps it convex |
| The energy audit on a 10 kg block drawing the nail at 0.5 m/s in 60 Hz steps | 2.29 J booked of the 1.25 J the block had: under Newmark's trapezoid a force that starts within a step (the nail yielding from rest) acts for the whole step in the incremental potential and for half of it in the velocity: the step's own error, a member's alike | The audit is taken where the pull is slow (Validation) |

**With it, at the bridge site** (`client::bridge_bench`, the builder holding the post beside the built footbridge; ADR-0043's gate, ceilings 52 and 52 lossless, 53 and 49 over the slow link): her client's most Newton iterations in a tick and its 99th percentile, 514 and 132 → 47 and 47 lossless, 48 and 44 over the slow link (what the gate was set from before the wood was fixed): the deck's nails no longer let go under the held post.

**Validation** (`structure/withdrawal_tests.rs`; `docs/validation/g2p-validation.md`), a 4 × 100 mm nail through 50 mm of C24 into 50 mm more (withdrawal 705.6 N, last slip 20 mm):

| Test | Before | After |
|---|---|---|
| Pulled at 2 mm/s by a stiff rod: its peak | let go at once at 706 N, drawn 0 | 705.4 N (1 %) |
| Its pull drawn 5, 10, 15 mm against 0.2·R·(1 − w/20 mm) | — | 105.9, 70.7, 35.4 N against 105.6, 70.5, 35.1 (2 % of R) |
| Drawn when it lets go | 0 | 20.03 mm (1 %) |
| Plastic work booked, against the work done less what it holds and the jolt past its peak; against its curve's area | 0 | 1.419 J against 1.428 and 1.411 J (1 %) |
| A board nailed at five crossings, its end pulled up by 1 kN for 50 ms | all five let go, one a tick: torn off | three let go (ticks 2, 3, 3); the two farthest hold |

Every other physics test as before (235 with these, the solver's golden hashes among them; `fastened_tests.rs`' pulled, pressed and interacting joints let go and hold as before), and `creeer_building`'s.

**Limits** (also in `docs/future-improvements.md`):
- **The fall lags a step.** Within a step a fastener draws at what it held at the step's start: one struck at v draws up to v·h at its peak before it slides (at 2 m/s, 33 mm in a 60 Hz step; 1 mm in an impact's 0.5 ms substep), and takes that much more work.
- **Out at the joint's last slip** (the lateral backbone's, `failure_slip` in `data/fasteners.ron`: 20 mm for a 100 mm nail), not at its pointside penetration (50 mm through a 50 mm board): a joint does not keep its fasteners' penetration (keeping it changes the save format). A nail drawn out takes 40 % of the work a whole penetration's friction would.
- **A fifth after the peak for every fastener** (smooth nails' measured plunge): pegs hold by friction alike; a lashing's cord would snap, not slide.
- **A drawn fastener pushed back in regains its peak** once wholly back (the drawn length is its offset, not the most it ever drew).
