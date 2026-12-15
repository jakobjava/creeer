//! Hand-work drag strokes played through the player's stream (research
//! `g3-drafting-jig` §4 step 6): holding Use with a made saw/wedge/
//! scribe engaged, the client streams aim (`Command::DragAim`) and the
//! kerf/groove/mark emerges from travel through the one `apply_contact`
//! path. Bands are derived in `docs/adr/00XX-hand-strokes-streamed-aim.md`
//! from pack data before this code existed (spruce C24 `u_saw` 83 MJ/m³,
//! bow-saw kerf 2.2 mm, hands' 575 N).

use super::trees_tests::{axehand, put, wait};
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Target;
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};

/// A catalogue tool made through `Recipe::item`, by pack name.
pub(in crate::world) fn recipe_item(name: &str) -> creeer_sim::items::Item {
    let data = creeer_data::Data::base();
    let densities = creeer_sim::items::kit::Densities::from_data(&data).expect("densities");
    let tool = creeer_sim::tools::Recipe::all(&data)
        .expect("tools")
        .into_iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no tool {name}"));
    tool.item(&densities).expect("the recipe builds")
}

/// A slab of `half` extents resting flat beside Ada, grain along local X.
/// Returns the world, Ada, the slab, east/up at the slab, and the slab's
/// initial pose, so a test can fix a world-space aim path once (as a
/// client's raycast fixes points on the resting slab).
pub(in crate::world) fn slab_world_t(
    material: &str,
    half: DVec3,
    density: f64,
) -> (
    ServerWorld,
    EntityId,
    EntityId,
    DVec3,
    DVec3,
    (DVec3, DQuat),
) {
    let (mut w, ada, _t, _tree, east) = axehand();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half,
            surface: FaceSurface::CutWood,
        },
        material,
        density,
        Some(DVec3::X),
    );
    let spot = w.ground_under(feet + east * 0.55);
    let turn = DQuat::from_rotation_arc(DVec3::Z, up);
    let body = super::solids::body_for_solid(&solid, spot + up * 0.03, turn, w.items.densities.as_ref())
        .expect("slab body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);
    wait(&mut w, ada, 60);
    let beside = w.ground_under(spot - east * 0.45);
    put(&mut w, ada, beside);
    wait(&mut w, ada, 10);
    let pose = w.piece_world_pose(id).expect("the slab's pose");
    (w, ada, id, east, up, pose)
}

/// Drops what Ada holds and takes `item` in hand.
pub(in crate::world) fn hold(w: &mut ServerWorld, ada: EntityId, item: creeer_sim::items::Item) {
    w.apply(&Command::Drop, Some(ada)).unwrap();
    w.put_in_hands(ada, item).expect("in the hands");
    wait(w, ada, 30);
}

/// One streamed aim tick: the client sends `at` (world) on the slab and
/// the world steps once, as in play.
pub(in crate::world) fn stream_tick(w: &mut ServerWorld, ada: EntityId, slab: EntityId, at: DVec3) {
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::DragAim {
            target: Target {
                body: Some(slab),
                at,
                seen: now,
            },
            held: true,
        },
        Some(ada),
    )
    .unwrap_or_else(|why| panic!("the streamed aim was refused ({why})"));
    w.step();
}

/// Ends the stream (Use released) and steps once.
pub(in crate::world) fn stream_release(w: &mut ServerWorld, ada: EntityId) {
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::DragAim {
            target: Target {
                body: None,
                at: DVec3::ZERO,
                seen: now,
            },
            held: false,
        },
        Some(ada),
    )
    .unwrap();
    w.step();
}

/// World points along a top-face path: local `(x, y, half_z)` samples
/// between `x0..=x1` every `step` m, fixed from the slab's initial pose.
pub(in crate::world) fn top_path(
    pose: (DVec3, DQuat),
    half_z: f64,
    y: f64,
    x0: f64,
    x1: f64,
    step: f64,
) -> Vec<DVec3> {
    let (pos, turn) = pose;
    let n = ((x1 - x0) / step).round() as i64;
    (0..=n)
        .map(|i| pos + turn * DVec3::new(x0 + i as f64 * step, y, half_z))
        .collect()
}

/// (solids mass, laid dust mass) of `material`: the matter ledger. Every
/// solid counts (a severed piece is matter too), every laid bulk of the
/// material counts (kerf dust/chips), nothing else is created.
pub(in crate::world) fn ledger(w: &ServerWorld, material: &str) -> (f64, f64) {
    let solids: f64 = w.solids.bodies.values().map(SolidBody::mass).sum();
    let mut dust = 0.0;
    for (item, _, _) in w.items.laid.values() {
        if let creeer_sim::items::Item::Bulk(b) = item
            && b.composition.len() == 1
            && b.composition[0].0 == material
        {
            dust += b.mass;
        }
    }
    (solids, dust)
}

/// Depth (m) of the cut below the slab's top face at a world point on
/// that face: the root solid's top minus the first surface a downward
/// cast meets there (the full thickness when the cast passes the cut).
pub(in crate::world) fn depth_at(w: &ServerWorld, slab: EntityId, world_at: DVec3, up: DVec3) -> f64 {
    let solid = &w.solids.bodies[&slab];
    let (pos, turn) = w.piece_world_pose(slab).expect("pose");
    let inv = turn.conjugate();
    let local = inv * (world_at - pos);
    let up_local = (inv * up).normalize();
    let (lo, hi) = solid.bounds().expect("bounds");
    let top = (0..8)
        .map(|c| {
            let corner = DVec3::new(
                if c & 1 == 0 { lo.x } else { hi.x },
                if c & 2 == 0 { lo.y } else { hi.y },
                if c & 4 == 0 { lo.z } else { hi.z },
            );
            corner.dot(up_local)
        })
        .fold(f64::NEG_INFINITY, f64::max);
    let span = (hi - lo).x * up_local.x.abs()
        + (hi - lo).y * up_local.y.abs()
        + (hi - lo).z * up_local.z.abs();
    match solid.raycast(local + up_local * 0.5, -up_local, 2.0) {
        Some(hit) => (top - hit.point.dot(up_local)).clamp(0.0, span),
        None => span,
    }
}

/// Spruce C24 slab density from pack data (the law the server sizes with).
fn spruce_density(w: &ServerWorld) -> f64 {
    w.workpiece_law("spruce_c24").expect("spruce law").density
}

#[test]
fn a_dragged_bow_saw_kerfs_through_spruce_at_the_physics_rate() {
    // Derived band (ADR): u_saw 83 MJ/m³, kerf 2.2 mm → resistance at the
    // pitch floor alone is ≈1461 N, so every tick is arm-capped at the
    // hands' 575 N: E_tick = 575·0.008 ≈ 4.6 J, reach ≈ 5.0 mm/tick,
    // through 52 mm after ≈11 ticks. Removed ≈ kerf·thickness·cut
    // length (cut length the patch-clipped extent along the edge,
    // 0.30–0.44 m) ⇒ V ∈ [2.2e-5, 6.5e-5] m³, ledger exact, dust whole.
    let (mut w, ada, slab, _east, up, pose) = slab_world_t("spruce_c24", DVec3::new(0.22, 0.06, 0.026), 420.0);
    assert!((spruce_density(&w) - 420.0).abs() < 200.0, "pack spruce density");
    let (solids0, dust0) = ledger(&w, "spruce_c24");
    hold(&mut w, ada, recipe_item("bow_saw"));
    let path = top_path(pose, 0.026, 0.0, -0.20, 0.20, 0.008);
    assert_eq!(path.len(), 51, "0.4 m in 8 mm ticks");
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let (solids1, dust1) = ledger(&w, "spruce_c24");
    let removed_m3 = (solids0 - solids1) / 420.0;
    assert!(
        (2.2e-5..=6.5e-5).contains(&removed_m3),
        "kerf volume {removed_m3} m³ outside the derived band"
    );
    let total0 = solids0 + dust0;
    let total1 = solids1 + dust1;
    let rel = ((total1 - total0) / total0).abs();
    assert!(rel < 1e-9, "mass ledger closes: rel {rel} ({total0} -> {total1})");
    let dust_rel = ((dust1 - (solids0 - solids1)) / (solids0 - solids1).max(1e-12)).abs();
    assert!(
        dust_rel < 1e-9,
        "kerf dust is the removed matter whole: rel {dust_rel}"
    );
    let mid = path[path.len() / 2];
    let depth = depth_at(&w, slab, mid, up);
    assert!(
        depth >= 0.040,
        "kerf deepened to {depth} m at the path midpoint (52 mm stock)"
    );
}

#[test]
fn a_backward_bow_saw_drag_cuts_at_the_same_law() {
    // The teeth datum (kerf, pitch, length, tip) carries no rake
    // direction, so the reversed stroke cuts at the same law (ADR).
    let (mut w, ada, slab, _east, _up, pose) = slab_world_t("spruce_c24", DVec3::new(0.22, 0.06, 0.026), 420.0);
    let (solids0, _) = ledger(&w, "spruce_c24");
    hold(&mut w, ada, recipe_item("bow_saw"));
    let path = top_path(pose, 0.026, 0.0, 0.20, -0.20, -0.008);
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let (solids1, _) = ledger(&w, "spruce_c24");
    let removed_m3 = (solids0 - solids1) / 420.0;
    assert!(
        (2.2e-5..=6.5e-5).contains(&removed_m3),
        "reversed kerf volume {removed_m3} m³ outside the forward band"
    );
}

#[test]
fn a_saw_drag_off_the_scribed_line_cuts_where_aimed() {
    // A mark is never a rail (LAWS: marks are data, cuts follow aim):
    // scribe a line at y = 0, then saw parallel 20 mm off it. The kerf
    // must be at the aim, and the line at y = 0 must stand uncut.
    let (mut w, ada, slab, _east, up, pose) = slab_world_t("spruce_c24", DVec3::new(0.22, 0.06, 0.026), 420.0);
    hold(&mut w, ada, recipe_item("scribe"));
    let line = top_path(pose, 0.026, 0.0, -0.15, 0.15, 0.01);
    for at in &line {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    hold(&mut w, ada, recipe_item("bow_saw"));
    let off = top_path(pose, 0.026, 0.020, -0.15, 0.15, 0.008);
    for at in &off {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let (pos, turn) = pose;
    let at_line = pos + turn * DVec3::new(0.0, 0.0, 0.026);
    let at_aim = pos + turn * DVec3::new(0.0, 0.020, 0.026);
    let on_line = depth_at(&w, slab, at_line, up);
    let on_aim = depth_at(&w, slab, at_aim, up);
    assert!(
        on_aim >= 0.020,
        "the cut followed the aim 20 mm off the line: depth {on_aim} m there"
    );
    assert!(
        on_line <= 0.002,
        "no attraction to the scribed line: depth {on_line} m on the line itself"
    );
    let solid = &w.solids.bodies[&slab];
    let near = solid.marks.iter().any(|m| {
        (m.midpoint() - DVec3::new(0.0, 0.0, 0.026)).length() <= 0.01 && m.style == creeer_sim::solid::MARK_LINE
    });
    assert!(near, "the scribed line still stands: {:?}", solid.marks);
}
