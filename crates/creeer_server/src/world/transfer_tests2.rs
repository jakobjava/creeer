//! Direct layout without paper (research `g3-drafting-jig` §1.2–§1.3,
//! §4 step 5): a centre prick, made dividers whose opening is set from
//! two datum pricks, divisions stepped round the pitch circle, closure
//! checked and corrected once — closing within 1 mm. The mark cap and
//! the worst pricking tick are measured here too. Helpers mirror
//! `transfer_tests` (the 400-line gate keeps test files single-purpose).

use super::trees_tests::{axehand, put, wait};
use super::*;
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{PatternPrint, Target};
use creeer_sim::items::Item;
use creeer_sim::solid::{FaceSurface, MARK_PRICK, SolidBase, SolidBody};
use std::f64::consts::{PI, TAU};
use std::time::Instant;

/// Slab top (m, local z of the 350×350×50 mm test slab's upper face).
const TOP: f64 = 0.025;
/// Pitch radius (m) of the divider layout tests.
const PITCH_R: f64 = 0.12;

/// Chord for 12 divisions on [`PITCH_R`]: `2R·sin(π/12)` (§1.2: 62.1 mm).
fn chord12() -> f64 {
    2.0 * PITCH_R * det::sin(PI / 12.0)
}

/// A catalogue tool made through `Recipe::item` (the making path), by name.
fn recipe_item(name: &str) -> Item {
    let data = creeer_data::Data::base();
    let densities = creeer_sim::items::kit::Densities::from_data(&data).expect("densities");
    let tool = creeer_sim::tools::Recipe::all(&data)
        .expect("tools")
        .into_iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no tool {name}"));
    tool.item(&densities).expect("the recipe builds")
}

/// A 350×350×50 mm slab resting flat beside Ada (top face local z = 25 mm).
fn slab_world(material: &str) -> (ServerWorld, EntityId, EntityId, DVec3, DVec3, DVec3) {
    let (mut w, ada, _t, _tree, east) = axehand();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.175, 0.175, TOP),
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

/// Drops what Ada holds and takes `item` in hand.
fn hold(w: &mut ServerWorld, ada: EntityId, item: Item) {
    w.apply(&Command::Drop, Some(ada)).unwrap();
    w.put_in_hands(ada, item).expect("in the hands");
    wait(w, ada, 30);
}

/// One Use-press: a Strike swing aimed at `entity`'s `local` point,
/// waited out to the blow and past.
fn press_at(w: &mut ServerWorld, ada: EntityId, entity: EntityId, local: DVec3) {
    // Staging: Ada stands beside the piece (a blow may have nudged the
    // unclamped slab; in play the slab is clamped and she stands to it).
    let (pos0, turn0) = w.piece_world_pose(entity).expect("the entity's pose");
    let beside = w.ground_under(pos0 - turn0 * DVec3::X * 0.45);
    put(w, ada, beside);
    wait(w, ada, 10);
    let (pos, turn) = w.piece_world_pose(entity).expect("the entity's pose");
    let at = pos + turn * local;
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::Strike {
            target: Target {
                body: Some(entity),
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

/// The prick-dot points (style 1, `a`) a solid carries.
fn prick_points(solid: &SolidBody) -> Vec<DVec3> {
    solid
        .marks
        .iter()
        .filter(|m| m.style == MARK_PRICK)
        .map(|m| m.a)
        .collect()
}

/// Whether `solid` carries a prick within `tol` of `p`.
fn near_prick(solid: &SolidBody, p: DVec3, tol: f64) -> bool {
    prick_points(solid).iter().any(|q| (*q - p).length() <= tol)
}

/// The tip separation (m) of the dividers in Ada's hands.
fn held_opening(w: &ServerWorld, ada: EntityId) -> f64 {
    let held = w.carried(ada).expect("carrying the dividers");
    let Item::Made(made) = &w.items.bodies[&held] else {
        panic!("the dividers are a made thing");
    };
    let [a, b] = made.marking_tips().expect("two marking legs");
    (a - b).length()
}

/// Sets the held dividers' opening from two datum pricks on the slab
/// (§1.2: legs aimed at two marks, grip closed on the second).
fn set_opening(w: &mut ServerWorld, ada: EntityId, slab: EntityId, a: DVec3, b: DVec3) {
    press_at(w, ada, slab, a);
    press_at(w, ada, slab, b);
}

/// Steps dividers at opening `s` from angle 0 round the pitch circle:
/// presses at steps 1..=11 (the 12th would land on the start prick, which
/// is the closure check, read from the marks). Returns the aimed points.
fn step_divisions(
    w: &mut ServerWorld,
    ada: EntityId,
    slab: EntityId,
    centre: DVec3,
    s: f64,
) -> Vec<DVec3> {
    let step = 2.0 * det::asin((s / (2.0 * PITCH_R)).clamp(-1.0, 1.0));
    let mut aimed = Vec::new();
    for k in 1..12u32 {
        let a = step * f64::from(k);
        let (sn, cs) = det::sin_cos(a);
        let p = centre + DVec3::new(PITCH_R * cs, PITCH_R * sn, 0.0);
        press_at(w, ada, slab, p);
        aimed.push(p);
    }
    aimed
}

/// The prick nearest `aim` (the server's landed point for a step).
fn landed(solid: &SolidBody, aim: DVec3) -> DVec3 {
    prick_points(solid)
        .into_iter()
        .min_by(|a, b| (aim - *a).length().total_cmp(&(aim - *b).length()))
        .expect("a landed prick")
}

#[test]
fn dividers_step_a_pitch_circle_and_close_after_one_correction() {
    let (mut w, ada, slab, _east, _up, _spot) = slab_world("spruce_green");
    let centre = DVec3::new(0.0, 0.0, TOP);
    let start = centre + DVec3::new(PITCH_R, 0.0, 0.0);
    // Datum pricks with the awl: centre, start, and a pair 1% long (§1.2's
    // systematic chord error, to be found at closure).
    hold(&mut w, ada, recipe_item("awl"));
    press_at(&mut w, ada, slab, centre);
    press_at(&mut w, ada, slab, start);
    let s_bad = chord12() * 1.01;
    let da = DVec3::new(-0.145, 0.145, TOP);
    let db = da + DVec3::new(s_bad, 0.0, 0.0);
    press_at(&mut w, ada, slab, da);
    press_at(&mut w, ada, slab, db);
    // Fresh dividers: legs closed. Two setting presses open them to the
    // datum distance; the setting presses themselves lay no new pricks.
    hold(&mut w, ada, recipe_item("dividers"));
    assert!(held_opening(&w, ada) < 1e-9, "fresh dividers start closed");
    let pricks_before = prick_points(&w.solids.bodies[&slab].clone()).len();
    set_opening(&mut w, ada, slab, da, db);
    let opening = held_opening(&w, ada);
    assert!(
        (opening - s_bad).abs() <= 0.0005,
        "opening set from two aims: {opening} vs datum {s_bad}"
    );
    assert_eq!(
        prick_points(&w.solids.bodies[&slab].clone()).len(),
        pricks_before,
        "setting the legs on marks lays no new pricks"
    );
    // First pass round the circle at the (wrong) opening.
    let aimed = step_divisions(&mut w, ada, slab, centre, opening);
    let solid = w.solids.bodies[&slab].clone();
    let last_gap = (landed(&solid, aimed[10]) - start).length();
    let closure1 = (last_gap - opening).abs();
    assert!(
        closure1 > 0.002,
        "the long chord shows at closure: last gap {last_gap}, opening {opening}"
    );
    // The §1.2 correction on the SAME slab (fix round 1 item 4): shorten
    // the opening by the closure overshoot spread over 12 steps, prick
    // fresh datums at the corrected distance, re-set, and re-step over
    // the first pass's pricks (matter is matter: they stay).
    let overshoot = 12.0 * 2.0 * det::asin((opening / (2.0 * PITCH_R)).clamp(-1.0, 1.0)) - TAU;
    // §1.2's correction in length: shorten the chord by the closure
    // overshoot (arc R·overshoot) spread over the 12 steps.
    let s_new = opening - PITCH_R * overshoot / 12.0;
    let dividers = {
        let held = w.carried(ada).expect("carrying the dividers");
        w.items.bodies[&held].clone()
    };
    hold(&mut w, ada, recipe_item("awl"));
    let da2 = DVec3::new(-0.145, -0.145, TOP);
    let db2 = da2 + DVec3::new(s_new, 0.0, 0.0);
    press_at(&mut w, ada, slab, da2);
    press_at(&mut w, ada, slab, db2);
    hold(&mut w, ada, dividers);
    set_opening(&mut w, ada, slab, da2, db2);
    let opening2 = held_opening(&w, ada);
    assert!(
        (opening2 - s_new).abs() <= 0.0005,
        "corrected opening: {opening2} vs {s_new}"
    );
    let pricks_before_pass2 = prick_points(&w.solids.bodies[&slab].clone()).len();
    let aimed2 = step_divisions(&mut w, ada, slab, centre, opening2);
    assert_eq!(
        prick_points(&w.solids.bodies[&slab].clone()).len(),
        pricks_before_pass2 + 11,
        "the corrected pass lays its own pricks over the first pass's"
    );
    let solid2 = w.solids.bodies[&slab].clone();
    let closure2 = ((landed(&solid2, aimed2[10]) - start).length() - opening2).abs();
    assert!(
        closure2 <= 0.001,
        "after one correction the circle closes within 1 mm (got {closure2} m)"
    );
    let opening3 = held_opening(&w, ada);
    assert!(
        (opening3 - opening2).abs() <= 0.0005,
        "stepping does not drift the opening: {opening3} vs {opening2}"
    );
}

#[test]
fn direct_layout_works_on_an_invented_material() {
    // LAWS 2 at the player level: no pack row for `testwood_x`, no code
    // change — centre prick, divider setting and one stepped prick all land.
    let (mut w, ada, slab, _east, _up, _spot) = slab_world("testwood_x");
    let centre = DVec3::new(0.0, 0.0, TOP);
    hold(&mut w, ada, recipe_item("awl"));
    press_at(&mut w, ada, slab, centre);
    let da = DVec3::new(-0.10, 0.10, TOP);
    let db = da + DVec3::new(0.05, 0.0, 0.0);
    press_at(&mut w, ada, slab, da);
    press_at(&mut w, ada, slab, db);
    hold(&mut w, ada, recipe_item("dividers"));
    set_opening(&mut w, ada, slab, da, db);
    let opening = held_opening(&w, ada);
    assert!((opening - 0.05).abs() <= 0.0005, "opening {opening} m");
    let stepped = centre + DVec3::new(0.05, 0.0, 0.0);
    press_at(&mut w, ada, slab, stepped);
    let solid = w.solids.bodies[&slab].clone();
    assert!(
        near_prick(&solid, stepped, 0.005),
        "the stepped prick lands on the invented material: {:?}",
        solid.marks
    );
}

#[test]
fn the_prick_cap_refuses_beyond_2048() {
    // The cap, at the one laying entry (the cadence the server feeds).
    let mut solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.175, 0.175, TOP),
            surface: FaceSurface::CutWood,
        },
        "spruce_green",
        800.0,
        Some(DVec3::X),
    );
    let first = DVec3::new(-0.14, -0.14, TOP);
    let t0 = Instant::now();
    for i in 0..3000u32 {
        let (fx, fy) = (f64::from(i % 60) * 0.004, f64::from(i / 60) * 0.004);
        solid.lay_mark(
            DVec3::new(-0.14 + fx, -0.14 + fy, TOP),
            DVec3::new(-0.14 + fx, -0.14 + fy, TOP),
            MARK_PRICK,
        );
    }
    let laid_us = t0.elapsed().as_micros();
    assert_eq!(solid.marks.len(), 2048, "the cap refuses beyond 2048");
    assert_eq!(solid.marks[0].a, first, "nothing is ever evicted");
    assert!(
        !solid.lay_mark(
            DVec3::new(0.17, 0.17, TOP),
            DVec3::new(0.17, 0.17, TOP),
            MARK_PRICK
        ),
        "past the cap a fresh prick is refused"
    );
    assert!(laid_us < 5_000, "3000 lays took {laid_us} µs (budget 5 ms)");
    // The worst-tick budget over the prick-through scan is staged in
    // `transfer_tests3` (worst tick, not median: fix round 1 item 5).
}

/// A drawing comes where the hands are that drew it, not over their owner's head (lifted clear of
/// them, it did: filmed 2026-12-30).
#[test]
fn a_drawing_comes_where_the_hands_are() {
    let (mut w, ada, _slab, east, up, spot) = super::marks_tests::slab_world("spruce_green");
    let pattern = creeer_building::radial_pattern::RadialPattern::gear_guide(12);
    let print = PatternPrint {
        name: pattern.name.clone(),
        kind: 0,
        symmetry: pattern.symmetry,
        pitch_radius: pattern.pitch_radius,
        bore_radius: pattern.bore_radius,
        thickness: pattern.thickness,
        points: pattern.sector_points.clone(),
        at: w.ground_under(spot + east * 0.9),
    };
    w.creative = true; // (Printing is; ADR-0148.)
    w.apply(&Command::Drop, Some(ada)).expect("hands free");
    w.apply(&Command::PrintPattern(print), Some(ada))
        .expect("printed");
    let sheet = w.carried(ada).expect("in their hands");
    let at = w.world.bodies[w.index(sheet).expect("there")]
        .structure
        .position[0];
    let off = at - w.hands_point(ada);
    println!(
        "{:.3} m off the hands, {:.3} m up",
        off.length(),
        off.dot(up)
    );
    assert!(off.length() < 0.05, "{off}");
}
