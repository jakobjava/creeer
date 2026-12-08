//! Integration tests for unified `ContactWork` (`ADR-0046`): grain-cleaving a felled log into
//! two independent solid bodies with `Command::TurnBlade(true)`, plus bow-saw kerf cutting.

use super::trees_tests::{feller, put, wait};
use super::*;
use creeer_net::message::Target;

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
    w.apply(&Command::TurnBlade(true), Some(ada)).unwrap();
    for _ in 0..8 {
        let Some(&target_id) = w
            .trees
            .parts
            .keys()
            .next()
            .or_else(|| w.solids.bodies.keys().next())
        else {
            break;
        };
        let p = w.world.bodies[w.index(target_id).unwrap()]
            .structure
            .position[0];
        let g = w.ground_under(p + east * 0.7);
        put(&mut w, ada, g);
        wait(&mut w, ada, 10);
        let s = &w.world.bodies[w.index(target_id).unwrap()].structure;
        let p = s.position[0];
        let up_p = p.normalize();
        let at = w
            .solids
            .bodies
            .get(&target_id)
            .and_then(|sol| {
                let inv = s.orientation[0].conjugate();
                sol.raycast(inv * (up_p * 1.0), inv * (-up_p), 3.0)
                    .map(|h| p + s.orientation[0] * h.point)
            })
            .unwrap_or_else(|| p + up_p * tree.radius(1.0));
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        w.apply(
            &Command::Strike {
                target: Target {
                    body: Some(target_id),
                    at,
                    seen: now,
                },
                started: now,
            },
            Some(ada),
        )
        .unwrap();
        wait(&mut w, ada, 120);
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
