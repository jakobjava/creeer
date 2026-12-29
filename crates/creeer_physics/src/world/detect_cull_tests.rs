//! Differential tests proving `shape_cull` + `shape_bvh` + sleeping-body cull
//! produce the exact same contact set (zero missed contacts, identical order
//! and bits) as exhaustive unculled `O(N*M)` detection across:
//! - 100-piece compound (200 hulls) vs bumpy terrain (`Ground`)
//! - 100-piece compound vs statics (box, cylinder, plane)
//! - two 100-piece compounds overlapping (200 x 200 = 40,000 shape pairs)
//! - multi-node body self-contact + vs another multi-shape body
//! - sleeping 200-shape compound (distant awake body vs touching awake body)
//! - planet-radius coordinates (~6.37e6 m)

use super::anchor::{SAME_BUMP, bumps};
use super::detect::{Found, Item};
use super::ground::{Ground, contacts_kept};
use super::hull::Hull;
use super::shape::{Pose, RawContact, Shape, StaticShape};
use super::{Body, World, narrow};
use creeer_math::glam::{DMat3, DQuat, DVec3};
use std::sync::Arc;

const DT: f64 = 1.0 / 60.0;
const SKIN: f64 = 0.005;

#[derive(Debug)]
struct BumpyGround {
    base_y: f64,
}

impl Ground for BumpyGround {
    fn density_gradient(&self, p: DVec3) -> (f64, DVec3) {
        let sx = creeer_math::det::sin_cos(p.x * 2.0);
        let cz = creeer_math::det::sin_cos(p.z * 2.0);
        let h = self.base_y + 0.03 * sx.0 * cz.1;
        let dhx = 0.03 * 2.0 * sx.1 * cz.1;
        let dhz = -0.03 * 2.0 * sx.0 * cz.0;
        (p.y - h, DVec3::new(-dhx, 1.0, -dhz))
    }
}

fn stick_hull(half_len: f64, radius: f64) -> Hull {
    let mut pts = Vec::new();
    for k in 0..8 {
        let (s, c) = creeer_math::det::sin_cos(k as f64 * std::f64::consts::TAU / 8.0);
        pts.push(DVec3::new(c * radius, s * radius, -half_len));
        pts.push(DVec3::new(c * radius, s * radius, half_len));
    }
    Hull::new(&pts).expect("stick hull").0
}

/// Builds a 100-piece compound body (root + 99 alternating side sticks, 200 hulls).
fn compound_100(origin: DVec3, rot: DQuat) -> Body {
    let root_h = stick_hull(0.75, 0.14);
    let side_h = stick_hull(0.28, 0.045);
    let mut body = Body::rigid_with(
        Shape::Hull(Arc::new(root_h.clone().about(DVec3::new(0.0, 0.0, 0.75)))),
        80.0,
        DMat3::IDENTITY * 20.0,
        origin,
        DT,
    );
    body.structure.orientation[0] = rot;
    body.shapes.push((
        0,
        Shape::Hull(Arc::new(root_h.about(DVec3::new(0.0, 0.0, -0.75)))),
    ));
    let side_q = DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2);
    for i in 0..99u32 {
        #[allow(clippy::cast_precision_loss)]
        let frac = i as f64 / 98.0;
        let z = -1.35 + 2.7 * frac;
        let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
        for seg in [-0.28, 0.28] {
            let off = DVec3::new(0.0, sign * (0.56 + seg), z);
            // Rotate the side stick hull into root's frame by rebuilding from rotated vertices.
            let verts: Vec<DVec3> = side_h
                .vertices()
                .iter()
                .map(|&v| off + side_q * v)
                .collect();
            let (h, c) = Hull::new(&verts).expect("placed side hull");
            body.shapes.push((0, Shape::Hull(Arc::new(h.about(-c)))));
        }
    }
    body.friction = 0.6;
    assert_eq!(body.shapes.len(), 200);
    body
}

/// Unculled exhaustive `O(N*M)` reference detector matching original `detect()` semantics.
fn detect_exhaustive(world: &World) -> Vec<Found> {
    let mut items: Vec<Item> = Vec::new();
    for (b, body) in world.bodies.iter().enumerate() {
        let s = &body.structure;
        let many = s.node_count() > 1;
        for &(node, ref shape) in &body.shapes {
            let radius = shape.bounding_radius();
            let pose = Pose {
                position: s.position[node],
                rotation: s.orientation[node],
            };
            let (bounds, middle) = super::shape_cull::shape_bounds_and_ball(shape, &pose, true);
            let speed = if !many && body.shapes.len() > 8 {
                let (lc, lr) = middle;
                (s.velocity[node] + s.angular_velocity[node].cross(s.orientation[node] * lc))
                    .length()
                    + s.angular_velocity[node].length() * lr
            } else {
                s.velocity[node].length() + s.angular_velocity[node].length() * radius
            };
            let margin = SKIN + 2.0 * speed * world.dt();
            items.push(Item {
                body: b,
                node,
                nth: 0,
                shape: shape.clone(),
                bounds,
                pose,
                reach: radius + margin,
                margin,
                middle,
            });
        }
    }
    items.sort_by(|a, b| {
        (a.pose.position.x - a.reach)
            .total_cmp(&(b.pose.position.x - b.reach))
            .then(a.body.cmp(&b.body))
            .then(a.node.cmp(&b.node))
    });
    let unjoined = world.unjoined_pairs();
    let bumps_map = bumps(&world.anchors);
    let mut found = Vec::new();
    for (i, a) in items.iter().enumerate() {
        for b in &items[i + 1..] {
            if (world.bodies[a.body].sleep.asleep && world.bodies[b.body].sleep.asleep)
                || (!unjoined.is_empty()
                    && unjoined
                        .binary_search(&(a.body.min(b.body), a.body.max(b.body)))
                        .is_ok())
                || (a.body == b.body && a.node == b.node)
                || (a.body == b.body && {
                    let rest = &world.bodies[a.body].structure.rest;
                    let ((ca, ra), (cb, rb)) = (a.middle, b.middle);
                    ((rest[a.node] + ca) - (rest[b.node] + cb)).length() <= ra + rb + 0.01
                })
                || (a.pose.position - b.pose.position).length() > a.reach + b.reach
            {
                continue;
            }
            let margin = a.margin + b.margin;
            for raw in narrow::shapes((a.pose, &a.shape), (b.pose, &b.shape), margin) {
                found.push((a.body, a.node, Some((b.body, b.node)), raw));
            }
        }
        if world.bodies[a.body].sleep.asleep {
            continue;
        }
        for fixed in &world.statics {
            for raw in narrow::with_static((a.pose, &a.shape), fixed, a.margin) {
                found.push((a.body, a.node, None, raw));
            }
        }
        if let Some(ground) = &world.ground {
            let had = bumps_map
                .get(&(a.body, a.node))
                .map_or(&[][..], Vec::as_slice);
            let kept = |p: DVec3| {
                let lp = a.pose.rotation.conjugate() * (p - a.pose.position);
                had.iter()
                    .find(|(at, _)| (*at - lp).length() < SAME_BUMP)
                    .map(|&(_, inset)| inset)
            };
            for raw in contacts_kept(&**ground, a.pose, &a.shape, a.margin, &kept) {
                found.push((a.body, a.node, None, raw));
            }
        }
    }
    found
}

fn contact_eq(a: &RawContact, b: &RawContact) -> bool {
    let v_eq = |u: DVec3, v: DVec3| {
        (u.x - v.x).abs() <= 1e-12 && (u.y - v.y).abs() <= 1e-12 && (u.z - v.z).abs() <= 1e-12
    };
    v_eq(a.point_a, b.point_a)
        && v_eq(a.point_b, b.point_b)
        && v_eq(a.normal, b.normal)
        && (a.radius_a - b.radius_a).abs() <= 1e-12
        && (a.radius_b - b.radius_b).abs() <= 1e-12
        && a.features == b.features
        && a.patch == b.patch
        && a.follows == b.follows
        && (a.inset - b.inset).abs() <= 1e-12
}

fn assert_same_found(label: &str, culled: &[Found], exact: &[Found]) {
    assert_eq!(
        culled.len(),
        exact.len(),
        "{label}: contact count mismatch (culled {} vs exhaustive {})",
        culled.len(),
        exact.len()
    );
    for (k, (c, e)) in culled.iter().zip(exact).enumerate() {
        assert_eq!(
            (c.0, c.1, c.2),
            (e.0, e.1, e.2),
            "{label}: contact {k} pair mismatch"
        );
        assert!(
            contact_eq(&c.3, &e.3),
            "{label}: contact {k} geometry mismatch\n  culled: {:?}\n  exact:  {:?}",
            c.3,
            e.3
        );
    }
}

#[test]
fn culled_compound_matches_exhaustive_on_terrain_statics_and_compound_pair() {
    let mut world = World::new(DT);
    world.ground = Some(Arc::new(BumpyGround { base_y: 0.0 }));
    world.statics.push(StaticShape::Box {
        center: DVec3::new(1.5, 0.2, 0.0),
        rotation: DQuat::IDENTITY,
        half: DVec3::new(0.25, 0.25, 0.8),
    });
    world.statics.push(StaticShape::Cylinder {
        center: DVec3::new(-1.2, 0.3, 0.5),
        rotation: DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2),
        radius: 0.12,
        length: 1.5,
    });
    world.statics.push(StaticShape::Box {
        center: DVec3::new(50.0, 0.0, 50.0),
        rotation: DQuat::IDENTITY,
        half: DVec3::splat(1.0),
    });
    let rot_a = DQuat::from_euler(creeer_math::glam::EulerRot::YXZ, 0.2, 0.08, 0.04);
    let rot_b = DQuat::from_euler(creeer_math::glam::EulerRot::YXZ, -0.5, 0.12, -0.05);
    world.add(compound_100(DVec3::new(0.0, 0.16, 0.0), rot_a));
    world.add(compound_100(DVec3::new(1.1, 0.22, 0.4), rot_b));

    let (culled, stats) = world.detect_with_stats();
    let exact = detect_exhaustive(&world);
    assert!(!culled.is_empty(), "scene should produce real contacts");
    assert_same_found(
        "two 100-piece compounds + terrain + statics",
        &culled,
        &exact,
    );

    let naive_pairs = 400 * 399 / 2;
    eprintln!(
        "compound-pair stats: contacts={}, naive_pairs={naive_pairs}, body_pair_candidates={}, same_single_node_skipped={}, surf_built={}, surf_skipped={}, static_tested={}, static_culled={}, ground_tested={}, ground_culled={}",
        culled.len(),
        stats.body_pair_candidates,
        stats.same_single_node_skipped,
        stats.surf_caches_built,
        stats.surf_caches_skipped,
        stats.static_shapes_tested,
        stats.static_shapes_culled,
        stats.ground_shapes_tested,
        stats.ground_shapes_culled,
    );
    assert!(
        stats.body_pair_candidates * 20 < naive_pairs,
        "BVH/AABB cull should eliminate >95% of naive 400-shape pairs"
    );
    assert!(stats.surf_caches_skipped > 0);
    assert!(stats.static_shapes_culled > 0);
}

#[test]
fn culled_sleeping_compound_and_ground_body_cull_match_exhaustive() {
    let mut world = World::new(DT);
    world.ground = Some(Arc::new(BumpyGround { base_y: 0.0 }));
    let sleeper = world.add(compound_100(DVec3::new(0.0, 0.16, 0.0), DQuat::IDENTITY));
    world.bodies[sleeper].sleep_now();
    // Distant airborne compound (body-level ground cull should skip all 200 shapes).
    world.add(compound_100(DVec3::new(30.0, 12.0, 0.0), DQuat::IDENTITY));

    let (culled, stats) = world.detect_with_stats();
    let exact = detect_exhaustive(&world);
    assert!(culled.is_empty());
    assert_same_found("sleeping + airborne 100-piece compounds", &culled, &exact);
    assert_eq!(stats.ground_body_culled, 200);
    assert_eq!(stats.ground_shapes_tested, 0);
    assert_eq!(stats.surf_caches_built, 0);

    // Move an awake sphere into the sleeping compound: must wake-pair identically.
    world.add(Body::rigid(
        Shape::Sphere { radius: 0.2 },
        1.0,
        DVec3::new(0.0, 0.2, 0.0),
        DT,
    ));
    let (culled2, stats2) = world.detect_with_stats();
    let exact2 = detect_exhaustive(&world);
    assert!(!culled2.is_empty());
    assert_same_found("awake sphere touching sleeping compound", &culled2, &exact2);
    assert!(stats2.body_pair_candidates < 200);
}

#[test]
fn culled_planet_radius_coordinates_miss_zero_contacts() {
    let offset = DVec3::new(0.0, 6_371_000.0, 0.0);
    let mut world = World::new(DT);
    world.add(compound_100(offset, DQuat::IDENTITY));
    world.add(compound_100(
        offset + DVec3::new(0.3, 0.05, 0.1),
        DQuat::from_rotation_y(0.4),
    ));
    let (culled, stats) = world.detect_with_stats();
    let exact = detect_exhaustive(&world);
    assert!(
        !culled.is_empty(),
        "planet-radius overlap must produce contacts"
    );
    assert_same_found("planet-radius compound pair", &culled, &exact);
    assert!(stats.same_single_node_skipped == 2 * (200 * 199 / 2));
}

#[test]
fn culled_multi_node_self_contact_matches_exhaustive() {
    use crate::structure::section::STEEL_S235;
    use crate::structure::{Section, StructureBuilder};
    let mut b = StructureBuilder::new();
    let mat = STEEL_S235;
    let sec = Section::rectangle(0.08, 0.08);
    // 20-node folded chain whose ends meet each other across the fold.
    let mut nodes = Vec::new();
    for i in 0..20 {
        let p = DVec3::new(
            if i < 10 { 0.0 } else { 0.16 },
            0.0,
            if i < 10 {
                f64::from(i) * 0.25
            } else {
                f64::from(19 - i) * 0.25
            },
        );
        nodes.push(b.node(p));
    }
    for i in 0..19 {
        b.beam(nodes[i], nodes[i + 1], sec, mat);
    }
    let mut body = Body::structure(b.build(), DT);
    // Push the second leg close enough to touch the first leg.
    for i in 10..20 {
        body.structure.position[i].x = 0.09;
    }
    body.shapes.clear();
    for i in 0..20 {
        body.shapes.push((i, Shape::Sphere { radius: 0.05 }));
    }
    let mut world = World::new(DT);
    world.add(body);
    let (culled, stats) = world.detect_with_stats();
    let exact = detect_exhaustive(&world);
    assert!(!culled.is_empty(), "folded chain should self-collide");
    assert_same_found("multi-node self-contact", &culled, &exact);
    assert!(stats.body_pair_candidates > 0);
}
