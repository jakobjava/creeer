//! Pattern transfer played through the player's hands (research
//! `g3-drafting-jig` §1.4, §3.3, §4 step 5): a radial pattern printed as
//! a paper sheet (contour marks on the paper body), pricked through with
//! an awl onto a slab (overhang pricks air; re-laying leaves the first
//! pricks and pricks again at the new lay). Every blow is a `Strike`
//! swing with the tool in hand, as in `marks_tests`;
//! direct layout with dividers is in `transfer_tests2`.

use super::trees_tests::{axehand, put, wait};
use super::*;
use creeer_building::paper_sheet::paper_sheet;
use creeer_building::radial_pattern::{PartKind, RadialPattern};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{PatternPrint, Target};
use creeer_sim::items::Item;
use creeer_sim::solid::{FaceSurface, MARK_COAL, MARK_PRICK, SolidBase, SolidBody};
use std::collections::HashSet;

/// Slab top (m, local z of the 350×350×50 mm test slab's upper face).
const TOP: f64 = 0.025;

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

/// Puts body `id` at a pose, at rest (test staging of a laid-flat sheet).
pub(super) fn pose(w: &mut ServerWorld, id: EntityId, pos: DVec3, turn: DQuat) {
    let idx = w.index(id).expect("a body");
    let b = &mut w.world.bodies[idx];
    b.structure.position[0] = pos;
    b.structure.orientation[0] = turn;
    b.structure.velocity[0] = DVec3::ZERO;
    b.structure.angular_velocity[0] = DVec3::ZERO;
    b.solver.reset_history(&b.structure);
}

/// Lays `paper` flat on `slab` at slab-local `(x, y)` with `yaw` about the
/// slab's up, and lets it settle.
pub(super) fn lay_paper(
    w: &mut ServerWorld,
    ada: EntityId,
    paper: EntityId,
    slab: EntityId,
    xy: (f64, f64),
    yaw: f64,
) {
    let (spos, sturn) = w.piece_world_pose(slab).expect("the slab's pose");
    let (lo, hi) = w.solids.bodies[&paper].bounds().expect("paper bounds");
    let half_z = (hi.z - lo.z) * 0.5;
    let local = DVec3::new(xy.0, xy.1, TOP + half_z);
    let pos = spos + sturn * local;
    let turn = (sturn * DQuat::from_rotation_z(yaw)).normalize();
    pose(w, paper, pos, turn);
    wait(w, ada, 40);
}

/// `paper`'s top-face point `plocal` read in `slab`'s frame.
fn paper_point_on_slab(w: &ServerWorld, paper: EntityId, slab: EntityId, plocal: DVec3) -> DVec3 {
    let (ppos, pturn) = w.piece_world_pose(paper).expect("paper pose");
    let (spos, sturn) = w.piece_world_pose(slab).expect("slab pose");
    sturn.conjugate() * (ppos + pturn * plocal - spos)
}

/// Prints `pattern` through the player's draft-pad hand action at `at`;
/// returns the new paper solid's entity.
pub(super) fn print_paper(
    w: &mut ServerWorld,
    ada: EntityId,
    at: DVec3,
    pattern: &RadialPattern,
) -> EntityId {
    let before: HashSet<EntityId> = w.solids.bodies.keys().copied().collect();
    let kind = match pattern.kind {
        PartKind::Gear => 0,
        PartKind::Cam => 1,
        PartKind::Wheel => 2,
    };
    let print = PatternPrint {
        name: pattern.name.clone(),
        kind,
        symmetry: pattern.symmetry,
        pitch_radius: pattern.pitch_radius,
        bore_radius: pattern.bore_radius,
        thickness: pattern.thickness,
        points: pattern.sector_points.clone(),
        at,
    };
    // Staging: print is creative-gated (fix round 1 item 11); these
    // worlds stand in for a creative server.
    w.creative = true;
    w.apply(&Command::PrintPattern(print), Some(ada))
        .unwrap_or_else(|why| panic!("the print was refused ({why})"));
    // It comes into her empty hands (ADR-0148); these tests lay it down themselves.
    assert!(w.carried(ada).is_some(), "the sheet is not in her hands");
    w.let_go(ada);
    wait(w, ada, 80);
    let new: Vec<EntityId> = w
        .solids
        .bodies
        .keys()
        .copied()
        .filter(|id| !before.contains(id))
        .collect();
    assert_eq!(new.len(), 1, "one paper sheet came into the world: {new:?}");
    new[0]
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

#[test]
fn print_lays_a_paper_sheet_matching_the_pattern() {
    let (mut w, ada, slab, east, _up, spot) = slab_world("spruce_green");
    let pattern = RadialPattern::gear_guide(12);
    let sheet = paper_sheet(&pattern).expect("the pattern prints");
    let at = w.ground_under(spot + east * 0.9);
    let paper = print_paper(&mut w, ada, at, &pattern);
    let solid = w.solids.bodies[&paper].clone();
    // The contour is marks on the paper body, matching the outline (≤1 mm).
    let top = sheet.half.z;
    for pt in pattern.full_contour() {
        let want = DVec3::new(pt[0], pt[1], top);
        let found = solid
            .marks
            .iter()
            .filter(|m| m.style == MARK_COAL)
            .any(|m| (m.a - want).length() <= 0.001 || (m.b - want).length() <= 0.001);
        assert!(
            found,
            "contour point {want} is marked on the paper: {:?}",
            solid.marks
        );
    }
    assert!(
        solid
            .marks
            .iter()
            .any(|m| m.style == MARK_PRICK && (m.a - DVec3::new(0.0, 0.0, top)).length() <= 0.001),
        "the pattern centre is pricked on the paper: {:?}",
        solid.marks
    );
    // Paper mass is matter data: the sheet's datum, exactly.
    let datum = solid.density * (2.0 * sheet.half.x) * (2.0 * sheet.half.y) * (2.0 * sheet.half.z);
    let rel = ((solid.mass() - datum) / datum).abs();
    assert!(
        rel < 1e-12,
        "printed mass {} vs datum {datum} (rel {rel})",
        solid.mass()
    );
    let printed_mass = solid.mass();
    // Laying on the slab and lifting again moves no matter.
    lay_paper(&mut w, ada, paper, slab, (0.0, 0.0), 0.0);
    let laid = w.solids.bodies[&paper].clone();
    let rel = ((laid.mass() - printed_mass) / printed_mass).abs();
    assert!(rel < 1e-12, "mass conserved across the lay (rel {rel})");
    let (ppos, pturn) = w.piece_world_pose(paper).expect("paper pose");
    pose(&mut w, paper, ppos + DVec3::Z * 0.2, pturn);
    wait(&mut w, ada, 10);
    let lifted = w.solids.bodies[&paper].clone();
    let rel = ((lifted.mass() - printed_mass) / printed_mass).abs();
    assert!(rel < 1e-12, "mass conserved across the lift (rel {rel})");
    // A pattern that cannot print (pitch inside its bore) is refused whole.
    let bad = PatternPrint {
        name: "bad".into(),
        kind: 0,
        symmetry: 12,
        pitch_radius: 0.01,
        bore_radius: 0.05,
        thickness: 0.052,
        points: pattern.sector_points.clone(),
        at,
    };
    assert!(
        w.apply(&Command::PrintPattern(bad), Some(ada)).is_err(),
        "a pattern outside its bore must not print"
    );
}

#[test]
fn pricking_through_a_laid_sheet_marks_the_slab_only() {
    let (mut w, ada, slab, east, _up, spot) = slab_world("spruce_green");
    let pattern = RadialPattern::gear_guide(12);
    let sheet = paper_sheet(&pattern).expect("the pattern prints");
    let at = w.ground_under(spot + east * 0.9);
    let paper = print_paper(&mut w, ada, at, &pattern);
    lay_paper(&mut w, ada, paper, slab, (0.0, 0.0), 0.0);
    let paper_before = w.solids.bodies[&paper].clone();
    let slab_mass = w.solids.bodies[&slab].mass();
    hold(&mut w, ada, recipe_item("awl"));
    let pt = pattern.full_contour()[3];
    let plocal = DVec3::new(pt[0], pt[1], sheet.half.z);
    let expected = paper_point_on_slab(&w, paper, slab, plocal);
    press_at(&mut w, ada, paper, plocal);
    let slab_solid = w.solids.bodies[&slab].clone();
    assert!(
        near_prick(&slab_solid, expected, 0.005),
        "the slab is pricked at the aim {expected}: {:?}",
        slab_solid.marks
    );
    assert_eq!(
        prick_points(&slab_solid).len(),
        1,
        "one prick, nowhere else"
    );
    let rel = ((slab_solid.mass() - slab_mass) / slab_mass).abs();
    assert!(rel < 1e-9, "pricking removes no slab matter (rel {rel})");
    let paper_after = w.solids.bodies[&paper].clone();
    assert_eq!(
        paper_after.marks.len(),
        paper_before.marks.len(),
        "the press marks no paper: {:?} vs {:?}",
        paper_after.marks,
        paper_before.marks
    );
    assert_eq!(
        prick_points(&paper_after).len(),
        1,
        "only the printed centre prick is on the paper"
    );
    let rel = ((paper_after.mass() - paper_before.mass()) / paper_before.mass()).abs();
    assert!(rel < 1e-12, "the paper is not cut by the press (rel {rel})");
}

#[test]
fn pricking_paper_overhanging_the_slab_pricks_air() {
    let (mut w, ada, slab, east, _up, spot) = slab_world("spruce_green");
    let pattern = RadialPattern::gear_guide(12);
    let sheet = paper_sheet(&pattern).expect("the pattern prints");
    let at = w.ground_under(spot + east * 0.9);
    let paper = print_paper(&mut w, ada, at, &pattern);
    // Laid so the pattern's outermost point hangs past the slab's edge.
    lay_paper(&mut w, ada, paper, slab, (0.16, 0.0), 0.0);
    let pt = pattern
        .full_contour()
        .into_iter()
        .max_by(|a, b| a[0].total_cmp(&b[0]))
        .expect("a contour");
    let plocal = DVec3::new(pt[0], pt[1], sheet.half.z);
    let expected = paper_point_on_slab(&w, paper, slab, plocal);
    assert!(
        expected.x > 0.175,
        "the aim {expected} overhangs the slab (half 175 mm)"
    );
    let paper_marks = w.solids.bodies[&paper].marks.len();
    hold(&mut w, ada, recipe_item("awl"));
    press_at(&mut w, ada, paper, plocal);
    let slab_solid = w.solids.bodies[&slab].clone();
    assert!(
        slab_solid.marks.is_empty(),
        "overhanging paper pricks air: no slab mark, no through-slab mark: {:?}",
        slab_solid.marks
    );
    assert_eq!(
        w.solids.bodies[&paper].marks.len(),
        paper_marks,
        "and no mark appears on the paper either"
    );
}

#[test]
fn lifting_and_relaying_the_sheet_pricks_again_at_the_new_lay() {
    let (mut w, ada, slab, east, _up, spot) = slab_world("spruce_green");
    let pattern = RadialPattern::gear_guide(12);
    let sheet = paper_sheet(&pattern).expect("the pattern prints");
    let at = w.ground_under(spot + east * 0.9);
    let paper = print_paper(&mut w, ada, at, &pattern);
    lay_paper(&mut w, ada, paper, slab, (0.0, 0.0), 0.0);
    hold(&mut w, ada, recipe_item("awl"));
    let pt = pattern.full_contour()[3];
    let plocal = DVec3::new(pt[0], pt[1], sheet.half.z);
    let first = paper_point_on_slab(&w, paper, slab, plocal);
    press_at(&mut w, ada, paper, plocal);
    // Lift and re-lay at a new pose: nothing (bond or state) prevents it.
    let (ppos, pturn) = w.piece_world_pose(paper).expect("paper pose");
    pose(&mut w, paper, ppos + DVec3::Z * 0.15, pturn);
    wait(&mut w, ada, 10);
    lay_paper(&mut w, ada, paper, slab, (0.05, -0.04), 0.3);
    let second = paper_point_on_slab(&w, paper, slab, plocal);
    press_at(&mut w, ada, paper, plocal);
    let slab_solid = w.solids.bodies[&slab].clone();
    assert_eq!(
        prick_points(&slab_solid).len(),
        2,
        "both lays pricked: {:?}",
        slab_solid.marks
    );
    assert!(
        near_prick(&slab_solid, first, 0.005),
        "the first pricks remain"
    );
    assert!(
        near_prick(&slab_solid, second, 0.005),
        "the second lay pricks at its own aim {second}"
    );
}
