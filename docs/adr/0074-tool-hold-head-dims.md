# ADR-0074: Tool recipes state their joint hold and head block; the code invents neither

- **Status:** Accepted (material-data T09, audit-special-cases row 40).
- **Context:** `Recipe::item` in `crates/creeer_sim/src/tools.rs` used to give every
  spawned tool the same joint (`hold: 50_000.0, // forged eye / steel frame`) and
  the same invented head proportions (blunt: a 2.56-aspect block on a `2 x tip`
  thickness; every other head: `1.6 : 1 : 0.625` of the cube root of its volume),
  because a `data/tools.ron` recipe stated mass and head mass but no head size and
  no hold. LAWS 2 ("materials are complete data, and code holds no material
  constants") and the row-40 audit both name that a breach: a lashed stone head, a
  forged steel eye on hickory and a saw's steel frame do not share one joint
  strength, and a pick's head is not a saw blade's block scaled up.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| LAWS 2 | Behaviour comes only from material/pack data; a missing property is a gap in the data, never a constant in the code; checked by the made-up-material test and `creeer_tools validate` | **Taken.** `hold_n` and `head_dims` are required recipe fields (no `#[serde(default)]`): a pack that omits them fails to load, loudly, and a pack stating them changes spawn behaviour with no code change |
| ADR-0027 decision 3 / W3-4 | Catalogue tools are spawn recipes in `data/tools.ron`; their measured numbers stay as the validation datum while the spawned item swings by its pieces | **Taken unchanged.** `mass`/`head`/`carry`/`gyration` remain the datum; the pieces now also carry the datum's head size, checked the same way (below) |
| ADR-0046 addendum (hand-work tools) | New tool rows are data (`Recipe` rows -> `Item::Made` pieces), never new code paths | **Taken.** This changes only what a row states; the one `Recipe::item` path sizes blunt, edged, toothed and bored heads alike |
| `making::binding_share` + `world::binding_bears` (G1.6d) | A blow's force on a made tool's head reaches its binding scaled by the share of mass behind the head; the binding gives only when that exceeds the assembly's `hold` | **Taken as the test pattern.** The retention test below drives two recipes through exactly that comparison |
| `Assembly.hold` (N) | The runtime joint strength a recipe's `hold_n` now feeds, unchanged | **Unchanged.** No save or protocol change: `hold` already round-trips in the item codec; recipe fields are pack data read at startup (g3 save 29 / protocol 53 stand) |

## Decision

1. **Two required fields per recipe** (`crates/creeer_sim/src/tools.rs`, `Recipe`):
   - `hold_n: f64` (N) — the shear capacity of the joint between haft and head
     (eye or frame against head material), stated per tool. It becomes the spawned
     assembly's `hold`.
   - `head_dims: (f64, f64, f64)` (m) — the head block's length, width and
     thickness. `Recipe::item` spawns exactly this block on both the blunt and the
     edged/toothed/bored paths; the 2.56, 1.6 and 0.625 aspects and the
     `50_000.0` literal are deleted from the code.
2. **Shipped values keep today's behaviour.** Every shipped row carries
   `hold_n: 50_000.0` — the former code constant, moved into the pack verbatim —
   and the head block the code used to build for that row, transcribed at full
   precision (derivation below) so spawned masses are unchanged to below 1e-6 kg
   (measured: the existing exact-mass assertions, 1e-9 kg, still pass untouched).
   No per-tool hold numbers are invented: the repository holds no measured
   eye-shear dataset per tool/head combination, and sixteen made-up numbers would
   be magic thresholds (LAWS 8). Differentiating them is recorded as deferred
   measured work in `docs/future-improvements.md`.
3. **Validation datum.** `problems()` now also refuses a recipe whose
   `hold_n` is not positive and finite, whose any head side is not positive and
   finite (`Recipe::item` refuses the same), and — where densities are given —
   whose implied head mass (head material density x `head_dims` volume) differs
   from the row's stated `head` mass by more than
   `HEAD_MASS_TOLERANCE = 0.05` (5 %, a dimensionless share). 5 % is the same
   order as the 5 % gyration band the catalogue-swing test already accepts
   between a built item and its datum, and it admits a rectangular block standing
   for a real head with its eye hole, taper and teeth taken out; the shipped rows
   sit at zero (see the table). A row off by more than twice the tolerance (the
   pinned test uses 1.2x on every side, 72.8 % on mass) is rejected.
4. **No per-tick cost.** Both fields are read once, at spawn (`Recipe::item`);
   nothing in the tick path changes. The 5 ms worst-server-tick budget is
   unaffected by construction.

## Derivation of the shipped `head_dims`

Today's code, with `vol = head / rho` (`rho`: `steel_hardened` 7850 kg/m^3,
`oak_green` 1000 kg/m^3, from `data/materials/engineering.ron`):

- blunt (no edge/teeth/auger): `thin = 2 x tip`, `long = sqrt(vol / thin x 2.56)`,
  block `(long, long / 2.56, thin)`;
- edged/toothed/bored: `side = vol^(1/3)`, block `(1.6 x side, side, 0.625 x side)`.

Each row's block is transcribed from that formula (the blunt rows' thin side is
therefore still twice the row's `tip`, by the data now, not by the function),
evaluated with the engine's own `det::cbrt`/`sqrt` so each shipped block is
bit-for-bit the block the old code built — a 1–2 ulp difference from another
cube-root evaluation was measured to flip a marginal server cleavage test, and
parity here means identical, not merely close.
`data/models/models.ron` bounds are the sanity source, at whole-tool scale: every
derived head block fits inside its row model's bound extents (largest head side
0.474 m, the shovel's, against model extents of 0.802–1.485 m along the haft), and
the axe's 36.8 mm block thickness sits at its model's eye thickness (x extent
36 mm). The model bounds are not themselves the head dims — they bound the whole
modelled tool, haft included — so they corroborate scale, they do not supply
numbers.

| tool (model) | head (kg) | path | head_dims (m) |
|---|---|---|---|
| pickaxe (pickaxe) | 2.27 steel | blunt | 0.3512549536488347, 0.13720896626907605, 0.006 |
| shovel (shovel) | 1.38 steel | blunt | 0.47436179049355853, 0.1852975744115463, 0.002 |
| axe (axe) | 1.6 steel | edged | 0.09416078951283996, 0.05885049344552497, 0.0367815584034531 |
| bow_saw (bow_saw) | 0.116 steel | toothed | 0.03926293491884183, 0.02453933432427614, 0.015337083952672588 |
| broad_axe (axe) | 1.9 steel | edged | 0.09971212323263706, 0.062320077020398164, 0.038950048137748855 |
| maul (pickaxe) | 2.6 oak | blunt | 0.33306655991458123, 0.1301041249666333, 0.06 |
| froe (axe) | 0.85 steel | edged | 0.07626110123085035, 0.04766318826928147, 0.029789492668300915 |
| scaling_wedge (pickaxe) | 1.15 steel | edged | 0.08434565409929046, 0.05271603381205653, 0.03294752113253533 |
| glut (axe) | 0.6 oak | edged | 0.13494922644827986, 0.08434326653017492, 0.052714541581359325 |
| bark_spud (shovel) | 0.4 steel | blunt | 0.05710644881985997, 0.0223072065702578, 0.04 |
| drawknife (axe) | 0.75 steel | edged | 0.07314486649014387, 0.04571554155633992, 0.028572213472712448 |
| spokeshave (bow_saw) | 0.34 steel | edged | 0.05618965981109117, 0.03511853738193198, 0.021949085863707488 |
| adze (axe) | 1.25 steel | edged | 0.08672282862553743, 0.05420176789096089, 0.03387610493185056 |
| frame_saw (bow_saw) | 0.4 steel | toothed | 0.059317580390973734, 0.037073487744358584, 0.023170929840224116 |
| pit_saw (bow_saw) | 1.7 steel | toothed | 0.09608296672891217, 0.060051854205570104, 0.03753240887848132 |
| crosscut_saw (bow_saw) | 1.6 steel | toothed | 0.09416078951283996, 0.05885049344552497, 0.0367815584034531 |
| brace (pickaxe) | 0.7 steel | bored | 0.07148190375444884, 0.04467618984653052, 0.027922618654081573 |
| auger_10 (pickaxe) | 0.3 steel | bored | 0.05389359842270715, 0.033683499014191966, 0.021052186883869978 |
| auger_16 (pickaxe) | 0.38 steel | bored | 0.058312003409419604, 0.03644500213088725, 0.02277812633180453 |
| auger_25 (pickaxe) | 0.5 steel | bored | 0.06389792646153442, 0.03993620403845901, 0.024960127524036882 |
| spoon_20 (pickaxe) | 0.34 steel | bored | 0.05618965981109117, 0.03511853738193198, 0.021949085863707488 |

Model bounds cited (`data/models/models.ron`, extents hi-lo per axis, m):
`axe` (0.036, 0.802, 0.176); `pickaxe` (0.068, 0.915, 0.486);
`shovel` (0.220, 1.485, 0.116); `bow_saw` (0.032, 0.290, 0.638).

## Evidence

- **Red first.** The new tests were committed failing (`tools_tests.rs`:
  unknown fields `hold_n`/`head_dims`, 24 compile errors, exit 101) before any
  implementation.
- **Retention.** `recipes_differing_only_in_hold_retain_differently_under_load`:
  two axe recipes differing only in `hold_n` (1 N vs the shipped 50_000 N) build
  items of identical mass, balance and reach; a 20 kN blow puts 1346 N on the
  binding (`binding_share` of the axe), so the weak joint gives and the shipped
  one retains.
- **Validator.** `a_recipe_whose_head_dims_disagree_with_its_head_mass_is_rejected`:
  all 21 shipped recipes pass `problems()` against their densities; an axe with
  every head side scaled 1.2x (implied mass 1.728x its stated head, more than
  twice the 5 % tolerance) is rejected naming `head_dims`; a zero side and a zero
  `hold_n` are rejected without densities.
- **Parity.** `shipped_tools_spawn_at_catalogue_masses_and_todays_hold` pins all
  21 catalogue masses (3.4, 2.2, 2.1, 0.743, 2.4, 3.4, 1.3, 1.4, 0.9, 0.85, 1.15,
  0.5, 1.9, 2.1, 2.9, 3.4, 1.2, 0.4, 0.5, 0.65, 0.45 kg) and the shipped 50_000 N:
  spawned masses match to < 1e-6 kg and every head block equals its row's
  `head_dims`. The pre-existing exact-mass (1e-9 kg) assertions in
  `tools_tests.rs` and the server's spawn-and-save test pass untouched.

## Measured and rejected

| Experiment | Result |
|---|---|
| Round the shipped `head_dims` to the nearest mm (the models' bound precision) | Rejected: it moves spawned masses by up to ~1 % (axe head 1.6 -> 1.611 kg, +0.68 %; bow saw 0.116 -> 0.115 kg, -1.03 %), breaking the exact-mass datum the shipped tools' tests and save round-trips rely on, for no measurement gain — these blocks are transcriptions of the old code blocks, not caliper readings. Pack authors stating measured dims get the 5 % validator band instead |
| Solve the haft radius to force the recipe total when rounded dims disagree | Rejected: it would silently move the error into the haft and make the head's stated mass a lie (LAWS 3/4 datum honesty); the head block is what it is, and `problems()` is where disagreement is refused |
| Invent differentiated per-tool `hold_n` values now (weaker for lashed/wooden heads, stronger for steel frames) | Rejected for lack of a measured source in the repo: no eye-shear or frame dataset per tool/head pair was found to cite, and unmeasured differentiation is exactly the magic-number practice row 40 removes. The field is in place; measured values are deferred (future-improvements) |
| Keep the block formulas in code and move only `hold_n` to data | Rejected: half the audit row — every head would still spawn as the same invented aspect regardless of kind |

## Limits

- All shipped rows still state the same `hold_n` (50_000 N). The field makes
  joints data; it does not yet measure them. Per-tool measured holds are deferred
  work (see `docs/future-improvements.md`, "Tool recipes, closer").
- `head_dims` is a block. A real saw head is a thin blade in a frame and a real
  adze head is curved; the block is the same abstraction the code always spawned,
  now stated by the row that owns it instead of invented in `Recipe::item`.
