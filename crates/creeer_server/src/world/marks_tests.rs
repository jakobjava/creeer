//! Marks on solids played through the player's hands (research
//! `g3-drafting-jig` §3.3/§4 step 1): holding a made scribe or awl, a
//! Use-press (a `Strike` swing, the one contact cadence today) lays a
//! prick/line on a slab face, successive presses join, no matter moves,
//! and a pick's point lays nothing. Continuous streamed-aim dragging is
//! g3-hand-strokes' transport; it will feed the same `lay_mark`.

use super::trees_tests::{axehand, put, wait};
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Target;
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};

/// A catalogue tool made through `Recipe::item` (the making path a
/// spawned tool takes), by pack name.
pub(super) fn recipe_item(name: &str) -> creeer_sim::items::Item {
    let data = creeer_data::Data::base();
    let densities = creeer_sim::items::kit::Densities::from_data(&data).expect("densities");
    let tool = creeer_sim::tools::Recipe::all(&data)
        .expect("tools")
        .into_iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no tool {name}"));
    tool.item(&densities).expect("the recipe builds")
}

/// A 300×120×50 mm slab resting flat beside Ada, grain along its local X,
/// top face at local z = 25 mm. Returns the world, Ada, the slab entity,
/// east and up at the slab, and the slab's ground point.
pub(super) fn slab_world(material: &str) -> (ServerWorld, EntityId, EntityId, DVec3, DVec3, DVec3) {
    let (mut w, ada, _t, _tree, east) = axehand();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.06, 0.025),
            surface: FaceSurface::CutWood,
        },
        material,
        800.0,
        Some(DVec3::X),
    );
    let spot = w.ground_under(feet + east * 0.55);
    let turn = DQuat::from_rotation_arc(DVec3::Z, up);
    let body =
        super::solids::body_for_solid(&solid, spot + up * 0.03, turn, w.items.densities.as_ref())
            .expect("slab body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);
    wait(&mut w, ada, 60);
    let beside = w.ground_under(spot - east * 0.45);
    put(&mut w, ada, beside);
    wait(&mut w, ada, 10);
    (w, ada, id, east, up, spot)
}

/// Drops the feller's axe and takes `item` in hand.
pub(super) fn hold(w: &mut ServerWorld, ada: EntityId, item: creeer_sim::items::Item) {
    w.apply(&Command::Drop, Some(ada)).unwrap();
    w.put_in_hands(ada, item).expect("in the hands");
    wait(w, ada, 30);
}

/// One Use-press: a Strike swing aimed at the slab's `local` point (its
/// current pose, as a player re-aims), waited out to the blow and past.
pub(super) fn press(w: &mut ServerWorld, ada: EntityId, slab: EntityId, local: DVec3) {
    let (pos, turn) = w.piece_world_pose(slab).expect("the slab's pose");
    let at = pos + turn * local;
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::Strike {
            target: Target {
                body: Some(slab),
                at,
                seen: now,
            },
            started: now,
        },
        Some(ada),
    )
    .unwrap_or_else(|why| panic!("the press was refused ({why}); notes {:?}", w.take_notes()));
    for _ in 0..80 {
        if !w.swing_active(ada) {
            break;
        }
        wait(w, ada, 10);
    }
    assert!(!w.swing_active(ada), "the swing never fell");
}

/// Whether `solid` carries a mark with an endpoint within 5 mm of `p`
/// (the aim-to-server tolerance of research §3.4).
pub(super) fn near_mark(solid: &SolidBody, p: DVec3) -> bool {
    solid
        .marks
        .iter()
        .any(|m| (m.a - p).length() <= 0.005 || (m.b - p).length() <= 0.005)
}

#[test]
fn a_made_scribe_marks_a_slab_and_removes_no_matter() {
    let (mut w, ada, slab, _east, _up, _spot) = slab_world("spruce_green");
    let before = w.solids.bodies[&slab].mass();
    hold(&mut w, ada, recipe_item("scribe"));
    let p1 = DVec3::new(-0.08, 0.0, 0.025);
    let p2 = DVec3::new(0.08, 0.0, 0.025);
    press(&mut w, ada, slab, p1);
    let solid = w.solids.bodies[&slab].clone();
    assert!(
        near_mark(&solid, p1),
        "the first press pricks at the aim: {:?}",
        solid.marks
    );
    press(&mut w, ada, slab, p2);
    let solid = w.solids.bodies[&slab].clone();
    let joined = solid.marks.iter().any(|m| {
        m.style == creeer_sim::solid::MARK_LINE
            && (m.a - p1).length() <= 0.005
            && (m.b - p2).length() <= 0.005
    });
    assert!(
        joined,
        "the successor press joins the line: {:?}",
        solid.marks
    );
    let after = solid.mass();
    let rel = ((after - before) / before).abs();
    assert!(
        rel < 1e-9,
        "marks remove no volume: mass {before} -> {after} (rel {rel})"
    );
}

#[test]
fn a_made_awl_pricks_dots_that_do_not_join() {
    let (mut w, ada, slab, _east, _up, _spot) = slab_world("spruce_green");
    hold(&mut w, ada, recipe_item("awl"));
    let p1 = DVec3::new(-0.08, 0.0, 0.025);
    let p2 = DVec3::new(0.08, 0.0, 0.025);
    press(&mut w, ada, slab, p1);
    press(&mut w, ada, slab, p2);
    let solid = w.solids.bodies[&slab].clone();
    let pricks: Vec<_> = solid
        .marks
        .iter()
        .filter(|m| m.style == creeer_sim::solid::MARK_PRICK)
        .collect();
    assert_eq!(pricks.len(), 2, "two stepped pricks: {:?}", solid.marks);
    assert!(
        pricks.iter().all(|m| m.a == m.b),
        "pricks stay dots (joining them is the scribe's later work): {:?}",
        solid.marks
    );
    assert!(near_mark(&solid, p1) && near_mark(&solid, p2));
}

#[test]
fn a_pick_point_lays_no_mark() {
    let (mut w, ada, slab, _east, _up, _spot) = slab_world("spruce_green");
    hold(&mut w, ada, recipe_item("pickaxe"));
    press(&mut w, ada, slab, DVec3::new(-0.08, 0.0, 0.025));
    let solid = w.solids.bodies[&slab].clone();
    assert!(
        solid.marks.is_empty(),
        "a pick's point (mark datum none) lays nothing: {:?}",
        solid.marks
    );
}

#[test]
fn marks_lay_on_an_invented_material() {
    // LAWS 2 at the player level: no pack row for `testwood_x`, no code
    // change — the scribe's point still marks its face.
    let (mut w, ada, slab, _east, _up, _spot) = slab_world("testwood_x");
    let before = w.solids.bodies[&slab].mass();
    hold(&mut w, ada, recipe_item("scribe"));
    let p1 = DVec3::new(-0.08, 0.0, 0.025);
    press(&mut w, ada, slab, p1);
    let solid = w.solids.bodies[&slab].clone();
    assert!(
        near_mark(&solid, p1),
        "the invented material takes the mark: {:?}",
        solid.marks
    );
    let rel = ((solid.mass() - before) / before).abs();
    assert!(rel < 1e-9, "still no matter moved: rel {rel}");
}
