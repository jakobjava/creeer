//! Mounting, meshing and driving a measured gear through the ordinary
//! drivetrain paths (research g3-drafting-jig §3.5/§4 step 8); the staged
//! gear solids live in `tests_measured_gear`.

use super::gear_mount::MeasuredMountError;
use super::tests::ctx;
use super::tests_measured_gear::{authored_gear, standard_gear};
use super::*;
use creeer_math::glam::DVec3;
use std::time::Instant;

#[test]
fn measured_gear_mounts_meshes_and_drives_a_winch() {
    let solid = standard_gear();
    let m = measure_gear(&solid, DVec3::Z).unwrap();
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(
        MountHost::World,
        DVec3::new(0.0, 1.5, 0.0),
        DVec3::Z,
        0.030,
        0.8,
    );
    let gear = mw
        .mount_measured_gear(a1, &m, 77, solid.revision, 0.0, 0.0)
        .expect("bore 31 mm on a 30 mm shaft fits the stated band");
    let MechKind::Gear { radius, teeth } = mw.part(gear).unwrap().kind else {
        panic!("measured mount is an ordinary gear part");
    };
    assert_eq!(teeth, 12);
    assert!(
        (radius - m.pitch_radius).abs() < 1e-12,
        "measured pitch rides the gear"
    );
    // Mate: analytic 6T kit gear (creative/test path) at measured centres.
    let centre = m.pitch_radius + 0.06;
    let a2 = mw.mount_axle(
        MountHost::World,
        DVec3::new(centre, 1.5, 0.0),
        DVec3::Z,
        0.03,
        0.8,
    );
    mw.attach_to_axle(
        a2,
        MechKind::Gear {
            radius: 0.06,
            teeth: 6,
        },
        0.0,
    )
    .unwrap();
    // The winch rides the measured gear's own shaft (the proven single-shaft
    // hoist staging); the mate shaft carries the ratio proof.
    let winch = mw
        .attach_to_axle(
            a1,
            MechKind::Winch {
                radius: 0.12,
                max_rope: 8.0,
            },
            0.3,
        )
        .unwrap();
    let crank = mw
        .attach_to_axle(a1, MechKind::Crank { arm_radius: 0.35 }, -0.3)
        .unwrap();
    let (mut load_y, mut load_vy) = (0.5_f64, 0.0_f64);
    let mass = 25.0;
    let drum = mw.part(winch).unwrap().world_pos;
    assert!(mw.hook_winch(winch, Some((99, 0, DVec3::new(drum.x, load_y, drum.z)))));
    let dt = 1.0 / 60.0;
    let start = Instant::now();
    let mut worst = 0.0f64;
    for tick in 0..300 {
        let t0 = Instant::now();
        let mut c = ctx(dt);
        c.cranks.push((crank, 1.0));
        c.bodies.push(BodyProbe {
            entity: 99,
            node: 0,
            position: DVec3::new(drum.x, load_y, drum.z),
            velocity: DVec3::new(0.0, load_vy, 0.0),
            mass,
            radius: 0.2,
            is_timber: false,
        });
        let out = mw.step(&c, |_, _| None);
        worst = worst.max(t0.elapsed().as_secs_f64() * 1000.0);
        let fy: f64 = out
            .reactions
            .iter()
            .filter(|r| r.entity == 99)
            .map(|r| r.force.y)
            .sum();
        load_vy += (fy / mass - 9.806_65) * dt;
        load_y = (load_y + load_vy * dt).max(0.0);
        let _ = tick;
    }
    eprintln!(
        "measured-gear drive: worst mech tick {:.3} ms over 300 ticks",
        worst
    );
    assert!(
        worst < 5.0,
        "worst tick within the 5 ms budget: {worst:.3} ms"
    );
    let w1 = mw.part(a1).unwrap().speed;
    let w2 = mw.part(a2).unwrap().speed;
    assert!(
        w1.abs() > 1.0 && (w2 + 2.0 * w1).abs() < 0.2 * w1.abs(),
        "12T to 6T mesh turns at -2x: w1={w1} w2={w2}"
    );
    assert!(
        load_y > 0.75,
        "the measured gear drives the winch lift: y={load_y:.2}"
    );
    let _ = start;
}

#[test]
fn oversize_gear_needs_measured_centres_not_nominal() {
    // +5 mm on pitch radius and root/tip: mesh tolerance for a measured gear
    // is its measurement band (2 mm), far tighter than the 35 mm placement
    // tolerance kit gears get by eye.
    let big = authored_gear(0.031, 0.108, 0.142, 12, None, 1);
    let m = measure_gear(&big, DVec3::Z).unwrap();
    assert!(
        (m.pitch_radius - 0.125).abs() <= 0.001,
        "authored +5 mm reads back: {}",
        m.pitch_radius
    );
    let run = |centre: f64| {
        let mut mw = MechWorld::new();
        let a1 = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.030, 0.8);
        mw.mount_measured_gear(a1, &m, 77, big.revision, 0.0, 0.0)
            .unwrap();
        let a2 = mw.mount_axle(
            MountHost::World,
            DVec3::new(centre, 0.0, 0.0),
            DVec3::Z,
            0.03,
            0.8,
        );
        mw.attach_to_axle(
            a2,
            MechKind::Gear {
                radius: 0.06,
                teeth: 6,
            },
            0.0,
        )
        .unwrap();
        let crank = mw
            .attach_to_axle(a1, MechKind::Crank { arm_radius: 0.35 }, -0.3)
            .unwrap();
        let mut c = ctx(1.0 / 60.0);
        c.cranks.push((crank, 1.0));
        for _ in 0..120 {
            mw.step(&c, |_, _| None);
        }
        (mw.part(a1).unwrap().speed, mw.part(a2).unwrap().speed)
    };
    let (w1, w2) = run(0.120 + 0.06);
    assert!(w1.abs() > 1.0, "input spins: {w1}");
    assert!(
        w2.abs() < 0.05,
        "at nominal centres the oversize gear does not mesh: w2={w2}"
    );
    let (w1, w2) = run(0.125 + 0.06);
    assert!(
        (w2 + 2.0 * w1).abs() < 0.2 * w1.abs(),
        "at measured centres it meshes at the teeth ratio: w1={w1} w2={w2}"
    );
}

#[test]
fn bore_misfit_is_refused_and_nothing_is_half_mounted() {
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.030, 0.8);
    let before = mw.parts().count();
    // Bore 36 mm on a 30 mm shaft: 6 mm loose, past the stated 2 mm band.
    let loose = authored_gear(0.036, 0.108, 0.142, 12, None, 1);
    let m = measure_gear(&loose, DVec3::Z).unwrap();
    let err = mw
        .mount_measured_gear(a1, &m, 77, loose.revision, 0.0, 0.0)
        .unwrap_err();
    assert!(
        matches!(err, MeasuredMountError::FitLoose { .. }),
        "loose bore refused as loose, got {err:?}"
    );
    // Bore 28 mm on a 30 mm shaft: 2 mm interference, past the 0.5 mm band.
    let tight = authored_gear(0.028, 0.108, 0.142, 12, None, 1);
    let m = measure_gear(&tight, DVec3::Z).unwrap();
    let err = mw
        .mount_measured_gear(a1, &m, 78, tight.revision, 0.0, 0.0)
        .unwrap_err();
    assert!(
        matches!(err, MeasuredMountError::FitTight { .. }),
        "tight bore refused as tight, got {err:?}"
    );
    assert_eq!(
        mw.parts().count(),
        before,
        "no half-mounted part after refusals"
    );
    assert!(
        mw.measured_link_of_entity(77).is_none(),
        "the loose gear stays ordinary matter"
    );
}

/// Duplicate-mesh refusal, direction 1: a measured candidate must not
/// double-mesh a shaft pair that kit gears already mesh (judged at the kit
/// pair's own 35 mm tolerance, not the candidate's 2 mm).
#[test]
fn measured_candidate_cannot_double_mesh_a_kit_pair() {
    let solid = standard_gear();
    let m = measure_gear(&solid, DVec3::Z).unwrap();
    assert!((m.pitch_radius - 0.12).abs() < 0.001, "staged pitch is 120 mm");
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.030, 0.8);
    // Centres 0.26 m. Kit pair: 0.10 + 0.14 = 0.24 m — 20 mm off exact,
    // meshed inside the kit 35 mm band. Measured candidate (0.12) to the
    // mate kit gear (0.14): 0.26 m exact, meshed at the measured 2 mm rule.
    let a2 = mw.mount_axle(MountHost::World, DVec3::new(0.26, 0.0, 0.0), DVec3::Z, 0.030, 0.8);
    mw.attach_to_axle(a1, MechKind::Gear { radius: 0.10, teeth: 10 }, 0.0)
        .unwrap();
    mw.attach_to_axle(a2, MechKind::Gear { radius: 0.14, teeth: 14 }, 0.0)
        .unwrap();
    let err = mw.mount_measured_gear(a1, &m, 77, solid.revision, 0.0, 0.0);
    assert!(
        err.is_err(),
        "a1 already meshes a2 (kit pair, 35 mm band): candidate refused, got {err:?}"
    );
}

/// Duplicate-mesh refusal, direction 2: a kit candidate must not be refused
/// for a pre-existing measured pair that does not actually mesh (judged at
/// that pair's own 2 mm tolerance, not the candidate's 35 mm).
#[test]
fn kit_candidate_is_not_refused_for_a_nonmeshing_measured_pair() {
    let solid = standard_gear();
    let m = measure_gear(&solid, DVec3::Z).unwrap();
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.030, 0.8);
    let a2 = mw.mount_axle(MountHost::World, DVec3::new(0.26, 0.0, 0.0), DVec3::Z, 0.030, 0.8);
    mw.mount_measured_gear(a1, &m, 77, solid.revision, 0.0, 0.0)
        .unwrap();
    mw.attach_to_axle(a2, MechKind::Gear { radius: 0.12, teeth: 12 }, 0.0)
        .unwrap();
    // a1's measured gear and a2's kit gear sit 20 mm off exact centres:
    // not meshed at the measured pair's 2 mm rule, so a kit gear on a1 at
    // exact-candidate geometry to a2's gear... a1-a2 is fixed at 0.26, and
    // a kit candidate (r 0.12) to a2's gear (r 0.12) is 20 mm off exact —
    // inside the kit 35 mm band it meshes a2, and a1 does not yet mesh a2
    // through the measured pair, so the candidate must be accepted.
    let id = mw.attach_to_axle(a1, MechKind::Gear { radius: 0.12, teeth: 12 }, 0.0);
    assert!(
        id.is_some(),
        "the measured pair does not mesh at 2 mm, so no duplicate: {id:?}"
    );
}

/// The measured mesh carries the power: winch on the MATE shaft, lifted
/// through the measured mesh, with a motion/energy ledger (rope length
/// accounts the rise; potential gain never exceeds crank work input).
#[test]
fn measured_mesh_carries_power_to_winch_on_the_mate_shaft() {
    let solid = standard_gear();
    let m = measure_gear(&solid, DVec3::Z).unwrap();
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::World, DVec3::new(0.0, 1.5, 0.0), DVec3::Z, 0.030, 0.8);
    mw.mount_measured_gear(a1, &m, 77, solid.revision, 0.0, 0.0)
        .unwrap();
    let centre = m.pitch_radius + 0.06;
    let a2 = mw.mount_axle(MountHost::World, DVec3::new(centre, 1.5, 0.0), DVec3::Z, 0.030, 0.8);
    mw.attach_to_axle(a2, MechKind::Gear { radius: 0.06, teeth: 6 }, 0.0)
        .unwrap();
    let winch = mw
        .attach_to_axle(a2, MechKind::Winch { radius: 0.12, max_rope: 8.0 }, 0.3)
        .unwrap();
    let crank = mw
        .attach_to_axle(a1, MechKind::Crank { arm_radius: 0.35 }, -0.3)
        .unwrap();
    let (mut load_y, mut load_vy) = (0.3_f64, 0.0_f64);
    let mass = 8.0;
    let drum = mw.part(winch).unwrap().world_pos;
    assert!(mw.hook_winch(winch, Some((99, 0, DVec3::new(drum.x, load_y, drum.z)))));
    // Settle first: brake the drum and let the load hang at its static
    // stretch, so the crank lifts quasi-statically instead of catching a
    // free-falling load's rope spike through the mesh (which stalls the
    // crank at its torque limit — the jam this staging replaces).
    mw.toggle_brake(winch);
    let dt = 1.0 / 60.0;
    for _ in 0..120 {
        let mut c = ctx(dt);
        c.bodies.push(BodyProbe {
            entity: 99,
            node: 0,
            position: DVec3::new(drum.x, load_y, drum.z),
            velocity: DVec3::new(0.0, load_vy, 0.0),
            mass,
            radius: 0.2,
            is_timber: false,
        });
        let out = mw.step(&c, |_, _| None);
        let fy: f64 = out
            .reactions
            .iter()
            .filter(|r| r.entity == 99)
            .map(|r| r.force.y)
            .sum();
        load_vy += (fy / mass - 9.806_65) * dt;
        load_y += load_vy * dt;
        if load_y < 0.0 {
            load_y = 0.0;
            load_vy = 0.0;
        }
    }
    mw.toggle_brake(winch);
    let (settle_y, rope0) = (load_y, mw.part(winch).unwrap().rope_out);
    // Crank −1 winds the mate drum in (ω2 > 0 → ΔL < 0 through the mesh);
    // ratio sampled mid-run, before the rope end-stop locks the drum.
    let mut work_in = 0.0f64;
    let mut ratio_sample = (0.0f64, 0.0f64);
    for tick in 0..240 {
        let w1 = mw.part(a1).unwrap().speed;
        work_in += crank_torque(0.35, w1, -1.0) * w1 * dt;
        if tick == 15 {
            ratio_sample = (w1, mw.part(a2).unwrap().speed);
        }
        let mut c = ctx(dt);
        c.cranks.push((crank, -1.0));
        c.bodies.push(BodyProbe {
            entity: 99,
            node: 0,
            position: DVec3::new(drum.x, load_y, drum.z),
            velocity: DVec3::new(0.0, load_vy, 0.0),
            mass,
            radius: 0.2,
            is_timber: false,
        });
        let out = mw.step(&c, |_, _| None);
        let fy: f64 = out
            .reactions
            .iter()
            .filter(|r| r.entity == 99)
            .map(|r| r.force.y)
            .sum();
        load_vy += (fy / mass - 9.806_65) * dt;
        load_y += load_vy * dt;
        if load_y < 0.0 {
            load_y = 0.0;
            load_vy = 0.0;
        }
        let _ = tick;
    }
    let (w1, w2) = ratio_sample;
    assert!(
        w1.abs() > 0.5 && (w2 + 2.0 * w1).abs() < 0.2 * w1.abs(),
        "power crosses the measured mesh at -2x: w1={w1} w2={w2}"
    );
    let rope_f = mw.part(winch).unwrap().rope_out;
    let rise = load_y - settle_y;
    assert!(rise > 0.03, "load rises through the mesh: y={load_y:.2}");
    assert!(rope_f < rope0 - 0.03, "rope winds in: {rope0:.2} -> {rope_f:.2}");
    assert!(
        (rise - (rope0 - rope_f)).abs() < 0.06,
        "motion ledger: rise {rise:.3} vs rope taken in {:.3}",
        rope0 - rope_f
    );
    let pe_gain = mass * 9.806_65 * rise;
    assert!(
        pe_gain <= work_in.max(0.0) + 1.0,
        "energy ledger: PE gain {pe_gain:.1} J within crank work {work_in:.1} J (+1 J KE slack)"
    );
    assert!(work_in > 0.0, "the crank did positive work: {work_in:.1} J");
}
