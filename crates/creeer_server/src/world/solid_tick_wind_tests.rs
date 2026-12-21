//! GS-10 wind drag areas wired (ADR-0071 D3 wind clause): bonded compound
//! roots re-price under real wind loads — bond drag areas born with the bonds
//! (`felling.rs attach_branches`), the sky wind turned into the root frame,
//! wind-change dirty gating (`last_wind`) — so a pre-notched rooted compound
//! severs in the structural tick with no blow, and calm, sub-threshold and
//! zero-drag controls hold.

use super::tests::world;
use super::*;

/// The nearest standing spruce near spawn with a clear eastern lean (the
/// felling tests' picker), grown.
fn spruce(w: &ServerWorld) -> (creeer_sim::trees::Standing, creeer_sim::trees::Tree) {
    super::trees_tests::a_tree(w)
}

/// Notches `root`'s stem piece at height `z` with a wedge `depth`-fraction of
/// the surface radius deep on the side toward `toward` (tree frame), the one
/// staging the felling tests cut.
fn notch_toward(
    w: &mut ServerWorld,
    root: EntityId,
    t: &creeer_sim::trees::Standing,
    tree: &creeer_sim::trees::Tree,
    z: f64,
    toward: DVec3,
    depth: f64,
) {
    let forest = w.forest().expect("the packs have trees").clone();
    let species = &forest.species[usize::from(t.species)];
    let leaned =
        creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
    let toward_local = leaned.conjugate() * toward;
    let toward2 = creeer_math::glam::DVec2::new(toward_local.x, toward_local.y)
        .normalize_or(creeer_math::glam::DVec2::X);
    let az = creeer_math::det::atan2(toward2.y, toward2.x);
    let r = tree.radius(z);
    let sr = tree.surface_radius(z);
    let mut solid = w.solids.bodies[&root].clone();
    let from = DVec3::new(creeer_math::det::cos(az), creeer_math::det::sin(az), 0.0);
    let point = tree.centreline_at(z) + from * sr;
    solid.apply(creeer_sim::solid::SolidCut::Wedge {
        point,
        into: -from,
        edge: DVec3::Z.cross(from).normalize_or(DVec3::Y),
        depth: depth * sr,
        half_angle: std::f64::consts::FRAC_PI_4 * 0.5,
        half_width: (r * 1.5).max(0.20),
        surface: creeer_sim::solid::FaceSurface::CutWood,
    });
    w.replace_stem_piece(root, solid);
}

/// Whether tree `id` went over toward `dir` (world, horizontal): its falling
/// stem's base lies `dir`-ward of its stump's.
fn fell_toward(w: &ServerWorld, id: u64, dir: DVec3) -> bool {
    let Some(root) = w.rooted_of(id) else {
        return false;
    };
    let stump_base = w
        .index(root)
        .map_or(DVec3::ZERO, |i| w.world.bodies[i].structure.position[0]);
    let rooted = w.rooted_of(id).map_or(u32::MAX, |r| r.0);
    let Some(stem) = stem_entities(w, id)
        .into_iter()
        .find(|&e| e != rooted)
        .map(EntityId)
    else {
        return false;
    };
    let Some(i) = w.index(stem) else { return false };
    let stem_base = w.world.bodies[i].structure.position[0];
    (stem_base - stump_base).dot(dir) > 0.0
}

/// Entity ids of every stem solid tagged tree `id`.
fn stem_entities(w: &ServerWorld, id: u64) -> Vec<u32> {
    let mut out = Vec::new();
    for (e, &tid) in &w.solids.stems {
        if tid == id {
            out.push(e.0);
        }
    }
    out
}

#[test]
fn a_pre_notched_rooted_compound_severs_in_wind_without_a_blow_and_falls_downwind() {
    let mut w = world();
    let (t, tree) = spruce(&w);
    let (east, _north) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
    let root = w.ensure_rooted(t.id).expect("rooted");
    // A notch on the downwind side, deep enough that real wind overloads what
    // is left, shallow enough that calm air holds it.
    notch_toward(&mut w, root, &t, &tree, 0.7, east, 0.95);
    w.mark_compound_dirty(root);
    // Calm air: it still stands after settling ticks.
    for _ in 0..120 {
        w.step();
    }
    assert!(
        !w.trees.down.contains_key(&t.id),
        "calm air holds the notched tree"
    );
    assert_eq!(
        w.solids
            .stems
            .iter()
            .filter(|&(_, tid)| *tid == t.id)
            .count(),
        1,
        "calm air leaves one stem entity"
    );
    // Real wind against the crown: the structural tick severs it, no blow.
    w.set_wind(east * 20.0);
    let rooted_u = w.rooted_of(t.id).map_or(u32::MAX, |r| r.0);
    let mut severed = false;
    for _ in 0..600 {
        if let Some(i) = w.index(root) {
            w.world.bodies[i].sleep.asleep = false;
            w.world.bodies[i].wake();
        }
        w.step();
        let gone = stem_entities(&w, t.id).iter().any(|&e| e != rooted_u);
        if gone {
            severed = true;
            break;
        }
    }
    assert!(
        severed,
        "real wind severs the notched tree in the tick, no blow"
    );
    assert!(fell_toward(&w, t.id, east), "the tree fell downwind");
}

#[test]
fn sub_threshold_wind_holds_the_notched_tree_and_steady_wind_stays_quiet() {
    let mut w = world();
    let (t, tree) = spruce(&w);
    let (east, _north) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
    let root = w.ensure_rooted(t.id).expect("rooted");
    notch_toward(&mut w, root, &t, &tree, 0.7, east, 0.95);
    w.mark_compound_dirty(root);
    // A breeze below what overloads the notch: it holds, then settles asleep,
    // and steady wind re-marks nothing (the last_wind gate).
    w.set_wind(east * 5.0);
    let rooted_u = w.rooted_of(t.id).map_or(u32::MAX, |r| r.0);
    for _ in 0..600 {
        w.step();
        if stem_entities(&w, t.id).iter().any(|&e| e != rooted_u) {
            panic!("sub-threshold wind severed the notched tree");
        }
    }
    let asleep = w
        .index(root)
        .is_some_and(|i| w.world.bodies[i].sleep.asleep);
    assert!(asleep, "the compound settles asleep under steady breeze");
    for _ in 0..300 {
        w.step();
        assert!(
            stem_entities(&w, t.id).iter().all(|&e| e == rooted_u),
            "steady wind stays quiet"
        );
    }
    assert_eq!(
        w.solids
            .stems
            .iter()
            .filter(|&(_, tid)| *tid == t.id)
            .count(),
        1,
        "the notched tree still stands"
    );
}

#[test]
fn a_zero_drag_compound_is_unaffected_by_wind_change() {
    use super::compound_registry_tests::{Extra, flat_spot, stage_compound, stick, turn_z_to_east};
    let mut w = world();
    let (feet, east, _north, up) = flat_spot(&w);
    let turn = turn_z_to_east(east, up);
    let side_turn = creeer_math::glam::DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let origin = feet + up * 3.0;
    let (root, ids) = stage_compound(
        &mut w,
        stick(2.0, 0.15),
        origin,
        turn,
        vec![Extra {
            solid: stick(1.2, 0.07),
            pos: DVec3::new(0.0, 0.6, 0.35),
            turn: side_turn,
            anchor_root: DVec3::new(0.0, 0.1, 0.35),
            anchor_piece: DVec3::new(0.0, 0.0, -0.5),
            carried_kg: 0.0,
            base_radius: 0.07,
        }],
    );
    for b in w.solids.bonds.iter_mut() {
        assert_eq!(b.drag_area, 0.0, "the bare compound carries no drag");
    }
    let before = w.solids.bonds.len();
    w.set_wind(east * 20.0);
    for _ in 0..300 {
        if let Some(i) = w.index(root) {
            w.world.bodies[i].wake();
        }
        w.step();
        assert_eq!(
            w.solids.bonds.len(),
            before,
            "zero drag: wind severs nothing"
        );
    }
    assert!(
        w.solids
            .bonds
            .iter()
            .all(|b| b.stem == root || ids.contains(&b.branch))
    );
}

/// Distance between root body `id` in worlds `x`/`y` first node.
fn apart(x: &ServerWorld, id: EntityId, y: &ServerWorld, yid: EntityId) -> f64 {
    let p = x
        .index(id)
        .map_or(DVec3::ZERO, |i| x.world.bodies[i].structure.position[0]);
    let q = y
        .index(yid)
        .map_or(DVec3::ZERO, |i| y.world.bodies[i].structure.position[0]);
    (p - q).length()
}

#[test]
fn a_drag_compound_save_round_trip_keeps_drag_area_and_bit_identical_wind_outcomes() {
    use super::compound_registry_tests::{Extra, flat_spot, stage_compound, stick, turn_z_to_east};
    use creeer_sim::save::Save;
    let mut w = world();
    let (feet, east, _north, up) = flat_spot(&w);
    let turn = turn_z_to_east(east, up);
    let side_turn = creeer_math::glam::DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let origin = feet + up * 3.0;
    let (root, _ids) = stage_compound(
        &mut w,
        stick(2.0, 0.15),
        origin,
        turn,
        vec![Extra {
            solid: stick(1.2, 0.07),
            pos: DVec3::new(0.0, 0.6, 0.35),
            turn: side_turn,
            anchor_root: DVec3::new(0.0, 0.1, 0.35),
            anchor_piece: DVec3::new(0.0, 0.0, -0.5),
            carried_kg: 0.0,
            base_radius: 0.07,
        }],
    );
    for b in w.solids.bonds.iter_mut() {
        b.drag_area = 0.75;
        b.break_stress = 1.0e9;
    }
    for _ in 0..10 {
        w.step();
    }
    let bytes = w.to_save().to_bytes();
    let mut loaded = ServerWorld::from_save(
        creeer_data::Data::base(),
        Save::from_bytes(&bytes).expect("reads"),
        super::tests::terrain(),
    );
    let kept = loaded
        .solids
        .bonds
        .iter()
        .any(|b| (b.drag_area - 0.75).abs() < 1e-12);
    assert!(kept, "reload preserves the bond drag area");
    let root_l = loaded.solids.bonds.first().map_or(root, |b| b.stem);
    w.set_wind(east * 12.0);
    loaded.set_wind(east * 12.0);
    let mut worst: f64 = 0.0;
    for _ in 0..200 {
        if let Some(i) = w.index(root) {
            w.world.bodies[i].wake();
        }
        if let Some(i) = loaded.index(root_l) {
            loaded.world.bodies[i].wake();
        }
        w.step();
        loaded.step();
        assert_eq!(w.solids.bonds.len(), loaded.solids.bonds.len());
        let gap = apart(&w, root, &loaded, root_l);
        worst = worst.max(gap);
        assert!(
            worst < 1e-3,
            "wind tick outcomes alike after reload: {worst} m"
        );
    }
    assert!(
        worst < 1e-3,
        "wind tick outcomes alike after reload: {worst} m"
    );
}
