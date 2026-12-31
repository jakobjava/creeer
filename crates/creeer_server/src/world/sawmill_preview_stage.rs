//! Staging helpers for `sawmill_preview.rs`: flat-pad lookup, solid boxes, tool recipes, and
//! the anchored spruce C24 timber frame carrying the sawmill bearings and the split sloping bed.

use super::sawmill_preview::{BED_OFF, BED_SLOPE_DEG, SHAFT_Y};
use super::solids::body_for_solid;
use super::*;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_physics::structure::Support;
use creeer_physics::world::shape::Shape;
use creeer_sim::solid::{FaceSurface, SolidBody, shapes};
use creeer_terrain::geology::deposits::tangent_frame;

pub(super) const PAD_SIZE: DVec3 = DVec3::new(2.80, 0.08, 2.00);
const PAD_NORTH_M: f64 = 2.00;

pub(crate) fn frame_quat(east: DVec3, up: DVec3, north: DVec3) -> DQuat {
    DQuat::from_mat3(&DMat3::from_cols(east, up, north)).normalize()
}

/// The way up the saw's bed (rising west, away from whoever stands east of it and faces it:
/// what is carried across the body lies across the blade) and the way out of its surface.
pub(crate) fn bed_axes(east: DVec3, up: DVec3) -> (DVec3, DVec3) {
    let (s, c) = creeer_math::det::sin_cos(BED_SLOPE_DEG.to_radians());
    (up * s - east * c, up * c + east * s)
}

/// The turn of a box lying square on the bed: its x down it, its y out of it, its z the shaft's.
pub(super) fn bed_turn(east: DVec3, up: DVec3, north: DVec3) -> DQuat {
    let (up_bed, out) = bed_axes(east, up);
    frame_quat(-up_bed, out, north)
}

pub(super) fn density_of(w: &ServerWorld, mat: &str) -> f64 {
    w.items
        .densities
        .as_ref()
        .and_then(|d| d.of(mat))
        .unwrap_or_else(|| panic!("pack missing density for `{mat}`"))
}

pub(crate) fn solid_box(
    w: &mut ServerWorld,
    size: DVec3,
    mat: &str,
    surf: FaceSurface,
    centre: DVec3,
    turn: DQuat,
    clamped: bool,
) -> EntityId {
    let rho = density_of(w, mat);
    let cell = shapes::cell_box(DVec3::ZERO, size * 0.5, surf).expect("box cell");
    let grain = w
        .items
        .densities
        .as_ref()
        .is_some_and(|d| d.is_wood(mat))
        .then_some(if size.x >= size.y && size.x >= size.z {
            DVec3::X
        } else if size.y >= size.z {
            DVec3::Y
        } else {
            DVec3::Z
        });
    let mut solid = SolidBody::from_cells(vec![cell], mat, rho, grain);
    let shift = solid.recenter();
    let d = w.items.densities.as_ref();
    let mut body = body_for_solid(&solid, centre + turn * shift, turn, d).expect("solid body");
    if clamped {
        body.structure.set_support(0, Support::Clamped);
        body.solver.refactor(&body.structure);
        body.solver.reset_history(&body.structure);
    }
    let id = w.add_unlifted(body);
    w.solids.bodies.insert(id, solid);
    id
}

/// `solid` with its middle at `centre`, turned `turn`.
pub(crate) fn solid_at(
    w: &mut ServerWorld,
    mut solid: SolidBody,
    centre: DVec3,
    turn: DQuat,
) -> EntityId {
    let shift = solid.recenter();
    let d = w.items.densities.as_ref();
    let body = body_for_solid(&solid, centre + turn * shift, turn, d).expect("solid body");
    let id = w.add_unlifted(body);
    w.solids.bodies.insert(id, solid);
    id
}

pub(crate) fn tool_item(
    w: &mut ServerWorld,
    name: &str,
    pad: (DVec3, DVec3, DVec3),
    xz: (f64, f64),
    turn: DQuat,
) -> EntityId {
    let (ground, east, up) = pad;
    let north = up.cross(east).normalize_or(DVec3::Z);
    let recipe = w
        .tools
        .iter()
        .find(|r| r.name == name)
        .cloned()
        .unwrap_or_else(|| panic!("missing tool recipe `{name}`"));
    let item = recipe
        .item(w.items.densities.as_ref().expect("densities"))
        .unwrap_or_else(|e| panic!("failed to construct `{name}`: {e}"));
    let approx = ground + east * xz.0 + north * xz.1 + up * 0.25;
    let id = w.add_item(item, approx, false);
    if let Some(i) = w.index(id) {
        let mut min_h = f64::INFINITY;
        let b = &mut w.world.bodies[i];
        b.structure.orientation[0] = turn;
        for (node, shape) in &b.shapes {
            let p = b.structure.position[*node] - approx;
            let low = match shape {
                Shape::Sphere { radius } => p.dot(up) - radius,
                Shape::Box { half } => p.dot(up) - (turn.conjugate() * up).abs().dot(*half),
                Shape::Hull(h) => h
                    .vertices()
                    .iter()
                    .map(|v| (p + turn * *v).dot(up))
                    .fold(f64::INFINITY, f64::min),
            };
            min_h = min_h.min(low);
        }
        b.structure.position[0] = ground + east * xz.0 + north * xz.1 + up * (0.002 - min_h);
        b.solver.reset_history(&b.structure);
    }
    id
}

pub(super) fn pick_flat_patch(w: &ServerWorld, origin: DVec3, east: DVec3, north: DVec3) -> DVec3 {
    let (hx, hz) = (PAD_SIZE.x * 0.5, PAD_SIZE.z * 0.5);
    let mut best = w.ground_under(origin + north * PAD_NORTH_M);
    let mut flattest = f64::INFINITY;
    for dn in [1.4, 2.0, 2.6] {
        for de in [-0.6, 0.0, 0.6] {
            let c = w.ground_under(origin + north * dn + east * de);
            let u = c.normalize();
            let (e, n) = tangent_frame(u);
            let hs = [(-hx, -hz), (hx, -hz), (-hx, hz), (hx, hz)]
                .map(|(x, z)| (w.ground_under(c + e * x + n * z) - c).dot(u));
            let range = hs.iter().copied().fold(f64::MIN, f64::max)
                - hs.iter().copied().fold(f64::MAX, f64::min);
            if range < flattest {
                (flattest, best) = (range, c);
            }
        }
    }
    best
}

pub(super) fn build_frame(
    w: &mut ServerWorld,
    ground: DVec3,
    east: DVec3,
    up: DVec3,
    north: DVec3,
    q: DQuat,
) -> (Vec<EntityId>, EntityId) {
    let at = |x: f64, y: f64, z: f64| ground + east * x + up * y + north * z;
    let cut = FaceSurface::CutWood;
    let mut parts = Vec::new();
    let mut add = |w: &mut ServerWorld, sz: DVec3, x: f64, y: f64, z: f64| -> EntityId {
        let id = solid_box(w, sz, "spruce_c24", cut, at(x, y, z), q, true);
        parts.push(id);
        id
    };
    let post_h = 0.675;
    let post_sz = DVec3::new(0.09, post_h, 0.09);
    // Gear-bay posts (`x = -0.56, 0.14`) and saw-arbor posts (`x = 0.34, 0.70`), framing an open
    // sawyer's throat around the steel blade (`z = 0.08`) so no timber sits inside the saw probe.
    for (px, pz) in [
        (-0.56, -0.18),
        (-0.56, 0.58),
        (0.14, -0.18),
        (0.14, 0.58),
        (0.34, -0.22),
        (0.34, 0.58),
        (0.70, -0.22),
        (0.70, 0.58),
    ] {
        add(w, post_sz, px, post_h * 0.5, pz);
    }
    let gear_rail = DVec3::new(0.80, 0.07, 0.10);
    let front_rail = add(w, gear_rail, -0.21, 0.71, -0.18);
    add(w, gear_rail, -0.21, 0.71, 0.58);
    let saw_rail = DVec3::new(0.46, 0.07, 0.10);
    add(w, saw_rail, 0.52, 0.71, -0.22);
    add(w, saw_rail, 0.52, 0.71, 0.58);
    // Lower side stretchers at `x = -0.56` and `x = 0.70`.
    let brace_sz = DVec3::new(0.06, 0.07, 0.68);
    add(w, brace_sz, -0.56, 0.14, 0.20);
    add(w, brace_sz, 0.70, 0.14, 0.20);
    // The bed: two boards either side of the blade, their high ends on a beam on risers and their
    // low ends on blocks, from the rails; a stop at each low end holds the sawn pieces.
    let (up_bed, out) = bed_axes(east, up);
    let blade = at(0.52, SHAFT_Y, 0.08);
    let tilted = bed_turn(east, up, north);
    let mut lay = |w: &mut ServerWorld, sz: DVec3, up_slope: f64, above: f64, along: f64| {
        let centre = blade + up_bed * up_slope + out * (BED_OFF + above) + north * along;
        parts.push(solid_box(w, sz, "spruce_c24", cut, centre, tilted, true));
    };
    for side in [-0.13, 0.13] {
        lay(w, DVec3::new(0.40, 0.02, 0.20), 0.25, -0.01, side);
        lay(w, DVec3::new(0.02, 0.05, 0.12), 0.065, 0.025, side);
    }
    lay(w, DVec3::new(0.05, 0.05, 0.90), 0.30, -0.045, 0.10);
    for (size, x, y, z) in [
        (DVec3::new(0.06, 0.24, 0.06), 0.32, 0.865, -0.22),
        (DVec3::new(0.06, 0.24, 0.06), 0.32, 0.865, 0.58),
        (DVec3::new(0.05, 0.085, 0.29), 0.405, 0.7875, -0.125),
        (DVec3::new(0.05, 0.085, 0.49), 0.405, 0.7875, 0.385),
    ] {
        parts.push(solid_box(w, size, "spruce_c24", cut, at(x, y, z), q, true));
    }
    (parts, front_rail)
}
