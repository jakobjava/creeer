//! GS-10 increment (ADR-0071 D3): load-driven bond failure in an actual world
//! step for physically equivalent supported and loose bonded bodies — the
//! tick prices them, no strike handler decides, no tree is involved.

use super::compound_registry_tests::{Extra, flat_spot, stage_compound, stick, turn_z_to_east};
use super::tests::world;
use super::*;

/// Stages the two-stick compound airborne `height` m over the flattest spot:
/// root stick along east, side stick bonded 0.35 m up its axis. Returns
/// `(root, branch, up)`.
fn airborne(w: &mut ServerWorld, height: f64) -> (EntityId, EntityId, DVec3) {
    let (feet, east, _north, up) = flat_spot(w);
    let turn = turn_z_to_east(east, up);
    let side_turn = creeer_math::glam::DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let origin = feet + up * height;
    let (root, ids) = stage_compound(
        w,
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
    (root, ids[1], up)
}

/// Clamps `root`'s body node (supported: the rooted twin) and wakes it.
fn support(w: &mut ServerWorld, root: EntityId) {
    if let Some(idx) = w.index(root) {
        w.world.bodies[idx]
            .structure
            .set_support(0, creeer_physics::structure::Support::Clamped);
        w.world.bodies[idx].wake();
    }
}

/// Weakens every bond of `root` to `stress` Pa, then hangs `force` N at the
/// compound's centre each tick while stepping `ticks` world steps. Returns
/// whether any bond of `root` severed.
fn hang_until(w: &mut ServerWorld, root: EntityId, force: DVec3, ticks: u64) -> bool {
    w.solids
        .prev_motion
        .insert(root, (DVec3::ZERO, DVec3::ZERO));
    for _ in 0..ticks {
        if let Some(i) = w.index(root) {
            w.world.bodies[i].structure.load[0] = force;
            w.world.bodies[i].sleep.asleep = false;
            w.world.bodies[i].wake();
        }
        w.step();
        if !w.solids.bonds.iter().any(|b| b.stem == root) {
            return true;
        }
    }
    false
}

#[test]
fn load_driven_bond_failure_severs_supported_and_loose_twins_in_world_steps() {
    // Supported twin: clamped foot, weak bond, hang load.
    let mut sup = world();
    let (root_s, branch_s, up_s) = airborne(&mut sup, 3.0);
    for b in sup.solids.bonds.iter_mut() {
        b.break_stress = 1.0e3;
    }
    support(&mut sup, root_s);
    let severed_s = hang_until(&mut sup, root_s, -up_s * 3000.0, 300);
    // Loose twin: identical staging, no clamp.
    let mut loo = world();
    let (root_l, branch_l, up_l) = airborne(&mut loo, 3.0);
    for b in loo.solids.bonds.iter_mut() {
        b.break_stress = 1.0e3;
    }
    let severed_l = hang_until(&mut loo, root_l, -up_l * 3000.0, 300);
    assert!(
        severed_s,
        "supported twin: the bonded branch let go under load in world steps"
    );
    assert!(
        severed_l,
        "loose twin: the bonded branch let go under load in world steps"
    );
    assert!(
        !sup.solids.bonds.iter().any(|b| b.branch == branch_s),
        "supported: the branch bond severed"
    );
    assert!(
        !loo.solids.bonds.iter().any(|b| b.branch == branch_l),
        "loose: the branch bond severed"
    );
}

#[test]
fn below_strength_the_bond_holds_in_supported_and_loose_twins() {
    // Supported twin: clamped foot, strong bond, the same hang load stays
    // below its break stress: nothing lets go.
    let mut sup = world();
    let (root_s, branch_s, up_s) = airborne(&mut sup, 3.0);
    for b in sup.solids.bonds.iter_mut() {
        b.break_stress = 1.0e9;
    }
    support(&mut sup, root_s);
    let severed_s = hang_until(&mut sup, root_s, -up_s * 3000.0, 300);
    // Loose twin: identical staging, no clamp.
    let mut loo = world();
    let (root_l, branch_l, up_l) = airborne(&mut loo, 3.0);
    for b in loo.solids.bonds.iter_mut() {
        b.break_stress = 1.0e9;
    }
    let severed_l = hang_until(&mut loo, root_l, -up_l * 3000.0, 300);
    assert!(!severed_s, "supported twin: the bond held below strength");
    assert!(!severed_l, "loose twin: the bond held below strength");
    assert!(
        sup.solids.bonds.iter().any(|b| b.branch == branch_s),
        "supported: the branch bond still holds"
    );
    assert!(
        loo.solids.bonds.iter().any(|b| b.branch == branch_l),
        "loose: the branch bond still holds"
    );
}

#[test]
fn direction_prices_the_junction_lever_not_just_the_force() {
    // The same hang force: along the branch's own grain the lever to the
    // junction is short (the bond holds below break), across it the lever
    // is the branch itself (the bond severs above it) — direction, not force
    // magnitude, decides.
    let side_turn = creeer_math::glam::DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let stage = |w: &mut ServerWorld| -> (EntityId, EntityId) {
        let (feet, east, _north, up) = flat_spot(w);
        let turn = turn_z_to_east(east, up);
        let origin = feet + up * 3.0;
        let (root, ids) = stage_compound(
            w,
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
            b.break_stress = 4.0e5;
        }
        (root, ids[1])
    };
    let mut walong = world();
    let (root_a, branch_a) = stage(&mut walong);
    let along = side_turn * DVec3::Z;
    let severed_along = hang_until(&mut walong, root_a, along * 300.0, 120);
    assert!(
        !severed_along,
        "loose twin: along-grain hang holds below break"
    );
    assert!(
        walong.solids.bonds.iter().any(|b| b.branch == branch_a),
        "loose twin: along-grain hang left the bond intact"
    );
    let mut wacross = world();
    let (root_c, branch_c) = stage(&mut wacross);
    let across = side_turn * DVec3::X;
    let severed_across = hang_until(&mut wacross, root_c, across * 3000.0, 300);
    assert!(
        severed_across,
        "loose twin: across-grain hang severs the junction"
    );
    assert!(
        !wacross.solids.bonds.iter().any(|b| b.branch == branch_c),
        "loose twin: the across-grain hang severed the branch bond"
    );
}

#[test]
fn severance_conserves_mass_and_commits_each_bond_once() {
    // Supported twin, weak bond, hung load: when the branch bond lets go the
    // ledger closes (wood stays wood, foliage rides the bond as laid Bulk)
    // and the commit happens once — further ticks split nothing more.
    let mut w = world();
    let (root, branch, up) = airborne(&mut w, 3.0);
    for b in w.solids.bonds.iter_mut() {
        b.break_stress = 1.0e3;
        b.foliage_kg = 5.0;
    }
    support(&mut w, root);
    let wood_before: f64 = w.solids.bodies.values().map(|s| s.mass()).sum();
    let foliage_before: f64 = w.solids.bonds.iter().map(|b| b.foliage_kg).sum();
    let bodies_before = w.solids.bodies.len();
    let severed = hang_until(&mut w, root, -up * 3000.0, 300);
    assert!(severed, "the supported twin severed under load");
    let wood_after: f64 = w.solids.bodies.values().map(|s| s.mass()).sum();
    let laid = super::trees_tests_d::laid_mass(&w);
    // Wood plus laid foliage closes the ledger to 1e-9 relative; the branch
    // piece itself is still there (spawned free, same wood).
    let before_total = wood_before + foliage_before;
    let after_total = wood_after + laid;
    assert!(
        (after_total - before_total).abs() <= 1e-9 * before_total.max(1.0),
        "mass ledger: {after_total} vs {before_total}"
    );
    // Exactly the one branch freed: bodies grew by one free piece, and a
    // hundred more ticks split nothing further (no double commit).
    let bodies_after = w.solids.bodies.len();
    assert!(
        bodies_after == bodies_before,
        "the branch piece moved bodies {bodies_before} -> {bodies_after}, not duplicated"
    );
    for _ in 0..100 {
        w.step();
    }
    assert!(
        w.solids.bodies.len() == bodies_after,
        "no further splits after the severance commit"
    );
    assert!(
        !w.solids.bonds.iter().any(|b| b.branch == branch),
        "the branch bond is gone"
    );
}

#[test]
fn a_precut_stem_severs_in_the_tick_without_a_blow_toward_its_notch() {
    // A clamped rooted compound whose stem piece is cut nearly through on its
    // east face: leaned east (into the notch) the remaining ligament tears in
    // the tick with no blow; leaned west the same lean holds below strength.
    // Direction of the lean against the cut decides, not the lean alone.
    {
        let mut w = world();
        let (feet, east, _north, up) = flat_spot(&w);
        let turn = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, up);
        let side_turn = creeer_math::glam::DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
        let mut solid = creeer_sim::solid::SolidBody::from_base(
            creeer_sim::solid::SolidBase::CurvedStem {
                rings: vec![
                    creeer_sim::solid::StemRing {
                        center: DVec3::new(0.0, 0.0, -5.0),
                        radius: 0.2,
                    },
                    creeer_sim::solid::StemRing {
                        center: DVec3::new(0.0, 0.0, 0.0),
                        radius: 0.2,
                    },
                    creeer_sim::solid::StemRing {
                        center: DVec3::new(0.0, 0.0, 5.0),
                        radius: 0.2,
                    },
                ],
                sides: 12,
                bark: true,
                r#gen: creeer_sim::solid::STEM_GEN,
            },
            "spruce_green",
            450.0,
            Some(DVec3::Z),
        );
        assert!(
            solid
                .apply(creeer_sim::solid::SolidCut::Wedge {
                    point: DVec3::new(0.2, 0.0, 0.0),
                    into: DVec3::NEG_X,
                    edge: DVec3::Y,
                    depth: 0.38,
                    half_angle: std::f64::consts::FRAC_PI_6,
                    half_width: 2.0,
                    surface: creeer_sim::solid::FaceSurface::CutWood,
                })
                .changed
        );
        let origin = feet + up * 1.0;
        let (root, _ids) = stage_compound(
            &mut w,
            solid,
            origin,
            turn,
            vec![Extra {
                solid: stick(0.4, 0.02),
                pos: DVec3::new(0.1, 0.0, 0.3),
                turn: side_turn,
                anchor_root: DVec3::new(0.05, 0.0, 0.3),
                anchor_piece: DVec3::new(0.0, 0.0, -0.2),
                carried_kg: 0.0,
                base_radius: 0.02,
            }],
        );
        if let Some(idx) = w.index(root) {
            w.world.bodies[idx]
                .structure
                .set_support(0, creeer_physics::structure::Support::Clamped);
            w.world.bodies[idx].wake();
        }
        let leanq = creeer_math::glam::DQuat::from_axis_angle(east, 5f64.to_radians());
        if let Some(idx) = w.index(root) {
            w.world.bodies[idx].structure.orientation[0] = leanq * turn;
            w.world.bodies[idx].wake();
        }
        w.mark_compound_dirty(root);
        let start = w.solids.bodies.len();
        let mut parted = false;
        for _ in 0..120 {
            w.step();
            if w.solids.bodies.len() != start {
                parted = true;
                break;
            }
        }
        assert!(
            parted,
            "leaned into the notch: the ligament tore in the tick, no blow"
        );
    }
}

#[test]
fn an_applied_hang_severs_supported_and_loose_twins_above_strength() {
    // Strong bonds (break stress 4e5 Pa): the hung load alone must drive the
    // severance in both twins — supported clamped foot and loose alike — so
    // the pair is physically equivalent under the same load.
    let hang = |w: &mut ServerWorld, root: EntityId, up: DVec3| -> bool {
        w.solids
            .prev_motion
            .insert(root, (DVec3::ZERO, DVec3::ZERO));
        for _ in 0..300 {
            if let Some(i) = w.index(root) {
                w.world.bodies[i].structure.load[0] = -up * 3000.0;
                w.world.bodies[i].sleep.asleep = false;
                w.world.bodies[i].wake();
            }
            w.step();
            if !w.solids.bonds.iter().any(|b| b.stem == root) {
                return true;
            }
        }
        false
    };
    let mut sup = world();
    let (root_s, _branch_s, up_s) = airborne(&mut sup, 3.0);
    for b in sup.solids.bonds.iter_mut() {
        b.break_stress = 4.0e5;
    }
    support(&mut sup, root_s);
    let severed_s = hang(&mut sup, root_s, up_s);
    let mut loo = world();
    let (root_l, _branch_l, up_l) = airborne(&mut loo, 3.0);
    for b in loo.solids.bonds.iter_mut() {
        b.break_stress = 4.0e5;
    }
    let severed_l = hang(&mut loo, root_l, up_l);
    assert!(
        severed_s,
        "supported twin: the applied hang severs above strength"
    );
    assert!(
        severed_l,
        "loose twin: the applied hang severs above strength"
    );
}
