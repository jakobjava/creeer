//! Item bodies' shapes (G1.6a–c, ADR-0028): a piece as its shape, a bulk as a heap.

use super::*;
use creeer_math::det;
use creeer_physics::world::hull::Hull;
use creeer_sim::items::{Form, Item};

/// What lies on a heap sits between its grains, and does not slip over their faces: it goes only
/// where the grains go, and at their angle of repose they stay. As a friction (the pair's is the
/// geometric mean with the other's): enough for a smooth pot, 0.3, on a slope of 0.7.
const GRAINS_HOLD: f64 = 2.0;

/// A body for `item` with its centre at `at`, at rest: a piece as its shape, a bulk as a heap
/// (at its angle of repose, level at the top). Its surface friction and restitution are its
/// (dominant) material's self pair and law values from pack data, falling back
/// to the kernel's untagged values only without data.
pub(super) fn body_of(
    item: &Item,
    at: DVec3,
    densities: Option<&creeer_sim::items::kit::Densities>,
) -> Body {
    let shape = match item {
        Item::Piece(p, _) => match p.form {
            Form::Block { size } => Shape::Box { half: size * 0.5 },
            Form::Ball { radius } => Shape::Sphere { radius },
            Form::Rod { radius, length } => prism(radius, length),
            Form::Lump { size } => lump(size),
        },
        Item::Bulk(b) => heap(&b.mound()),
        Item::Made(a) => made(a),
    };
    let mut body = Body::rigid(shape, item.mass(), at, DT);
    body.structure.orientation[0] = upright(at);
    if let Item::Made(a) = item
        && a.is_bent_bar()
    {
        body.shapes = made_parts(a).into_iter().map(|s| (0, s)).collect();
    }
    if let Item::Piece(p, _) = item
        && let Form::Block { size } = p.form
        && densities.is_some_and(|d| d.cavity(p).is_some())
    {
        let walls = hollow(size, p.wall).into_iter();
        body.shapes = walls
            .map(|(at, half)| {
                let hull = Hull::cuboid(half).about(-at);
                (0, Shape::Hull(Arc::new(hull)))
            })
            .collect();
    }
    if let Some(d) = densities {
        // The material the surface is: a piece's own, a made thing's head, a
        // bulk's dominant component by mass share.
        let material = match item {
            Item::Piece(p, _) => Some(p.material.as_str()),
            Item::Made(_) => item.head().map(|h| h.material.as_str()),
            Item::Bulk(b) => b
                .composition
                .iter()
                .max_by(|x, y| x.1.partial_cmp(&y.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(m, _)| m.as_str()),
        };
        if let Some(material) = material {
            d.tag(&mut body, material);
        }
    }
    if let Item::Bulk(b) = item
        && b.grain > 0.0
    {
        body.friction = body.friction.max(GRAINS_HOLD);
    }
    body.solver.reset_history(&body.structure);
    body
}

/// A rod as a thirty-two-sided prism along x: the round pole the player sees (its mesh is a
/// smooth tube), within a stated tolerance — polygon sagitta r·(1−cos(π/32)) ≤ 0.5% of the
/// radius (≤1 mm at the largest rod radius in the packs), law 4. Sixteen sides stood a pole
/// on a vertex edge against a trunk's face and rolled it off (the tree-joints failures).
fn prism(radius: f64, length: f64) -> Shape {
    let points: Vec<DVec3> = (0..64)
        .map(|k| {
            let a = f64::from(k % 32) * std::f64::consts::TAU / 32.0;
            let (s, c) = det::sin_cos(a);
            let x = if k < 32 { -0.5 } else { 0.5 } * length;
            DVec3::new(x, radius * c, radius * s)
        })
        .collect();
    Shape::Hull(Arc::new(Hull::new(&points).expect("a prism is a hull").0))
}

/// An open box's floor and its four walls (its opening up its y, ADR-0168), each with the middle
/// and half extents of it.
pub(super) fn hollow(size: DVec3, wall: f64) -> [(DVec3, DVec3); 5] {
    let (h, w) = (size * 0.5, wall * 0.5);
    let (up, high) = (w, h.y - w);
    [
        (DVec3::new(0.0, w - h.y, 0.0), DVec3::new(h.x, w, h.z)),
        (DVec3::new(h.x - w, up, 0.0), DVec3::new(w, high, h.z)),
        (DVec3::new(w - h.x, up, 0.0), DVec3::new(w, high, h.z)),
        (
            DVec3::new(0.0, up, h.z - w),
            DVec3::new(h.x - wall, high, w),
        ),
        (
            DVec3::new(0.0, up, w - h.z),
            DVec3::new(h.x - wall, high, w),
        ),
    ]
}

/// A lump of these axes' lengths (an ellipsoid) as a hull: rings of 12 at five latitudes,
/// and the poles.
fn lump(size: DVec3) -> Shape {
    let half = size * 0.5;
    let mut points = vec![DVec3::new(0.0, 0.0, half.z), DVec3::new(0.0, 0.0, -half.z)];
    for ring in 1..6 {
        let (sl, cl) = det::sin_cos(
            f64::from(ring) * std::f64::consts::PI / 6.0 - std::f64::consts::FRAC_PI_2,
        );
        for k in 0..12 {
            let (s, c) = det::sin_cos(f64::from(k) * std::f64::consts::TAU / 12.0);
            points.push(DVec3::new(half.x * cl * c, half.y * cl * s, half.z * sl));
        }
    }
    Shape::Hull(Arc::new(
        Hull::new(&points).expect("an ellipsoid is a hull").0,
    ))
}

/// A heap as a hull: its foot and its flat top, each as a ring of 16 (pointed: one point).
fn heap(mound: &creeer_sim::items::bulk::Mound) -> Shape {
    let ring = |radius: f64, high: f64| {
        (0..16).map(move |k| {
            let (s, c) = det::sin_cos(f64::from(k) * std::f64::consts::TAU / 16.0);
            DVec3::new(radius * c, high, radius * s)
        })
    };
    let mut points: Vec<DVec3> = ring(mound.foot, 0.0).collect();
    if mound.top > 1e-3 * mound.foot {
        points.extend(ring(mound.top, mound.high));
    } else {
        points.push(DVec3::Y * mound.high);
    }
    Shape::Hull(Arc::new(Hull::new(&points).expect("a heap is a hull").0))
}

/// A piece's box: its half extents in its own frame.
pub(super) fn piece_half(form: Form) -> DVec3 {
    match form {
        Form::Block { size } | Form::Lump { size } => size * 0.5,
        Form::Ball { radius } => DVec3::splat(radius),
        Form::Rod { radius, length } => DVec3::new(length * 0.5, radius, radius),
    }
}

/// A made thing as the hull about its parts' boxes (a tool's haft and head as one body), and
/// where its centre (the hull's centroid) is in the thing's frame.
pub(crate) fn made_hull(a: &creeer_sim::items::Assembly) -> (Hull, DVec3) {
    let points: Vec<DVec3> = a.parts.iter().flat_map(corners).collect();
    Hull::new(&points).expect("parts make a hull")
}

/// The corners of a part's box, in the thing's frame.
fn corners(p: &creeer_sim::items::Part) -> [DVec3; 8] {
    let half = piece_half(p.piece.form);
    std::array::from_fn(|k| {
        let corner = DVec3::new(
            if k & 1 == 0 { -half.x } else { half.x },
            if k & 2 == 0 { -half.y } else { half.y },
            if k & 4 == 0 { -half.z } else { half.z },
        );
        p.at + p.turn * corner
    })
}

/// A bent bar's lengths, each its own hull about the thing's centre: open between them, so a
/// hook holds what is in it. (Every made thing so broke what reads a tool as one hull: a knife's
/// and a file's reach, an axe's edge, dividers' width, ADR-0153.)
fn made_parts(a: &creeer_sim::items::Assembly) -> Vec<Shape> {
    let centre = made_hull(a).1;
    (a.parts.iter())
        .map(|p| {
            let (hull, own) = Hull::new(&corners(p)).expect("a part's box is a hull");
            Shape::Hull(Arc::new(hull.about(centre - own)))
        })
        .collect()
}

fn made(a: &creeer_sim::items::Assembly) -> Shape {
    Shape::Hull(Arc::new(made_hull(a).0))
}

/// A made thing's pieces as drawn about `origin` (in its frame), each in its material's colour
/// (G1.6: a tool is its haft and its head, not the box about them).
pub(super) fn parts(
    a: &creeer_sim::items::Assembly,
    origin: DVec3,
    colour: impl Fn(&str) -> Option<[u8; 3]>,
) -> Vec<creeer_net::message::Part> {
    (a.parts.iter())
        .map(|p| creeer_net::message::Part {
            at: p.at - origin,
            turn: p.turn,
            half: piece_half(p.piece.form),
            colour: colour(&p.piece.material).unwrap_or([128, 120, 110]),
            mass: p.piece.mass(),
            twist: p.piece.twist(),
        })
        .collect()
}
