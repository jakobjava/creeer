//! GS-6 staged-compound commit proofs (see compound_registry_tests for the
//! staging helpers): splitting a worked piece by its bonds, and a blow
//! aimed at the root resolving onto the piece under the aim point.

use super::compound_registry_tests::{
    Extra, flat_spot, laid_kg, stage_compound, stick, turn_z_to_east, two_piece,
};
use super::solids::PIECE_HULLS;
use super::tests::world;
use super::trees_tests::wait;
use super::*;
use creeer_math::glam::DQuat;
use creeer_net::message::Target;
use creeer_sim::solid::{FaceSurface, SolidBody, SolidCut};

#[test]
fn a_severed_piece_becomes_its_own_compound_and_lays_its_carried_load() {
    let mut w = world();
    let carried = 3.0;
    let (root, ids, _feet) = two_piece(&mut w, carried, 1.0);
    let branch = ids[1];
    let mut worked = w.solids.bodies[&branch].clone();
    let applied = worked.apply(SolidCut::Plane {
        point: DVec3::new(0.0, 0.0, 0.1),
        normal: DVec3::Z,
        kerf: 0.0,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    assert!(applied.changed, "the plane parts the piece");
    let law = w
        .items
        .densities
        .as_ref()
        .and_then(|d| d.law_for_solid(&worked));
    let frag_masses: Vec<f64> = worked
        .components_with_law(law.as_ref())
        .iter()
        .map(SolidBody::mass)
        .collect();
    assert_eq!(
        frag_masses.len(),
        2,
        "two fragments: stub and severed piece"
    );
    let bodies_before: std::collections::BTreeSet<EntityId> =
        w.solids.bodies.keys().copied().collect();
    let laid_before = laid_kg(&w);
    assert_eq!(
        w.commit_solid(branch, worked, None),
        2,
        "stub rebuilt, piece freed"
    );
    // The severed piece stands as its own single-solid compound under a
    // fresh id, with the smaller-or-larger fragment's exact wood mass.
    let fresh: Vec<EntityId> = w
        .solids
        .bodies
        .keys()
        .copied()
        .filter(|id| !bodies_before.contains(id))
        .collect();
    assert_eq!(fresh.len(), 1, "one piece freed");
    let freed = fresh[0];
    assert_eq!(w.compound_root_of(freed), freed, "its own compound root");
    assert!(
        !w.solids
            .bonds
            .iter()
            .any(|b| b.branch == freed || b.stem == freed),
        "no bond rides the freed piece"
    );
    let stub_mass = w.solids.bodies[&branch].mass();
    let freed_mass = w.solids.bodies[&freed].mass();
    let mut got = [stub_mass, freed_mass];
    let mut want = [frag_masses[0], frag_masses[1]];
    got.sort_by(f64::total_cmp);
    want.sort_by(f64::total_cmp);
    for (g, e) in got.iter().zip(want.iter()) {
        assert!(
            (g - e).abs() <= 1e-9 * e.max(1.0),
            "fragment mass {g} vs weighed {e}"
        );
    }
    // Its hulls stay at the per-piece cap a severed piece was born under.
    let fidx = w.index(freed).expect("the freed piece has a body");
    assert!(
        w.world.bodies[fidx].shapes.len() <= PIECE_HULLS,
        "freed piece carries {} hulls, cap {PIECE_HULLS}",
        w.world.bodies[fidx].shapes.len()
    );
    // Carried load: the freed piece's wood-mass share is laid loose, the
    // stub keeps the rest — together exactly the bond's carried kg.
    let total_wood: f64 = frag_masses.iter().sum();
    let share = carried * freed_mass / total_wood;
    let laid = laid_kg(&w) - laid_before;
    assert!(
        (laid - share).abs() <= 1e-9 * carried.max(1.0),
        "laid carried load {laid} kg vs wood-mass share {share} kg"
    );
    let remaining = w
        .solids
        .bonds
        .iter()
        .find(|b| b.branch == branch)
        .unwrap()
        .foliage_kg;
    assert!(
        (remaining + laid - carried).abs() <= 1e-9 * carried,
        "stub keeps {remaining} kg, laid {laid} kg, bond carried {carried} kg"
    );
    assert!(
        w.compound_cache_fresh(root),
        "the stub compound's cache is fresh"
    );
}

/// Working the root piece through (a plane across it) splits the compound
/// by its bonds: each branch follows the fragment holding its anchor and
/// each fragment stands as its own compound root, wood and carried loads
/// conserved.
#[test]
fn a_root_split_sends_each_piece_with_the_fragment_holding_its_node() {
    let mut w = world();
    let (feet, east, _north, up) = flat_spot(&w);
    let turn = turn_z_to_east(east, up);
    let side_turn = DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let side = |z: f64, len: f64, carried_kg: f64| Extra {
        solid: stick(len, 0.07),
        pos: DVec3::new(0.0, 0.55, z),
        turn: side_turn,
        anchor_root: DVec3::new(0.0, 0.08, z),
        anchor_piece: DVec3::new(0.0, 0.0, -(len / 2.0 - 0.08)),
        carried_kg,
        base_radius: 0.07,
    };
    let (root, ids) = stage_compound(
        &mut w,
        stick(2.4, 0.15),
        feet + up * 1.2,
        turn,
        vec![side(-0.7, 1.0, 1.25), side(0.7, 1.4, 2.75)],
    );
    let (branch_a, branch_b) = (ids[1], ids[2]);
    let wood_before: f64 = ids.iter().map(|id| w.solids.bodies[id].mass()).sum();
    let mut worked = w.solids.bodies[&root].clone();
    let applied = worked.apply(SolidCut::Plane {
        point: DVec3::ZERO,
        normal: DVec3::Z,
        kerf: 0.0,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    assert!(applied.changed, "the plane parts the root piece");
    // A plane sever still takes its kerf slab (2 µm at the section — the
    // fall lays it as chips at the stump): the ledger closes on it, not
    // on nothing. Proved from the section: slab volume = kerf × disc area.
    let kerf_kg = applied.removed_volume * worked.density;
    assert!(kerf_kg > 0.0, "the sever plane takes its kerf slab");
    let built = w.commit_solid(root, worked, None);
    assert!(built >= 2, "two fragment compounds stand, built {built}");
    let bond_a = w
        .solids
        .bonds
        .iter()
        .find(|b| b.branch == branch_a)
        .unwrap();
    let bond_b = w
        .solids
        .bonds
        .iter()
        .find(|b| b.branch == branch_b)
        .unwrap();
    assert_ne!(
        bond_a.stem, bond_b.stem,
        "the two pieces ride different fragments"
    );
    for (branch, bond) in [(branch_a, bond_a), (branch_b, bond_b)] {
        assert_eq!(
            w.compound_root_of(branch),
            bond.stem,
            "piece_pose follows its bond"
        );
        assert_eq!(
            w.solids.piece_pose[&branch].0, bond.stem,
            "registry root follows its bond"
        );
        assert!(w.index(bond.stem).is_some(), "the fragment has a body");
        assert!(
            w.compound_cache_fresh(bond.stem),
            "each fragment cache fresh"
        );
    }
    assert!(
        (bond_a.foliage_kg - 1.25).abs() < 1e-12,
        "carried load A conserved"
    );
    assert!(
        (bond_b.foliage_kg - 2.75).abs() < 1e-12,
        "carried load B conserved"
    );
    let wood_after: f64 = w.solids.bodies.values().map(SolidBody::mass).sum();
    assert!(
        (wood_before - wood_after - kerf_kg).abs() <= 1e-9 * wood_before,
        "wood conserved across the split less the kerf slab: {wood_before} vs {wood_after} + {kerf_kg}"
    );
}

/// A player's blow aimed at the compound root lands on the piece actually
/// under the aim point: the side stick loses wood, the root piece loses
/// none (the server resolves world point → piece; the client named only
/// the root).
#[test]
fn a_blow_on_a_staged_compounds_piece_works_that_piece_only() {
    let mut w = world();
    let ada = w.avatar_of("ada");
    super::tools_items_tests::steel_axe(&mut w, ada);
    let mut axe = w.carried(ada).expect("the axe in hand");
    let (root, ids, _feet) = two_piece(&mut w, 0.5, 0.02);
    let branch = ids[1];
    wait(&mut w, ada, 180);
    let root_mass = w.solids.bodies[&root].mass();
    let branch_mass = w.solids.bodies[&branch].mass();
    let at_local = DVec3::new(0.0, 0.0, 0.35);
    let mut worked = false;
    for _blow in 0..40 {
        axe = super::trees_tests_d::retake_axe(&mut w, ada, axe);
        let Some((pos, turn)) = w.piece_world_pose(branch) else {
            break;
        };
        let axis_point = pos + turn * at_local;
        let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let prefer = (me - axis_point)
            .reject_from(axis_point.normalize())
            .normalize_or(DVec3::X);
        let outward =
            super::trees_tests_d::stage_at(&mut w, ada, &mut axe, branch, at_local, prefer);
        let at = super::trees_tests_d::surface_point(
            &w,
            branch,
            w.piece_world_pose(branch).unwrap().0
                + w.piece_world_pose(branch).unwrap().1 * at_local,
            outward,
        );
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        let res = w.apply(
            &Command::Strike {
                target: Target {
                    body: Some(root),
                    at,
                    seen: now,
                },
                started: now,
            },
            Some(ada),
        );
        if res.is_err() {
            wait(&mut w, ada, 30);
            continue;
        }
        wait(&mut w, ada, 120);
        if w.solids.bodies[&branch].mass() < 0.97 * branch_mass {
            worked = true;
            break;
        }
    }
    assert!(worked, "no blow in 40 worked the aimed-at piece");
    assert!(
        (w.solids.bodies[&root].mass() - root_mass).abs() < 1e-12,
        "the root piece lost wood to a blow aimed at its bonded piece"
    );
}
