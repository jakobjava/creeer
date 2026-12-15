//! Audit-mech findings continued: m4 winch hooked joint, m5 per-part gravity,
//! M3 large-island worst tick.
use super::tests::ctx;
use super::*;
use creeer_math::glam::DVec3;
use std::time::Instant;

/// m4 (sim level; see the ADR for why not the server harness): a winch hooked
/// to a beam's far joint measures rope_out to that joint and pulls there, not
/// at node 0. The hook carries `(entity, node)` and the probe answers for
/// that node, so the reaction lands at the hooked end of the beam.
#[test]
fn winch_hook_uses_hooked_joint_not_node0() {
    let mut mw = MechWorld::new();
    let axle = mw.mount_axle(
        MountHost::World,
        DVec3::new(0.0, 2.0, 0.0),
        DVec3::Z,
        0.04,
        0.6,
    );
    let winch = mw
        .attach_to_axle(
            axle,
            MechKind::Winch {
                radius: 0.12,
                max_rope: 8.0,
            },
            0.0,
        )
        .unwrap();
    mw.refresh_poses(&|_, _| None::<HostPose>);
    let drum = mw.part(winch).unwrap().world_pos;
    // Far joint of a 6 m beam (entity 55), drum 2 m above it.
    let far = DVec3::new(6.0, 0.0, 0.0);
    assert!(
        mw.hook_winch(winch, Some((55, 4, far))),
        "hook at the far joint reaches"
    );
    let want_rope = (far - drum).length();
    let rope_out = mw.part(winch).unwrap().rope_out;
    assert!(
        (rope_out - want_rope).abs() < 0.05,
        "rope_out {rope_out:.3} m should be drum→far-joint {want_rope:.3} m"
    );
    // The far joint gives a little: the probe answers for node 4, 0.4 m
    // farther along the rope, so the rope goes taut at the hooked joint.
    let far_now = far + (far - drum).normalize() * 0.4;
    let mut c = ctx(1.0 / 60.0);
    c.bodies.push(BodyProbe {
        entity: 55,
        node: 4,
        position: far_now,
        velocity: DVec3::ZERO,
        mass: 80.0,
        radius: 0.2,
        is_timber: true,
    });
    let out = mw.step(&c, |_, _| None::<HostPose>);
    let reaction = out
        .reactions
        .iter()
        .find(|r| r.entity == 55)
        .expect("rope tension reacts on the hooked load");
    assert!(
        (reaction.at - far_now).length() < 0.01,
        "tension acts at the hooked joint {far_now}, got {}",
        reaction.at
    );
    assert!(
        mw.part(winch).unwrap().tension > 0.0,
        "taut rope carries tension"
    );
}

/// m5: two cams 90° apart on the planet strike along their own local down.
/// Cam B's local down is −X while the shared context gravity is −Y (cam A's
/// down): B's strike must still point along −X once per-part gravity arrives.
#[test]
fn distant_machine_uses_local_gravity() {
    let mut mw = MechWorld::new();
    let mut cams = Vec::new();
    for (x, _down) in [(0.0f64, DVec3::NEG_Y), (10.0, DVec3::NEG_X)] {
        let axle = mw.mount_axle(
            MountHost::World,
            DVec3::new(x, 1.0, 0.0),
            DVec3::Z,
            0.05,
            0.6,
        );
        let cam = mw
            .attach_to_axle(
                axle,
                MechKind::Cam {
                    lift: 0.35,
                    hammer_mass: 12.0,
                    arm_len: 0.7,
                    head_material: "steel_hardened".into(),
                },
                0.0,
            )
            .unwrap();
        let crank = mw
            .attach_to_axle(axle, MechKind::Crank { arm_radius: 0.30 }, 0.25)
            .unwrap();
        cams.push((cam, crank));
    }
    let mut c = ctx(1.0 / 60.0);
    for &(_, crank) in &cams {
        c.cranks.push((crank, 1.0));
    }
    // Per-part gravity samples at each machine's own pose (the fix's API):
    // cam A down −Y (also the context default), cam B down −X.
    let g = 9.806_65;
    c.part_gravity = vec![
        (cams[0].0, DVec3::new(0.0, -g, 0.0)),
        (cams[1].0, DVec3::new(-g, 0.0, 0.0)),
    ];
    // Bodies under both anvils (generous radius: the strike is emitted either
    // way; the direction is what is pinned).
    for (entity, x) in [(90u32, 0.0f64), (91, 10.0)] {
        c.bodies.push(BodyProbe {
            entity,
            node: 0,
            position: DVec3::new(x, 0.3, 0.0),
            velocity: DVec3::ZERO,
            mass: 10.0,
            radius: 1.2,
            is_timber: false,
        });
    }
    let downs = [DVec3::NEG_Y, DVec3::NEG_X];
    let mut seen: Vec<Option<f64>> = vec![None, None];
    for _ in 0..600 {
        let out = mw.step(&c, |_, _| None::<HostPose>);
        for s in &out.strikes {
            for (i, &(cam, _)) in cams.iter().enumerate() {
                if s.cam_id == cam && seen[i].is_none() {
                    seen[i] = Some(s.impulse.normalize().dot(downs[i]));
                }
            }
        }
        if seen.iter().all(Option::is_some) {
            break;
        }
    }
    for (i, dot) in seen.iter().enumerate() {
        assert!(
            dot.is_some_and(|d| d > 0.999),
            "cam {i} strike along its local down: dot={dot:?}"
        );
    }
}

/// A gear chain of `n` world axles in one island (12T/12T at 0.24 m centres),
/// cranked at its head, stepped to steady state.
pub(super) fn gear_chain(n: usize) -> (MechWorld, MechId) {
    let mut mw = MechWorld::new();
    let mut first = None;
    for i in 0..n {
        let axle = mw.mount_axle(
            MountHost::World,
            DVec3::new(0.24 * i as f64, 0.0, 0.0),
            DVec3::Z,
            0.04,
            0.8,
        );
        mw.attach_to_axle(
            axle,
            MechKind::Gear {
                radius: 0.12,
                teeth: 12,
            },
            0.0,
        )
        .unwrap();
        if first.is_none() {
            first = Some(axle);
        }
    }
    let first = first.unwrap();
    let crank = mw
        .attach_to_axle(first, MechKind::Crank { arm_radius: 0.30 }, 0.3)
        .unwrap();
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    // Spin up and settle: during spin-up the active set keeps flipping grips
    // (and refactorising); the budget cases below measure the settled machine.
    for _ in 0..360 {
        mw.step(&c, |_, _| None::<HostPose>);
    }
    (mw, crank)
}

/// M3 (round-1 deterministic pins): the asserts are island-build *counts*,
/// not wall clock. (a) Mounting one unrelated axle rebuilds ≤1 island (its
/// own); the big island is reused — count-pinned at every mount. (b) A
/// grip-flip (brake toggle) rebuilds 0 islands at 100 and at 200 axles —
/// count-scaling flat, where the round-0 wall-clock ratio assert sat on
/// timing noise (reviewer full-suite 8.08 vs 5.06 solo). Timings are still
/// measured and printed honestly (worst-of-5 mount ticks, best flip tick):
/// mount ticks that coincide with a grip-flip refactor of the big island
/// pay case (b)'s dense-refactor cost, which remains the STOPped residual
/// in the ADR — never masked by best-of sampling.
#[test]
fn large_island_rebuild_stays_in_tick_budget() {
    // (a) Unrelated mounts beside a settled 200-axle island.
    let (mut mw, crank) = gear_chain(200);
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    mw.step(&c, |_, _| None::<HostPose>);
    let mut samples = Vec::new();
    for k in 0..5 {
        mw.mount_axle(
            MountHost::World,
            DVec3::new(500.0 + 50.0 * k as f64, 500.0, 0.0),
            DVec3::Z,
            0.04,
            0.8,
        );
        let builds_before = mw.island_builds;
        let started = Instant::now();
        mw.step(&c, |_, _| None::<HostPose>);
        samples.push(started.elapsed().as_secs_f64() * 1e3);
        assert!(
            mw.island_builds - builds_before <= 1,
            "M3 (a): unrelated mount built {} islands (want ≤1: only its own, \
             the 200-axle island reused)",
            mw.island_builds - builds_before
        );
    }
    let worst_a = samples.iter().copied().reduce(f64::max).unwrap();
    eprintln!(
        "M3 (a) worst-of-5 unrelated-mount ms over 200-axle island: {samples:?} \
         worst={worst_a:.2} (refactor ticks are case (b); builds pinned ≤1)"
    );

    // (b) Grip-flip (brake toggle on the head axle): rebuild counts flat in
    // N; timings reported for the ADR residual, not asserted.
    let flip_ms = |n: usize| -> f64 {
        let (mut w, crank) = gear_chain(n);
        let mut c = ctx(1.0 / 60.0);
        c.cranks.push((crank, 1.0));
        w.step(&c, |_, _| None::<HostPose>);
        let mut best = f64::INFINITY;
        for _ in 0..3 {
            w.toggle_brake(crank);
            let builds_before = w.island_builds;
            let started = Instant::now();
            w.step(&c, |_, _| None::<HostPose>);
            assert_eq!(
                w.island_builds - builds_before,
                0,
                "M3 (b): grip flip rebuilt {} islands at n={n} (want 0)",
                w.island_builds - builds_before
            );
            best = best.min(started.elapsed().as_secs_f64() * 1e3);
            w.toggle_brake(crank);
            w.step(&c, |_, _| None::<HostPose>);
        }
        best
    };
    let t100 = flip_ms(100);
    let t200 = flip_ms(200);
    eprintln!(
        "M3 (b) grip-flip step (reported, residual in ADR): 100 axles {t100:.3} ms, \
         200 axles {t200:.3} ms, ratio {:.2}",
        t200 / t100
    );
}
