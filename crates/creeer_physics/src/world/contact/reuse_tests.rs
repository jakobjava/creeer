//! The narrowphase's scratch buffers are reused across pairs; a call with fresh buffers per
//! call (the old allocation pattern) must give the same contacts bit for bit.

use super::super::hull::Hull;
use super::super::hull_narrow::{hull_plane, sphere_hull};
use super::super::hull_sat::hull_hull;
use super::super::narrow::{shapes, with_static};
use super::super::sat::box_box;
use super::super::shape::{Pose, RawContact, Shape, StaticShape};
use crate::world::scratch::set_fresh;
use creeer_math::glam::{DQuat, DVec3};
use std::sync::Arc;

fn pose(at: DVec3, turn: f64) -> Pose {
    Pose {
        position: at,
        rotation: DQuat::from_axis_angle(DVec3::new(0.3, 0.8, 0.5).normalize(), turn),
    }
}

fn bits(v: DVec3) -> (u64, u64, u64) {
    (v.x.to_bits(), v.y.to_bits(), v.z.to_bits())
}

fn same(a: &[RawContact], b: &[RawContact]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            bits(x.point_a) == bits(y.point_a)
                && bits(x.point_b) == bits(y.point_b)
                && bits(x.normal) == bits(y.normal)
                && x.radius_a.to_bits() == y.radius_a.to_bits()
                && x.radius_b.to_bits() == y.radius_b.to_bits()
                && x.features == y.features
                && x.patch == y.patch
                && x.follows == y.follows
        })
}

fn many_faced() -> Hull {
    let mut points = Vec::new();
    for k in 0..40 {
        let a = k as f64 * 2.0 * std::f64::consts::PI / 40.0;
        let (s, c) = creeer_math::det::sin_cos(a);
        points.push(DVec3::new(c * 0.5, -1.0, s * 0.5));
        points.push(DVec3::new(c * 0.5, 1.0, s * 0.5));
    }
    Hull::new(&points).expect("a cylinder").0
}

#[test]
fn reused_scratch_matches_fresh_buffers_bit_for_bit() {
    let box_a = Shape::Box {
        half: DVec3::new(0.3, 0.2, 0.11),
    };
    let box_b = Shape::Box {
        half: DVec3::new(0.25, 0.15, 0.2),
    };
    let hull_a = Shape::Hull(Arc::new(Hull::cuboid(DVec3::new(0.4, 0.1, 0.3))));
    let cyl = Shape::Hull(Arc::new(many_faced()));
    let ball = Shape::Sphere { radius: 0.2 };
    let kinds = [box_a, box_b, hull_a, cyl, ball];
    let plane = StaticShape::Plane {
        normal: DVec3::Y,
        offset: 0.0,
    };
    let cyl_arc = Arc::new(many_faced());
    let mut checked = 0;
    for i in 0..5 {
        for j in 0..5 {
            for turn in [0.0, 0.7, 2.1, -1.3] {
                let pa = pose(DVec3::new(0.1 * i as f64, 0.05 * j as f64, 0.02), turn);
                let pb = pose(DVec3::new(0.13, 0.04, 0.07), turn * 0.9 + 0.3);
                let margin = 0.01;
                let reused = shapes((pa, &kinds[i]), (pb, &kinds[j]), margin);
                set_fresh(true);
                let fresh = shapes((pa, &kinds[i]), (pb, &kinds[j]), margin);
                set_fresh(false);
                assert!(same(&reused, &fresh), "pair {i} {j} turn {turn}");
                checked += 1;
            }
        }
    }
    let ha = Hull::cuboid(DVec3::new(0.4, 0.1, 0.3));
    let hb = many_faced();
    for turn in [0.0, 0.7, 2.1] {
        let pa = pose(DVec3::ZERO, turn);
        let pb = pose(DVec3::new(0.05, 0.02, 0.03), turn * 0.5);
        let reused = hull_hull(pa, &ha, pb, &hb, 0.01);
        set_fresh(true);
        let fresh = hull_hull(pa, &ha, pb, &hb, 0.01);
        set_fresh(false);
        assert!(same(&reused, &fresh));
        let reused = box_box(
            pa,
            DVec3::new(0.3, 0.2, 0.1),
            pb,
            DVec3::new(0.2, 0.25, 0.15),
            0.01,
        );
        set_fresh(true);
        let fresh = box_box(
            pa,
            DVec3::new(0.3, 0.2, 0.1),
            pb,
            DVec3::new(0.2, 0.25, 0.15),
            0.01,
        );
        set_fresh(false);
        assert!(same(&reused, &fresh));
        let reused = sphere_hull(DVec3::new(0.0, 0.3, 0.0), 0.2, pb, &hb, 0.01);
        set_fresh(true);
        let fresh = sphere_hull(DVec3::new(0.0, 0.3, 0.0), 0.2, pb, &hb, 0.01);
        set_fresh(false);
        assert!(same(&reused, &fresh));
        let reused = hull_plane(pa, &ha, DVec3::Y, 0.0, 0.01);
        set_fresh(true);
        let fresh = hull_plane(pa, &ha, DVec3::Y, 0.0, 0.01);
        set_fresh(false);
        assert!(same(&reused, &fresh));
        let reused = with_static((pa, &Shape::Hull(cyl_arc.clone())), &plane, 0.01);
        set_fresh(true);
        let fresh = with_static((pa, &Shape::Hull(cyl_arc.clone())), &plane, 0.01);
        set_fresh(false);
        assert!(same(&reused, &fresh));
        checked += 6;
    }
    assert!(checked > 40);
}
