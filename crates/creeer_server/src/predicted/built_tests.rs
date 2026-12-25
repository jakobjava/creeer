//! Running into what is built (ADR-0145): the client's player stops where the server's does, and
//! the bench stays whole and where it was.

use crate::play::one_board::board_world;
use crate::play::scenes::terrain;
use crate::server::tests::Game;
use creeer_math::glam::DVec3;

/// At a run into the bench's long side, held on for a second and a half, then back: as on the
/// screen, so on the server. (On the screen they ran through the bench, 1.2 m past it; the
/// server's came against it with 38 kN, fell, and the bench came apart; the user, 2026-12-25:
/// "it is like some invisible force is acting".)
#[test]
fn who_runs_into_the_bench_stops_there_on_both_sides() {
    let (mut w, site) = board_world(terrain());
    let feet = w.ground_under(site.cog.at(0.1, 0.0, -4.0));
    w.set_spawn(feet);
    let north = site.cog.north;
    let at = |game: &Game, id| {
        let i = game.server.world.index(id).expect("there");
        game.server.world.world.bodies[i].structure.position[0] - site.cog.ground
    };
    let mut game = Game::new(w);
    game.join("ada", None);
    game.run(60, |_| (DVec3::ZERO, false));
    let ada = game.clients[0].0.welcome.as_ref().unwrap().avatar;
    let board = at(&game, site.board);
    let count = game.server.world.ids().len();
    let (mut apart, mut nearest) = (0.0f64, f64::MIN);
    for _ in 0..180 {
        game.tick(|_| (north * 6.5, false));
        let here = at(&game, ada);
        let shown = (game.clients[0].0.predicted.as_ref())
            .and_then(|p| p.avatar_position())
            .expect("predicted");
        apart = apart.max((shown - site.cog.ground - here).length());
        nearest = nearest.max(here.dot(north));
        let person = game.server.world.person(ada).unwrap();
        assert!(!person.fallen(), "knocked down");
    }
    let moved = (at(&game, site.board) - board).length();
    println!("{nearest:.2} m at the nearest, {apart:.3} m apart, the board moved {moved:.3} m");
    assert!(
        (-0.75..-0.3).contains(&nearest),
        "{nearest} m from its middle"
    );
    assert!(apart < 0.15, "the screen {apart} m from the server");
    assert!(moved < 0.05, "the board moved {moved} m");
    assert_eq!(game.server.world.ids().len(), count, "it came apart");
    let was = at(&game, ada);
    game.run(90, |_| (north * -3.0, false));
    assert!((at(&game, ada) - was).dot(north) < -2.0, "held fast");
}
