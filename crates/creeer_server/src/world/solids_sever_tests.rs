//! ADR-0059 server test: the structural tick's severances commit through
//! `commit_solid` — the entity splits under load alone, holders of the
//! severed load are dropped, and mass is conserved.

use super::carry::{Carry, Plan};
use super::*;
use creeer_sim::solid::{FaceSurface, STEM_GEN, SolidBase, SolidBody, SolidCut, StemRing};

#[test]
fn sever_by_load_commit_splits_the_entity_and_drops_holders() {
    let mut w = super::tests::world();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    // The sim sever-by-load geometry: 3-ring spruce stem notched at its
    // bonded interface until only the hinge remnant carries the ring.
    let mut solid = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -1.0),
                    radius: 0.15,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.0),
                    radius: 0.15,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 1.0),
                    radius: 0.15,
                },
            ],
            sides: 12,
            bark: true,
            r#gen: STEM_GEN,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    assert!(
        solid
            .apply(SolidCut::Wedge {
                point: DVec3::new(0.15, 0.0, 0.0),
                into: DVec3::NEG_X,
                edge: DVec3::Y,
                depth: 0.26,
                half_angle: std::f64::consts::FRAC_PI_6,
                half_width: 0.30,
                surface: FaceSurface::CutWood,
            })
            .changed
    );
    let mass_before = solid.mass();
    let body = super::solids::body_for_solid(
        &solid,
        feet + up * 0.5,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
    .expect("solid body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);
    // A holder gripping the load: committing a split must drop them.
    let ada = w.avatar_of("ada");
    w.carrying.insert(
        ada,
        Carry {
            load: id,
            node: 0,
            grip: DVec3::ZERO,
            turn: creeer_math::glam::DQuat::IDENTITY,
            ahead: 0.0,
            facing: up,
            faces: DVec3::ZERO,
            waits: 0,
            taken: DVec3::ZERO,
            spin: 0.0,
            one_hand: true,
            tool: false,
            lift: None,
            input: None,
            steady: None,
            plan: Plan {
                at: DVec3::ZERO,
                velocity: DVec3::ZERO,
                turn: creeer_math::glam::DQuat::IDENTITY,
                spin: DVec3::ZERO,
                there: false,
            },
            pull: DVec3::ZERO,
            torn: 0,
            reach: f64::INFINITY,
            rest_share: 0.0,
            told: None,
        },
    );
    // A light load severs nothing and commits nothing.
    assert_eq!(
        w.commit_structural_severances(id, 10.0, DVec3::new(0.252, 0.0, 0.0), DVec3::Z),
        0,
        "10 N cannot fail a hinge strip"
    );
    assert!(w.carrying.contains_key(&ada), "still held");
    // The ADR-0047 load (5.93 kN at 0.252 m eccentricity) splits it.
    let spawned =
        w.commit_structural_severances(id, 5_930.0, DVec3::new(0.252, 0.0, 0.0), DVec3::Z);
    assert_eq!(spawned, 2, "severed stem commits as two fragments");
    assert!(
        !w.solids.bodies.contains_key(&id),
        "the parent entity is gone"
    );
    assert_eq!(w.solids.bodies.len(), 2, "two fragment solids remain");
    assert!(
        !w.carrying.contains_key(&ada),
        "holder of the severed load let go"
    );
    let mass_after: f64 = w.solids.bodies.values().map(SolidBody::mass).sum();
    assert!(
        (mass_after - mass_before).abs() < 1e-9,
        "mass conserved: {mass_after} vs {mass_before}"
    );
}
