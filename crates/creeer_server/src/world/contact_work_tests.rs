//! Integration tests for unified `ContactWork` (`ADR-0046`): grain-cleaving a felled log into
//! two independent solid bodies with `Command::TurnBlade(true)`, plus bow-saw kerf cutting.

use super::trees_tests::{feller, put, wait};
use super::*;

#[test]
fn felled_limbed_log_cleaves_along_grain_into_two_solid_halves() {
    let (mut w, ada, t, tree, _east) = feller();
    let piece = creeer_sim::trees::Part {
        species: t.species,
        seed: t.seed,
        dbh: t.dbh,
        from: 0.5,
        to: 2.0_f64.min(tree.crown_base - 0.1).max(1.4),
        cut: tree
            .nodes
            .iter()
            .map(|n| u8::try_from(n.branches.len()).unwrap_or(0))
            .collect(),
    };
    let spawn = w.spawn();
    let feet = w.ground_under(spawn);
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    let horiz_turn =
        creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, east.cross(up).normalize());
    let hull = tree.part_hull(&piece);
    let body = super::felling::part_body(
        &tree,
        &piece,
        &hull,
        (feet + east * 0.7 + up * 0.25, horiz_turn),
    )
    .expect("log body");
    let log_id = w.add_body(body, None);
    w.trees.parts.insert(log_id, piece);
    wait(&mut w, ada, 30);
    // Turn blade 90° along the grain (`Y` key -> Command::TurnBlade(true)) and strike!
    // A wedge's crack runs its energy reach along the grain from the blow
    // (~1.3 m for this axe on a 1.5 m log, centred on the hit), so riving
    // is successive blows walking along the log: each station's crack
    // overlaps the last until the split runs end to end (M1: bounded
    // patches, never an infinite plane). Blows are delivered through
    // `contact_body` directly (the swing path's landing) at the axe's
    // full reduced-mass energy (~200 J, `strikes.rs`), so the log's pose
    // does not wander between stations.
    w.apply(&Command::TurnBlade(true), Some(ada)).unwrap();
    w.apply(&Command::Wield { tool: Some(2) }, Some(ada))
        .unwrap();
    // Three stations: a blow aimed inside a previous crack's groove
    // meets only void, so stations sit a crack-reach apart, tip to tip.
    for station in [-0.7, 0.0, 0.7] {
        let Some(&target_id) = w
            .trees
            .parts
            .keys()
            .next()
            .or_else(|| w.solids.bodies.keys().next())
        else {
            break;
        };
        let (p, orient) = {
            let s = &w.world.bodies[w.index(target_id).unwrap()].structure;
            (s.position[0], s.orientation[0])
        };
        let up_p = p.normalize();
        // Aim at this station along the log (local +Z is its axis) on the
        // staged solid — the same geometry the strike will meet.
        let at = w
            .ensure_solid(target_id)
            .and_then(|(sol, align)| {
                let turn = orient * align;
                let inv = turn.conjugate();
                sol.raycast(
                    inv * (up_p * 1.0) + DVec3::new(0.0, 0.0, station),
                    inv * (-up_p),
                    3.0,
                )
                .map(|h| p + turn * h.point)
            })
            .unwrap_or_else(|| p + up_p * tree.radius(1.0));
        let out = w.contact_body(ada, target_id, (at, -up_p), (200.0, Some(2)));
        assert!(
            out.is_some_and(|v| v > 0.0),
            "station {station:.2} must bite, got {out:?} (notes {:?})",
            w.take_notes()
        );
        if w.solids.bodies.len() >= 2 {
            break;
        }
    }
    assert!(
        w.solids.bodies.len() >= 2,
        "turning blade along grain must cleave the log into >= 2 solid halves, got {}",
        w.solids.bodies.len()
    );
}

/// A loose rod (1.2 m spruce stick) laid beside ada, with the world-+X
/// rod axis and a surface strike point on top of it.
fn loose_rod(w: &mut ServerWorld, ada: EntityId) -> (EntityId, DVec3, DVec3, DVec3) {
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(w, ada, feet);
    wait(w, ada, 10);
    let stick = creeer_sim::items::Piece::solid(
        "spruce_green",
        800.0,
        creeer_sim::items::Form::Rod {
            radius: 0.02,
            length: 1.2,
        },
    );
    let at = feet + up * 0.05 + east * 0.6;
    let id = w.add_item(creeer_sim::items::Item::Piece(stick, Vec::new()), at, false);
    let s = &w.world.bodies[w.index(id).unwrap()].structure;
    let (pos, turn) = (s.position[0], s.orientation[0]);
    let axis = turn * DVec3::X;
    let up_on_rod = (up - axis * up.dot(axis)).normalize();
    let top = pos + up_on_rod * 0.02;
    (id, top, -up, axis)
}

/// C6: tapping a lying stick with bare hands must not rotate its physics
/// body. Promotion to a `+Z` stem used to rotate the body in place
/// before any cut was committed, so a blunt tap left the collision
/// broadside-on where the drawn stick was not.
#[test]
fn c6_blunt_tap_on_a_rod_leaves_its_pose_and_kind_alone() {
    let (mut w, ada, _t, _tree, _east) = feller();
    let (id, top, way, axis0) = loose_rod(&mut w, ada);
    let out = w.contact_body(ada, id, (top, way), (20.0, None));
    assert_eq!(out, Some(0.0), "bare hands only bruise the stick");
    let s = &w.world.bodies[w.index(id).unwrap()].structure;
    let axis1 = s.orientation[0] * DVec3::X;
    assert!(
        (axis1 - axis0).length() < 1e-9,
        "rod axis moved on an uncommitted hit: {axis0:?} -> {axis1:?}"
    );
    assert!(
        w.items.bodies.contains_key(&id),
        "an uncommitted promotion must leave the item registry alone"
    );
    assert!(
        !w.solids.bodies.contains_key(&id),
        "the stick must not become a solid before a cut commits"
    );
}

/// C6 (commit side) and H8: a real axe notch commits the promotion: the
/// stem (+Z solid frame) then lies exactly along the rod's original
/// +X axis, and the solid's mass is the rod's analytic pi r^2 L rho
/// minus the notch chips, not the inscribed octagon's 90% of it.
#[test]
fn c6_and_h8_committed_rod_cut_aligns_the_stem_and_keeps_the_mass() {
    let (mut w, ada, _t, _tree, _east) = feller();
    let (id, top, way, axis0) = loose_rod(&mut w, ada);
    w.apply(&Command::Wield { tool: Some(2) }, Some(ada))
        .unwrap();
    let analytic = std::f64::consts::PI * 0.02 * 0.02 * 1.2 * 800.0;
    let out = w.contact_body(ada, id, (top, way), (95.0, Some(2)));
    assert!(
        out.is_some_and(|v| v > 0.0),
        "the axe must bite the rod, got {out:?}"
    );
    let solid = w
        .solids
        .bodies
        .get(&id)
        .expect("committed cut promotes the rod to a solid")
        .clone();
    assert!(!w.items.bodies.contains_key(&id));
    let s = &w.world.bodies[w.index(id).unwrap()].structure;
    let stem_axis = s.orientation[0] * DVec3::Z;
    assert!(
        (stem_axis - axis0).length() < 1e-6,
        "stem axis {stem_axis:?} must lie along the rod axis {axis0:?}"
    );
    let removed_mass = out.unwrap() * solid.density;
    let expected = analytic - removed_mass;
    let rel = (solid.mass() - expected).abs() / expected;
    assert!(
        rel < 0.01,
        "solid mass {} vs analytic-minus-notch {expected} (rel {rel})",
        solid.mass()
    );
}
