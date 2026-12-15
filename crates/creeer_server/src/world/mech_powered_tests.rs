//! The powered disc's energy budget (W3-6 T3) and its near miss: a geared
//! blade at about 60 rad/s removes only what each tick's shaft power pays
//! for, sized by the sizing patch (`reach` deep along the feed, the rod's
//! chord across, the blade's kerf through), however fast the work is fed.

use super::mech_saw_tests::{dust_mass, mount_blade, rod_world, set_velocity};
use super::trees_tests::{axehand, put, stand, strike_until, tree_is_down, wait};
use super::{DT, ServerWorld};
use creeer_math::glam::DVec3;
use creeer_net::message::{MechCommand, MechSpec};

/// Blade radius (m) and kerf (m) of the T3 fixture, and the rod's radius.
const BLADE_R: f64 = 0.18;
const KERF: f64 = 0.004;
const ROD_R: f64 = 0.12;

/// Gears a crank shaft up 6:1 onto the blade shaft at `centre` (crank gear
/// 24T meshing the blade shaft's 4T gear — the mesh ratio is the teeth
/// ratio — centres 0.28 m apart along `up`): `(saw_id, crank_id)`.
fn mount_geared_saw(w: &mut ServerWorld, centre: DVec3, axis: DVec3, up: DVec3) -> (u32, u32) {
    for (at, gear_r, gear_teeth, spec_along) in [
        (
            centre,
            0.04,
            4,
            MechSpec::Saw {
                radius: BLADE_R,
                kerf: KERF,
            },
        ),
        (
            centre + up * 0.28,
            0.24,
            24,
            MechSpec::Crank { arm_radius: 0.30 },
        ),
    ] {
        w.apply_mech(
            &MechCommand::MountAxle {
                host: None,
                at,
                axis,
                radius: 0.04,
                length: 0.6,
            },
            None,
        )
        .unwrap();
        let axle = w.mech_view().parts.iter().map(|p| p.id).max().unwrap();
        w.apply_mech(
            &MechCommand::Attach {
                axle,
                spec: MechSpec::Gear {
                    radius: gear_r,
                    teeth: gear_teeth,
                },
                along: 0.0,
            },
            None,
        )
        .unwrap();
        w.apply_mech(
            &MechCommand::Attach {
                axle,
                spec: spec_along,
                along: 0.25,
            },
            None,
        )
        .unwrap();
    }
    let view = w.mech_view();
    let saw = view
        .parts
        .iter()
        .find(|p| matches!(p.spec, MechSpec::Saw { .. }))
        .unwrap()
        .id;
    let crank = view
        .parts
        .iter()
        .find(|p| matches!(p.spec, MechSpec::Crank { .. }))
        .unwrap()
        .id;
    (saw, crank)
}

fn blade_speed(w: &ServerWorld, saw_id: u32) -> f64 {
    w.mech_view()
        .parts
        .iter()
        .find(|p| p.id == saw_id)
        .unwrap()
        .speed
}

#[test]
fn disc_removes_only_what_its_power_pays_for() {
    // One geared fixture run: spin the blade up stationary against the
    // raised rod, then feed at `feed` (m/s) for at most `ticks`, totalling
    // the shaft energy carried into each tick (`|omega|*14*R*DT`, tau from
    // the sim's resisting torque) and the energy-sized patch bound
    // `reach * chord * kerf` per tick, `reach = sqrt(E/(u_law*kerf))` from
    // the workpiece law read here. Returns (severed, energy J, removed m3,
    // patch bound m3).
    fn run(feed: f64, ticks: usize) -> (bool, f64, f64, f64) {
        let (mut w, id, centre, up, north, _) = rod_world(0.9);
        let rho = w
            .items
            .densities
            .as_ref()
            .and_then(|d| d.of("spruce_green"))
            .unwrap_or(550.0);
        let u_law = w
            .items
            .densities
            .as_ref()
            .and_then(|d| d.law("spruce_green"))
            .expect("spruce law")
            .u_saw;
        let (saw_id, crank) = mount_geared_saw(&mut w, centre, north, up);
        let ada = w.avatar_of("ada");
        w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
            .unwrap();
        let base = centre + up * 0.20;
        let set_centre = |w: &mut ServerWorld, at: DVec3| {
            let i = w.index(id).unwrap();
            w.world.bodies[i].structure.position[0] = at;
        };
        set_centre(&mut w, base);
        for _ in 0..360 {
            // Held on the feed line (the bench's rollers), carried at rest.
            set_centre(&mut w, base);
            set_velocity(&mut w, id, DVec3::ZERO);
            w.step();
        }
        let omega = blade_speed(&w, saw_id).abs();
        // The 6:1 mesh settles the crank at ~4.9 rad/s (its Hill torque
        // against the reflected blade load in the island solver), so the
        // blade carries ~29 rad/s — well past a direct crank's ~10. The
        // budget below reads the measured speed each tick either way.
        assert!(
            omega > 25.0,
            "geared blade spins past 25 rad/s: saw {omega}, crank {}",
            blade_speed(&w, crank).abs()
        );
        let (mut energy, mut bound, mut fed) = (0.0, 0.0, 0.0);
        let mut severed = false;
        for _ in 0..ticks {
            // The speed carried into this tick is the speed the sim's
            // gather reads, so this is the tick's delivered energy. The
            // rod is held on the feed line and carried at `feed` (m/s)
            // into the tick, as a bench's rollers carry it.
            let e = blade_speed(&w, saw_id).abs() * 14.0 * BLADE_R * DT;
            fed += feed * DT;
            set_centre(&mut w, base - up * fed);
            set_velocity(&mut w, id, -up * feed);
            w.step();
            energy += e;
            bound += (e / (u_law * KERF)).sqrt() * (2.0 * ROD_R) * KERF;
            if w.solids.bodies.len() >= 2 {
                severed = true;
                break;
            }
        }
        let removed = dust_mass(&w, "spruce_green").0 / rho;
        (severed, energy, removed, bound)
    }

    // Slow feed (0.05 m/s): fed at disc energy the rod severs, and every
    // cubic metre removed was inside a tick's energy-sized patch. The implied
    // specific energy is far below the law's `u_saw`: the patch is a strip
    // `reach` deep by the blade's length along the edge, not the `reach`
    // square the hand-saw sizing budgets, and at this feed most of each
    // tick's patch re-cuts the open groove. What power pays for bounds the
    // advance (`reach`/tick) and the volume, never the implied `E/V`.
    let (severed, energy, removed, bound) = run(0.05, 300);
    assert!(severed, "slow-fed rod severs at disc energy");
    assert!(
        removed <= bound * 1.000_001,
        "no free material: removed {removed:.3e} m3 beyond energy patches {bound:.3e} m3"
    );
    let implied_u = energy / removed;
    assert!(
        (0.5e6..170e6).contains(&implied_u),
        "implied specific energy {implied_u:.3e} J/m3 in the power-saw band \
         (hand gross 40-150, power circular saw 5-35 MJ/m3; patch strip, above)"
    );

    // Fast feed (0.5 m/s): presentation cannot free material beyond the
    // ticks' patches either. (Severing itself is not the energy fact here:
    // measured, the shared commit path splits the rod at the groove within
    // the first ticks at both feeds — bond split, not a full-depth kerf —
    // so what disc energy bounds is the volume removed, asserted below.)
    let (_severed, _energy, removed, bound) = run(0.5, 30);
    assert!(removed > 0.0, "the blade is cutting while fed fast");
    assert!(
        removed <= bound * 1.000_001,
        "fast feed frees no material: removed {removed:.3e} m3 beyond {bound:.3e} m3"
    );
}

#[test]
fn disc_beside_the_timber_removes_nothing() {
    // The sim's engagement test is generous (any timber within its bounding
    // reach of the disc centre); the server's disc raycast is the gate. A
    // rod half a metre east of the disc edge, fed down through the blade's
    // height band, is never met by the feed line in the disc plane.
    let (mut w, id, centre, up, north, _) = rod_world(0.9);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let (saw_id, crank) = mount_blade_at(&mut w, centre, north);
    let ada = w.avatar_of("ada");
    w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
        .unwrap();
    {
        let i = w.index(id).unwrap();
        w.world.bodies[i].structure.position[0] = centre + east * 0.5;
        w.world.bodies[i].structure.velocity[0] = DVec3::ZERO;
    }
    let mass0 = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    for _ in 0..60 {
        set_velocity(&mut w, id, -up * 0.05);
        w.step();
    }
    let speed = blade_speed(&w, saw_id);
    assert!(speed.abs() > 8.0, "blade at cutting speed: {speed}");
    assert!(
        w.solids.bodies.is_empty(),
        "beside the disc, nothing is promoted"
    );
    assert_eq!(
        dust_mass(&w, "spruce_green").0,
        0.0,
        "beside the disc, no dust falls"
    );
    let mass1 = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    assert!(
        (mass1 - mass0).abs() < 1e-9,
        "rod mass kept beside the disc: {mass0} -> {mass1} kg"
    );
}

fn mount_blade_at(w: &mut ServerWorld, at: DVec3, axis: DVec3) -> (u32, u32) {
    super::mech_saw_tests::mount_blade(w, at, axis, BLADE_R, KERF)
}

#[test]
fn a_spinning_disc_does_not_promote_a_part_still_carrying_its_crown() {
    let (mut w, ada, t, tree, east) = axehand();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    // Notch, then back cut (a one-sided notch can hang in the neighbours now that the
    // crown collides; the fall itself is not this test's subject).
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &super::ServerWorld| {
        w.solids
            .standing
            .get(&t.id)
            .and_then(|s| s.slice_section(DVec3::new(0.0, 0.0, 0.7), DVec3::Z))
            .is_some_and(|sec| sec.area <= 0.46 * whole)
    };
    strike_until(&mut w, ada, &t, 400, half);
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let is_down = |w: &super::ServerWorld| tree_is_down(w, t.id);
    strike_until(&mut w, ada, &t, 400, is_down);
    wait(&mut w, ada, 60);
    let id = *w
        .solids
        .stems
        .keys()
        .find(|&&id| w.has_kept_branches(id))
        .expect("the freshly felled trunk still carries its crown");
    assert!(
        !w.is_sawable_timber(id),
        "a crowned part is not sawable timber"
    );
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let mass_before = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    let laid_before: f64 = w.items.laid.values().map(|(item, ..)| item.mass()).sum();
    // A cranked blade at the trunk, spun up and then fed the trunk through
    // it ten ticks running, as a sawbench would present it.
    let (_, crank) = mount_blade(&mut w, pos, DVec3::X, 0.3, 0.004);
    // Hands on the crank (mech #7): the felled trunk came to rest beyond
    // reach of where she stood to fell it, and a crank engagement by a
    // player metres away is refused. Stand her at the blade first; the
    // assertions below are unchanged.
    let crank_pos = w
        .mech_view()
        .parts
        .iter()
        .find(|p| p.id == crank)
        .expect("the crank is mounted")
        .pos;
    put(&mut w, ada, crank_pos);
    w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
        .unwrap();
    for _ in 0..60 {
        w.step();
    }
    let up = pos.normalize();
    for _ in 0..10 {
        set_velocity(&mut w, id, -up * 0.3);
        w.step();
    }
    assert!(
        w.solids.bodies.contains_key(&id),
        "the stem is a born solid (the disc neither promoted nor replaced it)"
    );
    assert!(
        w.has_kept_branches(id),
        "the crown is still joined after the refused sawing"
    );
    let mass_after = w.world.bodies[w.index(id).unwrap()].structure.total_mass();
    let laid_after: f64 = w.items.laid.values().map(|(item, ..)| item.mass()).sum();
    assert!(
        (mass_after - mass_before).abs() < 1e-9 && (laid_after - laid_before).abs() < 1e-9,
        "crown mass kept: body {mass_before} -> {mass_after} kg, laid dust unchanged"
    );
}

#[test]
fn a_winch_hooked_at_node_zero_keeps_its_joint_probe() {
    // GS-5 round 1 (REVIEW blocker): the node-0 probe rides the body's
    // centroid for multi-node bodies so a saw at mid-span is presented
    // the hit -- but a winch rope tied at joint 0 must keep answering
    // for joint 0 (the BodyProbe contract, types.rs:288): tension and
    // reaction at the centroid would be wrong rope geometry and torque.
    // Unhooked, the same body keeps the GS-5 centroid probe.
    let (mut w, _ada, id) = super::building_cut_tests::board();
    let up = w.spawn.normalize();
    let (axis, v0) = {
        let i = w.index(id).unwrap();
        let s = &mut w.world.bodies[i].structure;
        let e = (0..s.element_count())
            .find_map(|e| s.member(e))
            .expect("a member");
        let axis = (s.position[e.1] - s.position[e.0]).normalize();
        // A distinct node-0 velocity, so the probe's velocity answers too.
        let v0 = up * 0.3 + axis * 0.1;
        s.velocity[0] = v0;
        (axis, v0)
    };
    let node0 = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    // Drum above the board's first-node end: its nearest joint is 0.
    w.apply_mech(
        &MechCommand::MountAxle {
            host: None,
            at: node0 + up * 1.2,
            axis,
            radius: 0.05,
            length: 0.9,
        },
        None,
    )
    .unwrap();
    let axle = w.mech_view().parts.iter().map(|p| p.id).max().unwrap();
    w.apply_mech(
        &MechCommand::Attach {
            axle,
            spec: MechSpec::Winch {
                radius: 0.12,
                max_rope: 8.0,
            },
            along: 0.0,
        },
        None,
    )
    .unwrap();
    let winch = w
        .mech_view()
        .parts
        .iter()
        .find(|p| matches!(p.spec, MechSpec::Winch { .. }))
        .expect("the winch")
        .id;
    let probe0 = |w: &ServerWorld| {
        w.mech_body_probes()
            .into_iter()
            .find(|p| p.entity == id.0 && p.node == 0)
            .expect("a node-0 probe")
    };
    // Unhooked: the GS-5 centroid probe (preserved behaviour).
    {
        let s = &w.world.bodies[w.index(id).unwrap()].structure;
        let count = s.position.len() as f64;
        let cen = s.position.iter().sum::<DVec3>() / count;
        let cenv = s.velocity.iter().sum::<DVec3>() / count;
        assert!(
            (cen - s.position[0]).length() > 0.5,
            "premise: centroid stands off node 0 by {} m",
            (cen - s.position[0]).length()
        );
        let p = probe0(&w);
        assert!(
            (p.position - cen).length() < 1e-12,
            "unhooked node-0 probe rides the centroid: {:?} vs {cen:?}",
            p.position
        );
        assert!(
            (p.velocity - cenv).length() < 1e-12,
            "unhooked node-0 probe velocity is the centroid's: {:?} vs {cenv:?}",
            p.velocity
        );
    }
    assert_eq!(
        w.mech_hook_target(winch, w.index(id).unwrap()).0,
        0,
        "premise: the drum's nearest joint is node 0"
    );
    w.apply_mech(
        &MechCommand::HookWinch {
            winch,
            target: Some(id),
        },
        None,
    )
    .unwrap();
    let p = probe0(&w);
    assert!(
        (p.position - node0).length() < 1e-12,
        "winch-hooked node-0 probe reports its joint, not the centroid: {:?} vs {node0:?}",
        p.position
    );
    assert!(
        (p.velocity - v0).length() < 1e-12,
        "winch-hooked node-0 probe velocity is the joint's: {:?} vs {v0:?}",
        p.velocity
    );
}
