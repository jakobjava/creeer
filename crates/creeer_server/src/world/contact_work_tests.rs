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
    // Chock the log against a rock on the side away from ada, as a player
    // wedges a log against a stone before riving: each swing's impulse
    // would otherwise roll the round log metres during the raise, fanning
    // every crack plane away from the last.
    {
        let (p, orient) = {
            let s = &w.world.bodies[w.index(log_id).unwrap()].structure;
            (s.position[0], s.orientation[0])
        };
        let side = (orient * DVec3::X - east * (orient * DVec3::X).dot(east)).normalize();
        let rock = creeer_sim::items::Piece::solid(
            "granite",
            2650.0,
            creeer_sim::items::Form::Lump {
                size: DVec3::splat(0.6),
            },
        );
        w.add_item(
            creeer_sim::items::Item::Piece(rock, Vec::new()),
            p - side * 0.45,
            false,
        );
        wait(&mut w, ada, 60);
    }
    // Turn blade 90° along the grain (`Y` key -> Command::TurnBlade(true)) and strike!
    // A wedge's crack runs its energy reach along the grain from the blow
    // (the calibrated reach for this axe on a 1.5 m log, centred on the
    // hit), so riving is successive player swings walking along the log:
    // each station's crack overlaps the last until the split runs end to
    // end (bounded patches, never an infinite plane; ADR-0052). Stations
    // run centre, ends, then mid-spans; a swing aimed inside an earlier
    // crack's groove meets only void and whiffs harmlessly.
    w.apply(&Command::TurnBlade(true), Some(ada)).unwrap();
    let mut station = -0.78;
    while station <= 0.78 && w.solids.bodies.len() < 2 {
        // Each swing's impulse can roll the log metres during its raise,
        // so a station may take a few swings, re-aimed from the settled
        // pose each time, exactly as a player re-aims at a rolling log.
        // Stations sit 0.04 m apart (this blow's crack reach at this
        // incidence is only ~0.1 m): a swing aimed inside an earlier
        // crack's groove whiffs or grazes bark, and the next station
        // beyond the crack tip bites.
        for _attempt in 0..3 {
            let Some(&target_id) = w
                .trees
                .parts
                .keys()
                .next()
                .or_else(|| w.solids.bodies.keys().next())
            else {
                break;
            };
            wait(&mut w, ada, 60);
            let (p, orient) = {
                let s = &w.world.bodies[w.index(target_id).unwrap()].structure;
                (s.position[0], s.orientation[0])
            };
            // Stand beside this station at a fixed body-relative offset
            // (the chock keeps the log's pose frozen): every swing then
            // arrives with the same body-frame geometry — the same crack
            // plane — instead of fanning with the terrain height under
            // each station. `put` teleports the avatar to the feet point;
            // no ground snap, so the offset is exact.
            let g = p + orient * DVec3::new(0.7, 0.0, station);
            put(&mut w, ada, g);
            wait(&mut w, ada, 10);
            let (p, orient) = {
                let s = &w.world.bodies[w.index(target_id).unwrap()].structure;
                (s.position[0], s.orientation[0])
            };
            let at = w
                .ensure_solid(target_id)
                .and_then(|(sol, align)| {
                    let turn = orient * align;
                    sol.raycast(DVec3::new(1.0, 0.0, station), DVec3::NEG_X, 3.0)
                        .map(|h| p + turn * h.point)
                })
                .unwrap_or_else(|| p + orient * DVec3::new(tree.radius(1.0), 0.0, station));
            #[allow(clippy::cast_precision_loss)]
            let now = w.tick as f64;
            // A strike the avatar cannot reach from here (the log settled
            // a little during the wait) is a whiff, not a test failure:
            // the next attempt re-puts and re-aims.
            let swung = w
                .apply(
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
                .is_ok();
            if !swung {
                continue;
            }
            // A full swing cycle (2 s) plus margin, so the next swing is ready.
            wait(&mut w, ada, 180);
            let notes = w.take_notes();
            let bit = notes.iter().any(|(_, n)| n.contains("split"));
            if w.solids.bodies.len() >= 2 || bit {
                break;
            }
        }
        station += 0.04;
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

/// ADR-00XX orphan regression: an edited solid saved and loaded comes
/// back *as a solid* — its current cells intact, replicated, and cuttable
/// through `commit_solid` — never an anonymous hull that forgot its shape.
#[test]
fn an_edited_solid_round_trips_and_stays_cuttable_after_load() {
    use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody, SolidCut};
    let (mut w, _ada, _t, _tree, _east) = feller();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let wedge = |point: DVec3, into: DVec3| SolidCut::Wedge {
        point,
        into,
        edge: DVec3::Y,
        depth: 0.03,
        half_angle: 0.4,
        half_width: 0.08,
        surface: FaceSurface::CutWood,
    };
    let mut solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.10, 0.10),
            surface: FaceSurface::CutWood,
        },
        "spruce_green",
        450.0,
        Some(DVec3::X),
    );
    assert!(
        solid
            .apply(wedge(DVec3::new(0.15, 0.0, 0.0), DVec3::NEG_X))
            .changed
    );
    let body =
        super::solids::body_for_solid(&solid, feet + up * 0.5, creeer_math::glam::DQuat::IDENTITY)
            .expect("solid body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid.clone());
    let played = solid.cells();
    let save = w.to_save();
    let mut back = ServerWorld::from_save(
        creeer_data::Data::base(),
        creeer_sim::save::Save::from_bytes(&save.to_bytes()).expect("save reads"),
        super::tests::terrain(),
    );
    let loaded = back
        .solids
        .bodies
        .get(&id)
        .expect("the solid must survive save/load (no orphan hull)");
    assert_eq!(loaded.cells().len(), played.len());
    for (a, b) in loaded.cells().iter().zip(played.iter()) {
        assert_eq!(a.vertices, b.vertices, "loaded cells differ from played");
        assert_eq!(a.faces, b.faces, "loaded faces differ from played");
    }
    assert!(
        back.solid_drawn(id).is_some(),
        "loaded solid must replicate"
    );
    // Cuttable again: a fresh cut commits and removes matter.
    let mut again = loaded.clone();
    let vol_before = again.volume();
    let cut2 = wedge(DVec3::new(-0.15, 0.0, 0.0), DVec3::X);
    assert!(again.apply(cut2.clone()).changed);
    assert!(again.volume() < vol_before - 1e-9, "loaded solid must cut");
    assert_eq!(
        back.commit_solid(id, again, Some(cut2)),
        1,
        "commit must rebuild one body"
    );
    let after = back.solids.bodies.get(&id).expect("still a solid");
    assert!(after.volume() < vol_before - 1e-9);
}

/// ADR-00XX rule (e) live, end to end through server and client: a cut
/// committed on the server reaches the client as one `SolidCut` message
/// (no whole-shape re-tell queued), the client applies it to its cached
/// solid bit-identically, and a revision gap resyncs from the whole shape.
#[test]
fn a_solid_change_reaches_the_client_as_a_cut_message() {
    use crate::server::tests::{Game, still};
    use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody, SolidCut};
    let (mut w, _ada, _t, _tree, _east) = feller();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.10, 0.10),
            surface: FaceSurface::CutWood,
        },
        "spruce_green",
        450.0,
        Some(DVec3::X),
    );
    let body =
        super::solids::body_for_solid(&solid, feet + up * 0.5, creeer_math::glam::DQuat::IDENTITY)
            .expect("solid body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid.clone());
    let mut game = Game::new(w);
    game.join("ada", None);
    game.run(60, still);
    let client = &game.clients[0].0;
    assert!(
        client.solids.contains_key(&id),
        "client must be seeded whole on spawn"
    );
    assert_eq!(client.solids[&id].revision, solid.revision);
    // One cut on the server, committed with its message.
    let wedge = SolidCut::Wedge {
        point: DVec3::new(0.15, 0.0, 0.0),
        into: DVec3::NEG_X,
        edge: DVec3::Y,
        depth: 0.03,
        half_angle: 0.4,
        half_width: 0.08,
        surface: FaceSurface::CutWood,
    };
    {
        let world = &mut game.server.world;
        let mut s = world.solids.bodies.get(&id).expect("server solid").clone();
        assert!(s.apply(wedge.clone()).changed);
        assert_eq!(world.commit_solid(id, s, Some(wedge.clone())), 1);
        assert_eq!(world.solids.cut_notes.len(), 1, "one cut message queued");
        assert!(
            !world.changed.contains(&id),
            "no whole-shape re-tell may be queued for a messaged cut"
        );
    }
    game.run(60, still);
    let server_solid = game
        .server
        .world
        .solids
        .bodies
        .get(&id)
        .expect("server solid");
    let client = &game.clients[0].0;
    let held = client.solids.get(&id).expect("client solid cache");
    assert_eq!(held.revision, server_solid.revision);
    assert_eq!(held.cells().len(), server_solid.cells().len());
    for (a, b) in held.cells().iter().zip(server_solid.cells().iter()) {
        assert_eq!(a.vertices, b.vertices, "client cells must match server");
        assert_eq!(a.faces, b.faces, "client faces must match server");
    }
    assert!(
        matches!(client.kinds.get(&id), Some(creeer_net::entity::Kind::Solid(sol)) if sol.revision == server_solid.revision),
        "the kind the client draws must be in step"
    );
    // A revision gap (a message that does not follow): the cache is
    // dropped, the whole shape is asked for, and it comes back whole.
    let bogus = wedge.clone();
    game.clients[0].0.solid_cut(
        id,
        server_solid.revision + 5,
        &super::solids::encode_cut(&bogus),
    );
    assert!(
        !game.clients[0].0.solids.contains_key(&id),
        "gap must drop the cache"
    );
    game.run(90, still);
    let server_solid = game
        .server
        .world
        .solids
        .bodies
        .get(&id)
        .expect("server solid");
    let held = game.clients[0]
        .0
        .solids
        .get(&id)
        .expect("whole shape must resync the cache");
    assert_eq!(held.revision, server_solid.revision);
    assert_eq!(held.cells().len(), server_solid.cells().len());
    for (a, b) in held.cells().iter().zip(server_solid.cells().iter()) {
        assert_eq!(a.vertices, b.vertices, "resynced cells must match server");
        assert_eq!(a.faces, b.faces, "resynced faces must match server");
    }
}
