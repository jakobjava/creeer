//! Measured (made-solid) gears mount by measurement, not by name (research
//! g3-drafting-jig §3.5/§4 step 8): derivation reads pitch radius, teeth, bore
//! and inertia off the solid's own cells in its bore frame; the drivetrain then
//! runs on those numbers through the ordinary mesh rule.
//!
//! The gear solids here are authored cell by cell in the bore frame (rim
//! sectors between bore and root, trapezoid teeth between root and tip) —
//! test staging for a gear a player made by hand, never a shipped spawn path.

use super::gear_link::GearMeasureCache;
use super::gear_measure::measure_gear;
use super::gear_mount::MeasuredMountError;
use super::tests::ctx;
use super::*;
use crate::solid::{ConvexCell, ConvexFace, FaceSurface, SolidBody};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use std::time::Instant;

/// One convex prism cell: a CCW polygon in the XY plane extruded along Z from
/// `z0` to `z1` (the bore-frame disc plane).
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
        let normal = e1.cross(e2).normalize_or_zero();
        faces.push(face(normal, vec![k, next, n + next, n + k]));
    }
    ConvexCell::from_mesh(vertices, faces).expect("authored prism cell is convex")
}

fn polar(r: f64, a: f64) -> (f64, f64) {
    (r * det::cos(a), r * det::sin(a))
}

/// A gear-shaped solid in its bore frame: bore radius `bore`, root/tip radii
/// `root`/`tip`, `teeth` trapezoid teeth (one omitted when `missing`), rim
/// split into `rim_sub` sectors per tooth pitch so cell counts can be staged.
fn authored_gear(
    bore: f64,
    root: f64,
    tip: f64,
    teeth: usize,
    missing: Option<usize>,
    rim_sub: usize,
) -> SolidBody {
    let half_t = 0.025;
    let pitch_a = std::f64::consts::TAU / teeth as f64;
    let mut cells = Vec::new();
    for i in 0..teeth * rim_sub {
        let a0 = pitch_a * i as f64 / rim_sub as f64;
        let a1 = pitch_a * (i as f64 + 1.0) / rim_sub as f64;
        cells.push(prism_cell(
            &[
                polar(bore, a0),
                polar(root, a0),
                polar(root, a1),
                polar(bore, a1),
            ],
            -half_t,
            half_t,
        ));
    }
    for i in 0..teeth {
        if missing == Some(i) {
            continue;
        }
        let c = pitch_a * i as f64 + 0.5 * pitch_a;
        let wr = 0.22 * pitch_a;
        let wt = 0.13 * pitch_a;
        cells.push(prism_cell(
            &[
                polar(root, c - wr),
                polar(tip, c - wt),
                polar(tip, c + wt),
                polar(root, c + wr),
            ],
            -half_t,
            half_t,
        ));
    }
    SolidBody::from_cells(cells, "test_timber", 800.0, Some(DVec3::Z))
}

/// The standard staged gear: 12 teeth, bore 31 mm, root 103 mm, tip 137 mm
/// (pitch (103+137)/2 = 120 mm), 50 mm thick.
fn standard_gear() -> SolidBody {
    authored_gear(0.031, 0.103, 0.137, 12, None, 1)
}

#[test]
fn derivation_reads_teeth_pitch_bore_and_exact_inertia() {
    let solid = standard_gear();
    let m = measure_gear(&solid, DVec3::Z).expect("staged gear measures");
    assert_eq!(m.teeth, 12, "twelve tip lobes in the cells");
    assert!(
        (m.pitch_radius - 0.120).abs() <= 0.001,
        "pitch within 1 mm of authored 120 mm, got {}",
        m.pitch_radius
    );
    assert!(
        (m.bore_radius - 0.031).abs() <= 0.0005,
        "bore within 0.5 mm of authored 31 mm, got {}",
        m.bore_radius
    );
    // Missing one tooth: the mount still works and reports the true count.
    let short = authored_gear(0.031, 0.103, 0.137, 12, Some(0), 1);
    let m11 = measure_gear(&short, DVec3::Z).expect("tooth-short gear measures");
    assert_eq!(m11.teeth, 11, "the missing tooth is missing in the count");
    // Mass and bore-axis inertia are the cells' exact values, not disc maths.
    let (mass, centroid, inertia) = solid.mass_properties();
    assert!((m.mass - mass).abs() <= 1e-9 * mass, "mass is cell-exact");
    let axis = DVec3::Z;
    let d2 = {
        let rel = centroid - m.bore_centre;
        rel.dot(rel) - rel.dot(axis).powi(2)
    };
    let want = axis.dot(inertia * axis) + mass * d2.max(0.0);
    assert!(
        (m.inertia_bore - want).abs() <= 1e-9 * want.max(1e-12),
        "bore inertia is the exact tensor about the bore axis: {} vs {want}",
        m.inertia_bore
    );
    // A plain slab has no bore and no lobes: refused honestly, no numbers.
    let slab = SolidBody::from_cells(
        vec![
            crate::solid::shapes::cell_box(
                DVec3::ZERO,
                DVec3::new(0.15, 0.15, 0.026),
                FaceSurface::CutWood,
            )
            .unwrap(),
        ],
        "test_timber",
        800.0,
        Some(DVec3::Z),
    );
    assert!(
        measure_gear(&slab, DVec3::Z).is_err(),
        "a slab is not a gear and must not measure as one"
    );
    // A disc with a bore but no teeth is not a gear either.
    let disc = authored_gear(0.031, 0.12, 0.12, 12, None, 1);
    assert!(
        measure_gear(&disc, DVec3::Z).is_err(),
        "a toothless disc has no lobes to mesh with"
    );
}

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

#[test]
fn derivation_is_cached_by_revision_and_refresh_tracks_a_recut() {
    let solid = standard_gear();
    let mut cache = GearMeasureCache::default();
    let m1 = cache.measure(77, &solid, DVec3::Z).unwrap();
    let m2 = cache.measure(77, &solid, DVec3::Z).unwrap();
    assert_eq!(m1, m2);
    assert_eq!(cache.derivations(), 1, "same revision derives once");
    // A recut that removes a tooth revises the solid: re-derive, new numbers.
    let mut recut = authored_gear(0.031, 0.103, 0.137, 12, Some(0), 1);
    recut.revision = solid.revision + 1;
    let m3 = cache.measure(77, &recut, DVec3::Z).unwrap();
    assert_eq!(cache.derivations(), 2, "changed revision re-derives");
    assert_eq!(m3.teeth, 11);
    // Mounted, then refreshed with the recut numbers: the part follows.
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.030, 0.8);
    let gear = mw
        .mount_measured_gear(a1, &m1, 77, solid.revision, 0.0, 0.0)
        .unwrap();
    assert!(mw.refresh_measured_gear(gear, &m3, recut.revision));
    let MechKind::Gear { teeth, .. } = mw.part(gear).unwrap().kind else {
        panic!("still a gear part");
    };
    assert_eq!(teeth, 11, "measured teeth follow the recut cells");
    let link = mw.measured_link(gear).expect("link kept");
    assert_eq!(link.revision, recut.revision);
}

#[test]
fn derivation_of_a_many_cell_gear_is_fast() {
    // ~300 cells: 288 rim sectors + 12 teeth, the mid-carve worst case shape.
    let solid = authored_gear(0.031, 0.103, 0.137, 12, None, 24);
    assert!(
        solid.cells().len() >= 290,
        "staged cell count: {}",
        solid.cells().len()
    );
    let t0 = Instant::now();
    let m = measure_gear(&solid, DVec3::Z).unwrap();
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    eprintln!(
        "measured derivation of {} cells: {ms:.3} ms",
        solid.cells().len()
    );
    assert_eq!(m.teeth, 12);
    assert!(
        ms < 5.0,
        "one derivation inside the tick budget: {ms:.3} ms"
    );
}

#[test]
fn measured_link_pose_puts_the_bore_on_the_shaft_at_any_angle() {
    // The pose the server drives the solid body to: bore centre on the shaft
    // position, bore axis on the shaft axis, for every spin angle.
    let solid = standard_gear();
    let m = measure_gear(&solid, DVec3::Z).unwrap();
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(
        MountHost::World,
        DVec3::new(1.0, 2.0, 0.0),
        DVec3::Z,
        0.030,
        0.8,
    );
    let gear = mw
        .mount_measured_gear(a1, &m, 77, solid.revision, 0.0, 0.7)
        .unwrap();
    let link = mw.measured_link(gear).unwrap();
    let part = mw.part(gear).unwrap().clone();
    for angle in [0.0, 0.7, 2.9, 6.1] {
        let (pos, turn) = link.pose(part.world_pos, part.world_axis, angle);
        let bore_world = pos + turn * m.bore_centre;
        assert!(
            (bore_world - part.world_pos).length() < 1e-9,
            "bore centre rides the shaft at angle {angle}"
        );
        let axis_world = turn * link.bore_axis;
        assert!(
            axis_world.dot(part.world_axis).abs() > 1.0 - 1e-12,
            "bore axis is the shaft axis at angle {angle}"
        );
        assert!(turn.length() > 0.0 && (turn * DVec3::Z).length() > 0.0);
        let _ = DQuat::IDENTITY;
    }
}
