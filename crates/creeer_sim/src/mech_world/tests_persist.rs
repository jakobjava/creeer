use super::*;
use creeer_math::glam::DVec3;

fn ctx(dt: f64) -> StepContext {
    StepContext {
        dt,
        gravity: DVec3::new(0.0, -9.806_65, 0.0),
        wind: DVec3::ZERO,
        air_density: 1.225,
        sea_radius: 0.0,
        cranks: Vec::new(),
        bodies: Vec::new(),
    }
}

#[test]
fn snapshot_restores_parts_belts_and_fresh_ids() {
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    let p1 = mw
        .attach_to_axle(a1, MechKind::Pulley { radius: 0.2 }, 0.2)
        .unwrap();
    let a2 = mw.mount_axle(
        MountHost::World,
        DVec3::new(1.0, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.8,
    );
    let p2 = mw
        .attach_to_axle(a2, MechKind::Pulley { radius: 0.2 }, 0.0)
        .unwrap();
    mw.link_belt(p1, p2, 300.0, 0.45).unwrap();
    let (parts, belts, next_id, next_belt, revision) = mw.snapshot();
    assert_eq!(parts.len(), 4);
    assert_eq!(belts.len(), 1);
    let mut restored = MechWorld::new();
    restored.restore(parts, belts, next_id, next_belt, revision);
    assert_eq!(restored.parts().count(), 4);
    assert_eq!(restored.belts().count(), 1);
    assert_eq!(restored.revision, revision);
    // The restored world steps (islands rebuild) and never reissues an id.
    let c = ctx(1.0 / 60.0);
    restored.step(&c, |_| None);
    let fresh = restored.mount_axle(
        MountHost::World,
        DVec3::new(3.0, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.6,
    );
    assert!(
        fresh > 4,
        "fresh id {fresh} continued past the restored parts"
    );
    // A save that under-reports its next id still cannot collide.
    let (parts, belts, _, _, revision) = mw.snapshot();
    let mut repaired = MechWorld::new();
    repaired.restore(parts, belts, 1, 1, revision);
    let fresh = repaired.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.6);
    assert!(fresh > 4, "id {fresh} was raised past the restored parts");
}

#[test]
fn saw_kerf_is_kept_in_the_physical_range_for_steel_blades() {
    let mut mw = MechWorld::new();
    let axle = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    let thin = mw
        .attach_to_axle(
            axle,
            MechKind::Saw {
                radius: 0.28,
                kerf: 0.0001,
            },
            0.0,
        )
        .unwrap();
    let wide = mw
        .attach_to_axle(
            axle,
            MechKind::Saw {
                radius: 0.28,
                kerf: 0.05,
            },
            0.1,
        )
        .unwrap();
    let kerf_of = |id| match mw.part(id).unwrap().kind {
        MechKind::Saw { kerf, .. } => kerf,
        other => panic!("expected a saw, got {other:?}"),
    };
    assert_eq!(kerf_of(thin), 0.0015);
    assert_eq!(kerf_of(wide), 0.008);
}
