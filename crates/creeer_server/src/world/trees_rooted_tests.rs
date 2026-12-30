//! GS-9 rooted materialisation (ADR-0071 D4): the tree you walk into is the
//! rooted compound (stem piece at the leaned pose, branch pieces bonded,
//! clamped foot) — measured against the rendered centreline (audit row 13),
//! payload-bounded, paced inside the tick budget, and reversible for an
//! untouched tree.

use super::tests::world;
use super::trees_tests::{axehand, stand, wait};
use super::*;
use creeer_sim::trees::Standing;

/// A standing tree near the spawn whose leaned trunk stands farthest from its
/// raw-turn trunk at walking height (lean + bow: the row-13 displacement a
/// character can tell apart).
fn a_leaned_tree(w: &ServerWorld) -> (Standing, creeer_sim::trees::Tree) {
    let forest = Arc::clone(w.forest().expect("the packs have trees"));
    let spawn = w.spawn();
    let mut best: Option<(f64, Standing, creeer_sim::trees::Tree)> = None;
    for cell in forest.cells_near(spawn, 60.0) {
        for t in forest.in_cell(&w.terrain, cell) {
            let grown = forest.grow(&t);
            let species = &forest.species[usize::from(t.species)];
            let leaned = creeer_sim::trees::spine::leaned_stem_turn(
                t.turn,
                t.seed,
                species.form.trunk_curve,
            );
            let disp =
                (leaned * grown.centreline_at(1.0) - t.turn * grown.centreline_at(1.0)).length();
            if best.as_ref().is_none_or(|(d, _, _)| disp > *d) {
                best = Some((disp, t, grown));
            }
        }
    }
    let (disp, t, grown) = best.expect("a leaned tree");
    assert!(disp > 0.03, "a tree leaned enough to tell: {disp:.3} m");
    (t, grown)
}

#[test]
fn a_character_walks_into_a_rooted_stem_and_stops() {
    let (mut w, ada, t, tree) = {
        let mut w = world();
        let ada = w.avatar_of("ada");
        super::tools_items_tests::steel_axe(&mut w, ada);
        let (t, tree) = a_leaned_tree(&w);
        (w, ada, t, tree)
    };
    let forest = Arc::clone(w.forest().expect("the packs have trees"));
    let species = &forest.species[usize::from(t.species)];
    let leaned =
        creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
    let (_, east, _) = {
        let up = t.base.normalize();
        let (e, n) = creeer_terrain::geology::deposits::tangent_frame(up);
        ((), e, n)
    };
    stand(&mut w, ada, &t, east, 3.0);
    let root = w.rooted_of(t.id).expect("the tree materialised rooted");
    assert!(w.is_rooted_root(root));
    // Full-height birth (GS-1): stem piece spans the stem, every primary
    // branch a bonded piece.
    let stem = w.solids.bodies[&root].clone();
    let (lo, hi) = stem.bounds().expect("stem bounds");
    assert!(lo.z.abs() < 0.05, "stem foot at the ground: {}", lo.z);
    assert!(
        (hi.z - tree.height).abs() < 0.1,
        "stem top {} vs height {}",
        hi.z,
        tree.height
    );
    let pieces = super::solids::compound_pieces(&w.solids, root);
    let branches = tree.branches_between(0.0, tree.height);
    assert_eq!(
        pieces.len() - 1,
        branches.len(),
        "every primary branch born a piece"
    );
    assert_eq!(
        w.solids.bonds.iter().filter(|b| b.stem == root).count(),
        branches.len(),
        "every branch bonded at its node"
    );
    // No solid mesh is emitted for the rooted stem (GS-9 client guard).
    assert!(w.solid_drawn(root).is_none(), "rooted stem draws no mesh");
    assert!(
        !matches!(
            w.drawn(w.index(root).unwrap()),
            super::looks::Drawn::Solid { .. }
        ),
        "rooted stem is no drawn solid"
    );
    let pose_before = w.piece_world_pose(root).expect("root pose");
    let walk = AvatarInput {
        walk: -east * 1.5,
        ..AvatarInput::default()
    };
    let mut min_gap = f64::INFINITY;
    let mut gap_180 = f64::INFINITY;
    for tick in 0..240 {
        w.steer(ada, &walk);
        w.step();
        let at = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        // Against the rendered (leaned) centreline at the character's height.
        let local = leaned.conjugate() * (at - t.base);
        let z = local.z.clamp(0.0, tree.height);
        let axis_pt = t.base + leaned * tree.centreline_at(z);
        let across = (at - axis_pt).reject_from(axis_pt.normalize()).length();
        let gap = across - tree.surface_radius(z);
        min_gap = min_gap.min(gap);
        assert!(
            gap >= -tree.surface_radius(z),
            "tick {tick}: penetration {:.3} m exceeds the surface radius",
            -gap
        );
        if tick == 180 {
            gap_180 = gap;
        }
    }
    // She may slide a little around the round stem while steering into it
    // (contact physics), but she does not advance into it: the gap at the
    // end is no smaller than a minute of walking earlier.
    let local =
        leaned.conjugate() * (w.world.bodies[w.index(ada).unwrap()].structure.position[0] - t.base);
    let z_end = local.z.clamp(0.0, tree.height);
    let axis_end = t.base + leaned * tree.centreline_at(z_end);
    let gap_end = (w.world.bodies[w.index(ada).unwrap()].structure.position[0] - axis_end)
        .reject_from(axis_end.normalize())
        .length()
        - tree.surface_radius(z_end);
    println!("walk gap at 180 {gap_180:.3} m, at 240 {gap_end:.3} m, min {min_gap:.3} m");
    let at = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let off = at - t.base;
    assert!(off.dot(east) > 0.0, "stopped on her own side of the stem");
    assert!(
        gap_end >= gap_180 - 0.05,
        "still advancing into the stem: gap {gap_180:.3} -> {gap_end:.3} m over the last minute"
    );
    let pose_after = w.piece_world_pose(root).expect("root pose");
    // The clamped pose holds to joint-solver noise (~10 µm measured).
    assert!(
        (pose_after.0 - pose_before.0).length() < 1e-4,
        "the clamped stem moved {} m",
        (pose_after.0 - pose_before.0).length()
    );
    println!("walk min gap {min_gap:.3} m (surface-radius penetration bound)");
}

#[test]
fn materialisation_payload_is_bounded() {
    let (mut w, ada, t, _tree, _east) = axehand();
    wait(&mut w, ada, 1);
    let root = w.ensure_rooted(t.id).expect("materialises");
    let bytes = w.rooted_spec_bytes(root);
    let pieces = super::solids::compound_pieces(&w.solids, root).len();
    println!(
        "payload {bytes} spec bytes over {pieces} pieces for tree {}",
        t.id
    );
    assert!(bytes > 0);
    // Bound: one tree's specs are its stem cells plus one cell set per primary
    // branch. Measured on the shipped pack (2026-12-16): 1,171,095 bytes for
    // this 156-piece spruce — cell specs are f64-heavy, far above the tens of
    // KB the design stage estimated (recorded in the ADR addendum). Pinned
    // here under 2 MiB so a payload regression fails loudly, not silently.
    assert!(
        bytes < 2 * 1024 * 1024,
        "materialisation payload {bytes} bytes exceeds the bounded payload"
    );
}

#[test]
fn dematerialise_rematerialise_spec_hash_equal_for_an_untouched_tree() {
    let (mut w, ada, t, _tree, _east) = axehand();
    wait(&mut w, ada, 1);
    let root1 = w.ensure_rooted(t.id).expect("materialises");
    let hash1 = w.rooted_spec_hash(root1);
    let bytes1 = w.rooted_spec_bytes(root1);
    assert!(w.dematerialise_tree(t.id), "untouched tree dematerialises");
    assert!(w.rooted_of(t.id).is_none());
    assert!(w.index(root1).is_none(), "its body left the world");
    let root2 = w.ensure_rooted(t.id).expect("re-materialises");
    assert_eq!(w.rooted_spec_hash(root2), hash1, "same matter regrown");
    assert_eq!(w.rooted_spec_bytes(root2), bytes1);
    // Touched by staging blows, it no longer dematerialises.
    assert!(w.notch_tree(t.id, 0.7, 0.0));
    assert!(
        !w.dematerialise_tree(t.id),
        "a notched stem is played matter, never recipe again"
    );
}

/// Moves avatar `ada` to `feet` without the test hook's materialise-now
/// (the tick-budget stand below must pace its own materialisation).
fn put_raw(w: &mut ServerWorld, ada: EntityId, feet: DVec3) {
    let i = w.index(ada).unwrap();
    let up = feet.normalize();
    let body = &mut w.world.bodies[i];
    body.structure.position[0] =
        feet + up * (character::body(feet, up, DT).structure.position[0] - feet).length();
    body.structure.orientation[0] = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Y, up);
    body.structure.velocity[0] = DVec3::ZERO;
    body.structure.angular_velocity[0] = DVec3::ZERO;
    body.solver.reset_history(&body.structure);
    body.wake();
}

#[test]
fn materialisation_tick_budget_200_tree_stand() {
    let mut w = world();
    let ada = w.avatar_of("ada");
    let forest = Arc::clone(w.forest().expect("the packs have trees"));
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(w.spawn().normalize());
    let centre = w.ground_under(w.spawn() + east * 45.0);
    // The stand: every tree the packs grow in a wide ring about the centre.
    let stand_trees: Vec<Standing> = forest
        .cells_near(centre, 80.0)
        .into_iter()
        .flat_map(|c| forest.in_cell(&w.terrain, c))
        .filter(|t| (t.base - centre).length() <= 80.0)
        .collect();
    assert!(
        stand_trees.len() >= 200,
        "a 200-tree stand: {} trees grown",
        stand_trees.len()
    );
    let feet = w.ground_under(centre);
    put_raw(&mut w, ada, feet);
    // Setup (untimed): cells about her made, so the timed ticks below carry
    // only paced materialisation work (one scan job a tick, as `step` paces
    // it inside `trees_after_step` every `MATERIALISE_EVERY` ticks — here
    // the scan runs per sampled tick to cover both scan kinds in few
    // samples, like the grooved-blank budget test's sampled strokes).
    w.update_rooted_trees(0);
    w.make_cells(usize::MAX);
    w.update_rooted_trees(0);
    let mut worst_ms = 0.0f64;
    let mut worst_tick = 0usize;
    for tick in 0..30 {
        w.steer(ada, &AvatarInput::default());
        let started = std::time::Instant::now();
        w.update_rooted_trees(super::trees_rooted::MATERIALISE_PER_SCAN);
        w.step();
        let ms = started.elapsed().as_secs_f64() * 1e3;
        if ms > worst_ms {
            worst_ms = ms;
            worst_tick = tick;
        }
    }
    let made = w.trees.rooted.len();
    println!(
        "stand: {} trees grown, {made} rooted after 30 paced scans, worst tick {worst_ms:.3} ms (tick {worst_tick})",
        stand_trees.len()
    );
    assert!(made >= 2, "materialisation progressed paced: {made} rooted");
    assert!(
        worst_ms <= 5.0,
        "worst materialisation tick {worst_ms:.3} ms exceeds the 5 ms budget (LAWS 11)"
    );
}

#[test]
fn rooted_stand_specs_bit_for_bit_since_the_base_branch() {
    // The trees a paced rooting of the 200-tree stand comes out with are the
    // base branch's bit for bit: every rooted piece's encoded spec bytes and
    // every root bond counted, hashed in id order, pinned from the untouched
    // base (LAWS 10: same input, same simulation bit for bit).
    let mut w = world();
    let ada = w.avatar_of("ada");
    let forest = Arc::clone(w.forest().expect("the packs have trees"));
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(w.spawn().normalize());
    let centre = w.ground_under(w.spawn() + east * 45.0);
    let feet = w.ground_under(centre);
    put_raw(&mut w, ada, feet);
    w.update_rooted_trees(0);
    w.make_cells(usize::MAX);
    w.update_rooted_trees(0);
    for _ in 0..40 {
        w.steer(ada, &AvatarInput::default());
        w.update_rooted_trees(super::trees_rooted::MATERIALISE_PER_SCAN);
        w.step();
    }
    let mut h: u64 = 1469598103934665603;
    let mut trees: Vec<u64> = w.trees.rooted.keys().copied().collect();
    trees.sort();
    for t in trees {
        let root = w.trees.rooted[&t];
        let pcs = super::solids::compound_pieces(&w.solids, root);
        let mut ids: Vec<EntityId> = pcs.iter().map(|(pid, _, _)| *pid).collect();
        ids.sort();
        for pid in ids {
            let bytes = super::solids::encode_solid(&w.solids.bodies[&pid]);
            for &b in &bytes {
                h ^= b as u64;
                h = h.wrapping_mul(1099511628211);
            }
        }
        let bonds = w.solids.bonds.iter().filter(|b| b.stem == root).count();
        h ^= bonds as u64;
        h = h.wrapping_mul(1099511628211);
    }
    assert_eq!(h, 6472875920533304795, "rooted stand specs drifted from base");
}
