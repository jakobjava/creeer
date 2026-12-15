//! Measured (made-solid) gears mount by measurement, not by name (research
//! g3-drafting-jig §3.5/§4 step 8): derivation reads pitch radius, teeth, bore
//! and inertia off the solid's own cells in its bore frame; the drivetrain then
//! runs on those numbers through the ordinary mesh rule.
//!
//! The gear solids here are authored cell by cell in the bore frame (rim
//! sectors between bore and root, trapezoid teeth between root and tip) —
//! test staging for a gear a player made by hand, never a shipped spawn path.

use super::gear_link::{FitBand, GearMeasureCache, fit_band_for};
use super::gear_measure::measure_gear;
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
pub(super) fn authored_gear(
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
/// The spruce C24 fit band (pack law) at a bore radius: the staged gears
/// are spruce, so their mounts are judged by spruce's band.
pub(super) fn spruce_band(bore_radius: f64) -> FitBand {
    use std::sync::OnceLock;
    static LAW: OnceLock<creeer_materials::MatterLaw> = OnceLock::new();
    let law = LAW.get_or_init(|| {
        crate::items::kit::Densities::from_data(&creeer_data::Data::base())
            .expect("base pack")
            .law("spruce_c24")
            .expect("spruce law")
    });
    fit_band_for(law, bore_radius)
}

pub(super) fn standard_gear() -> SolidBody {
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
        let along = rel.dot(axis);
        rel.dot(rel) - along * along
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
        .mount_measured_gear(
            a1,
            &m1,
            77,
            solid.revision,
            spruce_band(m1.bore_radius),
            0.0,
            0.0,
        )
        .unwrap();
    assert!(mw.refresh_measured_gear(gear, &m3, recut.revision, spruce_band(m3.bore_radius)));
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
fn cache_distinguishes_a_flipped_bore_axis() {
    // The same solid remounted flipped: the bore axis points the other way
    // and the measure must carry that sign, not the cached opposite axis.
    let solid = standard_gear();
    let mut cache = GearMeasureCache::default();
    let fwd = cache.measure(77, &solid, DVec3::Z).unwrap();
    assert!(fwd.bore_axis.z > 0.0);
    let flipped = cache.measure(77, &solid, DVec3::NEG_Z).unwrap();
    assert_eq!(cache.derivations(), 2, "flipped axis re-derives");
    assert!(
        flipped.bore_axis.z < 0.0,
        "the flipped measure carries the flipped axis: {}",
        flipped.bore_axis
    );
    assert!((flipped.pitch_radius - fwd.pitch_radius).abs() < 1e-12);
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
        .mount_measured_gear(
            a1,
            &m,
            77,
            solid.revision,
            spruce_band(m.bore_radius),
            0.0,
            0.7,
        )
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
