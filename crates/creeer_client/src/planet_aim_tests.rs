//! The crosshair names what it is on (the user's play, 2026-12-11, audit `aim-and-hit.md`
//! RC1): a trunk squarely under the crosshair a metre away, with nothing behind it within
//! reach, is still named — the look ray needs no background hit to see a tree.

use super::*;
use creeer_math::glam::DVec3;
use creeer_net::message::AvatarInput;
use creeer_sim::trees::spine;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn crosshair_on_a_trunk_with_no_ground_behind_it_still_names_the_tree() {
    // A hosted world whose avatar has been walked to a trunk on the server (fast steps,
    // no real time), then hosted here as the client sees it.
    let data = crate::content::data();
    let terrain =
        creeer_server::world::load_terrain(&data, crate::planet_net::PLANET).expect("terrain");
    let mut world = creeer_server::world::ServerWorld::new(
        Arc::clone(&data),
        Arc::clone(&terrain),
        crate::planet_net::PLANET,
    );
    // "player" is the hosted client's own name (`planet_net::PLAYER`).
    let ada = world.avatar_of("player");
    let forest = Arc::clone(world.forest().expect("the packs have trees"));
    let spawn = world.spawn();
    let mut near: Vec<creeer_sim::trees::Standing> = forest
        .cells_near(spawn, 80.0)
        .into_iter()
        .flat_map(|c| forest.in_cell(&terrain, c))
        .filter(|t| t.dbh >= 0.15)
        .collect();
    near.sort_by(|a, b| {
        (a.base - spawn)
            .length()
            .total_cmp(&(b.base - spawn).length())
    });
    // The first tree with open ground behind it: from where she will stand, looking at
    // chest height on the trunk, no ground within 6.5 m along the ray (RC1's staging).
    let staged = |cand: &creeer_sim::trees::Standing| -> bool {
        let tree = forest.grow(cand);
        let species = &forest.species[usize::from(cand.species)];
        let leaned = spine::leaned_stem_turn(cand.turn, cand.seed, species.form.trunk_curve);
        let up = cand.base.normalize();
        let side = (spawn - cand.base).reject_from(up).normalize_or(DVec3::X);
        let feet = world.ground_under(cand.base + side * 0.9);
        let eye = feet + up * 1.62;
        let on_axis = tree.centreline_at(1.62);
        let from = (leaned.conjugate() * (eye - cand.base) - on_axis)
            .reject_from(DVec3::Z)
            .normalize_or(DVec3::X);
        let point = cand.base + leaned * (on_axis + from * tree.surface_radius(1.62));
        let dir = (point - eye).normalize_or(DVec3::X);
        let mut s = 0.0;
        while s < 6.5 {
            if terrain.density(eye + dir * s) < 0.02 {
                return false;
            }
            s += 0.1;
        }
        true
    };
    let t = *near
        .iter()
        .find(|c| staged(c))
        .expect("a tree with open ground behind it");
    // Walk at the trunk until she stands against it (the trunk statics stop her there).
    let to = t.base - spawn;
    let flat = (to - spawn.normalize() * to.dot(spawn.normalize())).normalize_or(DVec3::X);
    let walk = flat * 3.0;
    for _ in 0..1200 {
        world.steer(
            ada,
            &AvatarInput {
                walk,
                ..Default::default()
            },
        );
        world.step();
    }
    for _ in 0..60 {
        world.steer(ada, &AvatarInput::default());
        world.step();
    }

    let mut view = crate::planet_view::PlanetView::hosting(world).expect("hosting");
    view.walking = true;
    let joined = Instant::now();
    while view.session.connection.status() != &creeer_server::client::Status::Joined {
        assert!(joined.elapsed() < Duration::from_secs(15), "never joined");
        view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(Duration::from_millis(10));
    }
    for _ in 0..20 {
        view.session
            .update(0.016, (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(Duration::from_millis(5));
    }
    let avatar = view.session.connection.avatar().expect("avatar");
    let centre = avatar.position;
    let up = centre.normalize();
    let eye = reach::eye(centre, up);
    view.update_trees(eye);
    let trees = view.trees.as_ref().expect("trees about");
    let (standing, forest) = trees.standing(t.id).expect("the tree she stands at");
    let grown = forest.grow(&standing);
    let species = &forest.species[usize::from(standing.species)];
    let leaned = spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
    // Chest height on the bowed trunk, facing her: pitched a few degrees from level, so
    // the ground behind the trunk is metres past the aim length (nothing within reach
    // behind it at all).
    let z = 1.62;
    let on_axis = grown.centreline_at(z);
    let eye_local = leaned.conjugate() * (eye - standing.base);
    let from = (eye_local - on_axis)
        .reject_from(DVec3::Z)
        .normalize_or(DVec3::X);
    let point = standing.base + leaned * (on_axis + from * grown.surface_radius(z));
    let dir = (point - eye).normalize_or(DVec3::X);
    let camera = crate::planet_view::place(eye, dir);
    let hands = reach::hands(centre, up);
    let length = (camera.position - hands).length() + reach::REACH + 2.0;
    assert!(
        (point - hands).length() <= reach::REACH,
        "staged point {} m from the hands, beyond reach",
        (point - hands).length()
    );
    assert!(
        view.session
            .connection
            .aim_skipping(camera.position, camera.forward(), length, None)
            .is_none(),
        "staged with a body/ground hit within {length:.1} m behind the trunk"
    );
    let got = target(&view, &camera).expect("the crosshair names the trunk");
    assert_eq!(
        got.tree.map(|(id, _)| id),
        Some(t.id),
        "the tree under the crosshair, got {got:?}"
    );
    assert!(got.in_reach, "and within reach");
    // Once felled, the stump under the same crosshair offers no tree strike (the server
    // refuses one there): it is aimed at as whatever lies behind it, never as a tree.
    view.session.connection.trees.insert(
        t.id,
        creeer_net::message::TreeCut {
            id: t.id,
            z: 0.8,
            notches: Vec::new(),
            felled: true,
            solid: Vec::new(),
        },
    );
    let on_stump = target(&view, &camera);
    assert!(
        on_stump.as_ref().is_none_or(|g| g.tree.is_none()),
        "a felled stump offers no tree strike, got {on_stump:?}"
    );
}
