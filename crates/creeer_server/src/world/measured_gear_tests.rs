//! Measured gear mounting in the server world (research §3.5): a made gear
//! solid mounts on a shaft by measurement, its body rides the shaft pose,
//! a bore misfit is refused with the solid left loose, and a recut while
//! mounted re-measures. Gear solids are authored cell by cell in the bore
//! frame — test staging, never a shipped spawn path.

use super::ServerWorld;
use super::solids::body_for_solid;
use super::tests::world;
use super::trees_tests::put;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::message::{MechCommand, MechSpec};
use creeer_sim::solid::{ConvexCell, ConvexFace, FaceSurface, SolidBody};

fn prism_cell(points: &[(f64, f64)], z0: f64, z1: f64) -> ConvexCell {
    let n = points.len();
    let mut vertices: Vec<DVec3> = points.iter().map(|&(x, y)| DVec3::new(x, y, z0)).collect();
    vertices.extend(points.iter().map(|&(x, y)| DVec3::new(x, y, z1)));
    let face = |normal: DVec3, ring: Vec<usize>| ConvexFace {
        normal,
        offset: normal.dot(vertices[ring[0]]),
        ring,
        surface: FaceSurface::CutWood,
    };
    let mut faces = vec![
        face(DVec3::NEG_Z, (0..n).rev().collect()),
        face(DVec3::Z, (n..2 * n).collect()),
    ];
    for k in 0..n {
        let next = (k + 1) % n;
        let e1 = vertices[next] - vertices[k];
        let e2 = vertices[n + next] - vertices[k];
        faces.push(face(
            e1.cross(e2).normalize_or_zero(),
            vec![k, next, n + next, n + k],
        ));
    }
    ConvexCell::from_mesh(vertices, faces).expect("authored prism cell")
}

/// A gear solid in its bore frame: bore `bore`, root 103 mm, tip 137 mm,
/// twelve teeth (tooth 0 omitted when `missing`).
pub(super) fn authored_gear(bore: f64, missing: bool) -> SolidBody {
    let (root, tip, teeth) = (0.103, 0.137, 12usize);
    let pitch_a = std::f64::consts::TAU / teeth as f64;
    let pol = |r: f64, a: f64| (r * creeer_math::det::cos(a), r * creeer_math::det::sin(a));
    let mut cells = Vec::new();
    for i in 0..teeth {
        let a0 = pitch_a * i as f64;
        let a1 = pitch_a * (i as f64 + 1.0);
        cells.push(prism_cell(
            &[pol(bore, a0), pol(root, a0), pol(root, a1), pol(bore, a1)],
            -0.025,
            0.025,
        ));
    }
    for i in 0..teeth {
        if missing && i == 0 {
            continue;
        }
        let c = pitch_a * i as f64 + 0.5 * pitch_a;
        cells.push(prism_cell(
            &[
                pol(root, c - 0.22 * pitch_a),
                pol(tip, c - 0.13 * pitch_a),
                pol(tip, c + 0.13 * pitch_a),
                pol(root, c + 0.22 * pitch_a),
            ],
            -0.025,
            0.025,
        ));
    }
    SolidBody::from_cells(cells, "spruce_c24", 500.0, Some(DVec3::Z))
}

/// Stages `solid` as a loose body near spawn and returns `(id, centre)`.
pub(super) fn staged_solid(w: &mut ServerWorld, solid: SolidBody) -> (EntityId, DVec3) {
    let up = w.spawn.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let centre = w.ground_under(w.spawn + east * 1.0) + up * 1.2;
    staged_solid_at(w, solid, centre)
}

/// Stages `solid` as a loose body at `centre` (identity turn).
pub(super) fn staged_solid_at(
    w: &mut ServerWorld,
    solid: SolidBody,
    centre: DVec3,
) -> (EntityId, DVec3) {
    let body = body_for_solid(&solid, centre, DQuat::IDENTITY, w.items.densities.as_ref())
        .expect("gear body");
    let id = w.add_unlifted(body);
    w.solids.bodies.insert(id, solid);
    (id, centre)
}

pub(super) fn mount_axle(w: &mut ServerWorld, at: DVec3, shaft_radius: f64) -> u32 {
    w.apply_mech(
        &MechCommand::MountAxle {
            host: None,
            at,
            axis: DVec3::Z,
            radius: shaft_radius,
            length: 0.8,
        },
        None,
    )
    .unwrap();
    w.mech_view()
        .parts
        .iter()
        .map(|p| p.id)
        .max()
        .expect("axle mounted")
}

pub(super) fn gear_part(w: &ServerWorld) -> Option<creeer_net::message::MechPartView> {
    w.mech_view()
        .parts
        .into_iter()
        .find(|p| matches!(p.spec, MechSpec::Gear { .. }))
}

#[test]
fn measured_gear_mounts_by_measurement_and_rides_its_shaft() {
    let mut w = world();
    w.creative = true;
    let (gear_id, centre) = staged_solid(&mut w, authored_gear(0.031, false));
    let axle = mount_axle(&mut w, centre, 0.030);
    w.apply_mech(
        &MechCommand::MountMeasuredGear {
            axle,
            solid: gear_id,
            along: 0.0,
        },
        None,
    )
    .expect("31 mm bore on a 30 mm shaft mounts");
    let view = gear_part(&w).expect("gear part exists");
    let MechSpec::Gear { radius, teeth } = view.spec else {
        panic!("gear spec");
    };
    assert_eq!(teeth, 12);
    assert!((radius - 0.120).abs() <= 0.001, "measured pitch: {radius}");
    assert_eq!(view.measured_solid, Some(gear_id));
    let i = w.index(gear_id).unwrap();
    assert!(
        w.world.bodies[i].shapes.is_empty(),
        "mounted: collision shapes rest, the drivetrain holds the gear"
    );
    // Crank the shaft: the solid body rides the spin, bore on the shaft.
    w.apply_mech(
        &MechCommand::Attach {
            axle,
            spec: MechSpec::Crank { arm_radius: 0.35 },
            along: -0.3,
        },
        None,
    )
    .unwrap();
    let crank = w
        .mech_view()
        .parts
        .iter()
        .find(|p| matches!(p.spec, MechSpec::Crank { .. }))
        .unwrap()
        .id;
    let ada = w.avatar_of("ada");
    put(&mut w, ada, centre);
    w.apply_mech(&MechCommand::Crank { crank, dir: 1 }, Some(ada))
        .unwrap();
    let before = w.world.bodies[i].structure.orientation[0];
    for _ in 0..90 {
        w.step();
    }
    let s = &w.world.bodies[w.index(gear_id).unwrap()].structure;
    let (pos, turn) = (s.position[0], s.orientation[0]);
    assert!(
        before.dot(turn).abs() < 0.999,
        "the solid body turned with its shaft"
    );
    let link = w.mech.world.measured_link(view.id).expect("link");
    let part = w.mech.world.part(view.id).unwrap().clone();
    assert!(
        (pos + turn * link.bore_centre - part.world_pos).length() < 1e-6,
        "bore centre stays on the shaft while spinning"
    );
    assert!(part.speed.abs() > 1.0, "shaft is turning: {}", part.speed);
}

#[test]
fn bore_misfit_refused_solid_stays_loose_matter() {
    let mut w = world();
    w.creative = true;
    // Bore 36 mm on a 30 mm shaft: 6 mm loose, past the 2 mm band.
    let (gear_id, centre) = staged_solid(&mut w, authored_gear(0.036, false));
    let axle = mount_axle(&mut w, centre, 0.030);
    let err = w
        .apply_mech(
            &MechCommand::MountMeasuredGear {
                axle,
                solid: gear_id,
                along: 0.0,
            },
            None,
        )
        .unwrap_err();
    assert!(err.contains("too loose"), "measured refusal travels: {err}");
    assert!(gear_part(&w).is_none(), "nothing mounted");
    assert!(
        w.solids.bodies.contains_key(&gear_id),
        "still ordinary matter"
    );
    let i = w.index(gear_id).unwrap();
    assert!(
        !w.world.bodies[i].shapes.is_empty(),
        "loose body keeps its collision shapes"
    );
    // A slab on the same shaft: no bore, refused as unmeasurable.
    let slab = SolidBody::from_cells(
        vec![
            creeer_sim::solid::shapes::cell_box(
                DVec3::ZERO,
                DVec3::new(0.15, 0.15, 0.026),
                FaceSurface::CutWood,
            )
            .unwrap(),
        ],
        "spruce_c24",
        500.0,
        Some(DVec3::Z),
    );
    let (slab_id, _) = staged_solid(&mut w, slab);
    let err = w
        .apply_mech(
            &MechCommand::MountMeasuredGear {
                axle,
                solid: slab_id,
                along: 0.0,
            },
            None,
        )
        .unwrap_err();
    assert!(
        err.contains("measure"),
        "slab refusal names the measure: {err}"
    );
    assert!(gear_part(&w).is_none(), "still nothing mounted");
}

#[test]
fn recut_while_mounted_remeasures_and_removal_lays_it_loose() {
    let mut w = world();
    w.creative = true;
    let (gear_id, centre) = staged_solid(&mut w, authored_gear(0.031, false));
    let axle = mount_axle(&mut w, centre, 0.030);
    w.apply_mech(
        &MechCommand::MountMeasuredGear {
            axle,
            solid: gear_id,
            along: 0.0,
        },
        None,
    )
    .unwrap();
    let gear_part_id = gear_part(&w).unwrap().id;
    // Unchanged revision: tick refresh must not re-derive (counter guard;
    // the comparison happens before any clone by construction).
    let derivations_at_mount = w.mech.gear_cache.derivations();
    for _ in 0..3 {
        w.step();
    }
    assert_eq!(
        w.mech.gear_cache.derivations(),
        derivations_at_mount,
        "unchanged revision derives nothing per tick"
    );
    // A recut removes a tooth (script-carved staging: the cells change and
    // the revision moves, exactly as a cutting pass would leave them).
    let mut recut = authored_gear(0.031, true);
    recut.revision = w.solids.bodies[&gear_id].revision + 1;
    w.solids.bodies.insert(gear_id, recut);
    for _ in 0..3 {
        w.step();
    }
    let view = gear_part(&w).expect("still mounted after the recut");
    let MechSpec::Gear { teeth, .. } = view.spec else {
        panic!("gear spec");
    };
    assert_eq!(teeth, 11, "the mount follows the recut cells");
    // Removal lays the gear back as loose matter at its shaft pose.
    w.apply_mech(
        &MechCommand::Remove {
            id: gear_part_id,
            is_belt: false,
        },
        None,
    )
    .unwrap();
    assert!(gear_part(&w).is_none(), "gear part gone");
    assert!(w.solids.bodies.contains_key(&gear_id), "the solid remains");
    let i = w.index(gear_id).unwrap();
    assert!(
        !w.world.bodies[i].shapes.is_empty(),
        "loose again: collision shapes restored"
    );
}
