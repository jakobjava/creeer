//! Integration tests for unified `ContactWork` (`ADR-0046`): grain-cleaving a felled log into
//! two independent solid bodies with `Command::TurnBlade(true)`, plus bow-saw kerf cutting.

use super::trees_tests::{feller, put, stand, wait};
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

#[test]
fn a_saved_notch_replays_at_the_depth_it_was_played() {
    // LAWS 4/10 (ADR-0048): the depth a player chops into a standing tree
    // must be the depth a save keeps and a load rebuilds. The played depth
    // is measured on the live solid along the notch's azimuth; the
    // replayed depth the same way on the solid rebuilt from the
    // loaded Cut summary, exactly as the next strike would build it.
    let (mut w, ada, t, tree, east) = feller();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    for _ in 0..4 {
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        w.apply(
            &Command::StrikeTree {
                tree: t.id,
                height: 0.7,
                started: now,
            },
            Some(ada),
        )
        .unwrap();
        wait(&mut w, ada, 120);
    }
    // Measure along the notch's own azimuth in stem-local space (the tree's
    // yaw is arbitrary, so world east is not local +X).
    let measure = |solid: &creeer_sim::solid::SolidBody, azimuth: f64| -> f64 {
        let dir = DVec3::new(
            creeer_math::det::cos(azimuth),
            creeer_math::det::sin(azimuth),
            0.0,
        );
        solid
            .raycast(DVec3::new(0.0, 0.0, 0.7) + dir * (r + 0.6), -dir, 2.0)
            .map_or(2.0 * r, |h| r - h.point.dot(dir))
    };
    let azimuth = w
        .trees
        .cuts
        .get(&t.id)
        .and_then(|c| c.notches.first())
        .map(|n| n.0)
        .expect("four landed blows must leave a cut");
    let played = measure(
        w.solids.standing.get(&t.id).expect("the played solid"),
        azimuth,
    );
    println!("played depth {played:.3} m (radius {r:.3})");
    assert!(played > 0.03, "four blows must bite: {played}");
    let save = w.to_save();
    let back = ServerWorld::from_save(
        creeer_data::Data::base(),
        creeer_sim::save::Save::from_bytes(&save.to_bytes()).unwrap(),
        super::tests::terrain(),
    );
    assert_eq!(back.trees.cuts, w.trees.cuts);
    let cut = back.trees.cuts.get(&t.id).expect("the loaded cut");
    let recorded = cut.notches(r)[0].depth;
    let (standing2, grown2) = back.standing(t.id).expect("the loaded tree");
    let forest = back.forest().expect("trees");
    let wood = forest.species[usize::from(standing2.species)].wood.clone();
    let replayed_solid = super::spawn::standing_stem_solid(&grown2, &wood, cut.z, Some(cut));
    let replayed = measure(&replayed_solid, azimuth);
    println!("recorded {recorded:.3} m, replayed {replayed:.3} m");
    // The recorded depth is the played depth by construction (the stored
    // volume is its legacy notch volume); the rebuilt solid's notch must
    // measure the same within the facet tolerance of the raycast.
    assert!(
        (recorded - played).abs() <= 0.015_f64.max(0.25 * played),
        "recorded {recorded} vs played {played}"
    );
    assert!(
        (replayed - played).abs() <= 0.02_f64.max(0.3 * played),
        "replayed {replayed} vs played {played}"
    );
}
