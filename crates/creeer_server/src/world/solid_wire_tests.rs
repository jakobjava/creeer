//! ADR-0057 server tests: edited solids survive save/load
//! cuttable (orphan regression) and changes reach clients as per-cut
//! wire messages (rule e), end to end through server and client.

use super::*;

/// ADR-0057 orphan regression: an edited solid saved and loaded comes
/// back *as a solid* — its current cells intact, replicated, and cuttable
/// through `commit_solid` — never an anonymous hull that forgot its shape.
#[test]
fn an_edited_solid_round_trips_and_stays_cuttable_after_load() {
    use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody, SolidCut};
    let mut w = super::tests::world();
    let _ada = ();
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
    let body = super::solids::body_for_solid(
        &solid,
        feet + up * 0.5,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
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

/// ADR-0057 rule (e) live, end to end through server and client: a cut
/// committed on the server reaches the client as one `SolidCut` message
/// (no whole-shape re-tell queued), the client applies it to its cached
/// solid bit-identically, and a revision gap resyncs from the whole shape.
#[test]
fn a_solid_change_reaches_the_client_as_a_cut_message() {
    use crate::server::tests::{Game, still};
    use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody, SolidCut};
    let mut w = super::tests::world();
    let _ada = ();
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
    let body = super::solids::body_for_solid(
        &solid,
        feet + up * 0.5,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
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

/// End to end (ADR-0046 addendum one-tree-look, REVIEW-4 #5): a stem solid's stored
/// pith axis survives the wire — seeded whole, carried through a per-cut message plus
/// the client's deterministic recenter, and through a gap resync — bit-identical to
/// the server's axis (eccentricity included, so a dropped axis that fell back to ring
/// centres would read the offset as zero and fail).
#[test]
fn a_stems_pith_survives_the_wire() {
    use crate::server::tests::{Game, still};
    use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody, SolidCut, StemRing};
    let mut w = super::tests::world();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    // A bowed stem (centres drift +x) with pith offset a further 2 cm +x (lean
    // eccentricity): the offset is what a derived-from-rings axis would lose.
    let rings: Vec<StemRing> = (0..6)
        .map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let z = (k as f64) * 0.8 - 2.0;
            StemRing {
                center: DVec3::new(0.03 * z, 0.0, z),
                radius: 0.14 - 0.01 * z.abs(),
            }
        })
        .collect();
    let mut solid = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: rings.clone(),
            sides: 20,
            bark: true,
            r#gen: creeer_sim::solid::STEM_GEN,
        },
        "spruce_green",
        450.0,
        Some(DVec3::Z),
    );
    solid.pith = rings
        .iter()
        .map(|r| r.center + DVec3::new(0.02, 0.0, 0.0))
        .collect();
    let body = super::solids::body_for_solid(
        &solid,
        feet + up * 0.5,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
    .expect("solid body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid.clone());
    let mut game = Game::new(w);
    game.join("ada", None);
    game.run(60, still);
    let client_pith = |game: &Game| {
        game.clients[0]
            .0
            .solids
            .get(&id)
            .expect("client solid cache")
            .pith
            .clone()
    };
    assert_eq!(
        client_pith(&game),
        solid.pith,
        "seeded whole, pith included"
    );
    // One cut on the server, committed with its message (commit recentres both sides).
    let wedge = SolidCut::Wedge {
        point: DVec3::new(0.14, 0.0, 0.0),
        into: DVec3::NEG_X,
        edge: DVec3::Z,
        depth: 0.04,
        half_angle: 0.4,
        half_width: 0.1,
        surface: FaceSurface::CutWood,
    };
    {
        let world = &mut game.server.world;
        let mut s = world.solids.bodies.get(&id).expect("server solid").clone();
        assert!(s.apply(wedge.clone()).changed);
        assert_eq!(world.commit_solid(id, s, Some(wedge.clone())), 1);
    }
    game.run(60, still);
    let server_solid = game
        .server
        .world
        .solids
        .bodies
        .get(&id)
        .expect("server solid");
    assert_eq!(
        client_pith(&game),
        server_solid.pith,
        "pith identical after cut message + recenter"
    );
    assert!(
        (client_pith(&game)[3].x - rings[3].center.x).abs() > 0.015,
        "the eccentricity offset survived (not re-derived ring centres)"
    );
    // Gap resync whole carries it too.
    game.clients[0].0.solid_cut(
        id,
        server_solid.revision + 5,
        &super::solids::encode_cut(&wedge),
    );
    game.run(90, still);
    let server_solid = game
        .server
        .world
        .solids
        .bodies
        .get(&id)
        .expect("server solid");
    assert_eq!(
        client_pith(&game),
        server_solid.pith,
        "pith identical after resync"
    );
}
