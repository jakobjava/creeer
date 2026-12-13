//! Building by hand with direct spatial hold and contact-compliant hands (ADR-0036 redesign):
//! - Two posts stood upright (R), lowered into dug holes, set (P), and a beam laid across their
//!   tops and nailed at both ends;
//! - A pole laid across two sills and nailed to both;
//! - A deck board held across two stringers on edge, nailed at each crossing;
//! - A stringer lying flat rolled onto its edge (Z);
//! - A 3 m stringer turned 90° briskly without overshoot;
//! - A 3 m, 27 kg pole stood upright and set in its hole.

use super::builder::{Builder, looking, pole, sill};
use creeer_math::glam::DVec3;
use creeer_net::message::Command;

#[test]
fn two_posts_set_in_their_holes_and_a_beam_nailed_across_their_tops() {
    let mut b = Builder::new();
    let (east, up) = (b.east, b.up);
    let holes = [b.ground(1.3, 0.7), b.ground(1.3, -0.7)];
    for mouth in holes {
        b.dig(mouth, 0.6);
    }
    let posts = [
        b.lay(pole(1.6, 0.05), b.ground(0.0, -1.2), east),
        b.lay(pole(1.6, 0.05), b.ground(0.6, -1.4), east),
    ];
    let beam = b.lay(pole(1.6, 0.03), b.ground(-0.6, -1.4), east);
    b.game.run(60, super::still);
    // Each post: taken, lifted clear, stood up (R), moved over its hole, lowered to its floor,
    // and set (P) while held.
    for (post, mouth) in posts.into_iter().zip(holes) {
        b.take(post);
        // Fixed counts, deliberately not early exits: the seat each post is set from fixes
        // its top's height, and the beam below must touch both tops to be nailed to both;
        // stopping holds on first arrival left the tops differing by enough for it to hover
        // over the far one ("nothing touches it there to fasten to", measured).
        b.hold_centre(mouth + up * 1.1, DVec3::ZERO, 60);
        b.stand_or_lay(looking(east, up));
        b.hold_centre(mouth + up * 0.9, DVec3::ZERO, 90);
        // Lower straight into the hole until its foot rests on the 0.6 m floor.
        b.hold_centre(mouth + up * 0.25, DVec3::ZERO, 120);
        let w = &b.game.server.world;
        let q = w.world.bodies[w.index(post).expect("there")]
            .structure
            .orientation[0];
        let upright = (q * DVec3::X).dot(up).abs();
        println!(
            "post held in its hole: {:.1}° from upright",
            creeer_math::det::acos(upright).to_degrees()
        );
        assert!(upright > 0.95, "it stands: {upright}");
        let deep = (mouth - (b.centre(post) - up * 0.8)).dot(up);
        assert!(deep > 0.3, "its foot {deep:.2} m down");
        b.command(post, mouth, Command::SetPost);
        b.hold_centre(mouth + up * 0.25, DVec3::ZERO, 9 * 60);
        assert!(
            b.game.server.world.carried(b.ada).is_none(),
            "set, let go: {:?}",
            b.told()
        );
    }
    let post_top = |b: &Builder, p: creeer_net::entity::EntityId| {
        let w = &b.game.server.world;
        let s = &w.world.bodies[w.index(p).expect("post")].structure;
        (0..s.node_count())
            .map(|n| s.position[n])
            .max_by(|a, c| a.dot(up).total_cmp(&c.dot(up)))
            .expect("node")
    };
    let tops = posts.map(|p| post_top(&b, p));
    let mid = 0.5 * (tops[0] + tops[1]);
    b.step_towards(mid, 1.2);
    b.take(beam);
    b.align_long_to(tops[1] - tops[0]);
    // Bring just above both tops, then lower gently onto them (beam radius = 3 cm). These
    // stay fixed counts: the beam must settle onto both tops (they differ by the posts'
    // settling), and arriving by centre alone left it hovering over the far top, where the
    // second nail found nothing to fasten to.
    b.hold_centre(mid + up * 0.25, DVec3::ZERO, 90);
    b.hold_centre(mid + up * 0.03, DVec3::ZERO, 120);
    b.nail_at(tops[0] + up * 0.03, &[beam, posts[0]]);
    b.hold_centre(mid + up * 0.03, DVec3::ZERO, 3 * 60);
    b.nail_at(tops[1] + up * 0.03, &[beam]);
    b.game.run(3 * 60, super::still);
    b.game.clients[0].0.command(Command::Drop);
    b.game.run(30, super::still);
    assert!(b.game.server.world.carried(b.ada).is_none(), "let go");
    let parts = [posts[0], posts[1], beam];
    assert_eq!(b.bodies_left(&parts), 1, "one frame: {:?}", b.told());
    let frame = *(parts.iter())
        .find(|p| b.game.server.world.index(**p).is_some())
        .expect("the frame");
    let top = |b: &Builder| {
        let w = &b.game.server.world;
        let s = &w.world.bodies[w.index(frame).expect("there")].structure;
        (0..s.node_count())
            .map(|n| s.position[n].dot(b.up))
            .fold(f64::MIN, f64::max)
    };
    let before = top(&b);
    b.game.run(180, super::still);
    let sank = before - top(&b);
    assert!(sank < 0.02, "sank {sank} m");
}

#[test]
fn a_pole_laid_across_two_logs_and_nailed_to_both() {
    let mut b = Builder::new();
    let (east, up) = (b.east, b.up);
    let stringers = [
        b.lay(sill(), b.ground(1.3, 0.6), east),
        b.lay(sill(), b.ground(1.3, -0.6), east),
    ];
    let deck = b.lay(pole(1.6, 0.03), b.ground(-0.4, -1.4), east);
    b.game.run(90, super::still);
    let tops = stringers.map(|s| b.centre(s) + up * 0.075);
    let mid = 0.5 * (tops[0] + tops[1]);
    b.take(deck);
    b.align_long_to(tops[1] - tops[0]);
    b.hold_centre(mid + up * 0.2, DVec3::ZERO, 60);
    b.hold_centre(mid + up * 0.02, DVec3::ZERO, 120);
    b.nail_at(tops[0] + up * 0.04, &[deck, stringers[0]]);
    b.hold_centre(mid + up * 0.02, DVec3::ZERO, 3 * 60);
    b.nail_at(tops[1] + up * 0.04, &[deck]);
    b.game.run(3 * 60, super::still);
    b.game.clients[0].0.command(Command::Drop);
    b.game.run(30, super::still);
    let parts = [stringers[0], stringers[1], deck];
    assert_eq!(b.bodies_left(&parts), 1, "one deck: {:?}", b.told());
}

/// Kit timber of `size` (length, height, width as it lies), C24 spruce.
fn timber(size: DVec3) -> creeer_sim::items::Item {
    use creeer_sim::items::{Form, Item, Piece};
    Item::Piece(
        Piece::solid("spruce_c24", 420.0, Form::Block { size }),
        Vec::new(),
    )
}

#[test]
fn a_board_nailed_while_held_holds_at_its_last_blow() {
    let mut b = Builder::new();
    let (east, north, up) = (b.east, b.north, b.up);
    let stringers = [-0.2, 0.2].map(|n| {
        let at = b.ground(1.3, n);
        b.lay(timber(DVec3::new(3.0, 0.15, 0.075)), at, east)
    });
    let board = b.lay(
        timber(DVec3::new(1.125, 0.05, 0.15)),
        b.ground(0.0, -1.2),
        north,
    );
    b.game.run(90, super::still);
    let tops = stringers.map(|s| b.centre(s) + up * 0.075);
    let mid = 0.5 * (tops[0] + tops[1]);
    b.take(board);
    b.align_long_to(north);
    b.hold_centre(mid + up * 0.2, DVec3::ZERO, 60);
    b.hold_centre(mid + up * 0.01, DVec3::ZERO, 120);
    b.nail_at(tops[0] + up * 0.05, &[board, stringers[0]]);
    b.hold_centre(mid + up * 0.01, DVec3::ZERO, 150);
    let at_first = b.centre(board);
    assert_eq!(
        b.bodies_left(&stringers),
        1,
        "one with the first: {:?}",
        b.told()
    );
    assert_eq!(b.game.server.world.carried(b.ada), Some(board), "held on");
    b.nail_at(tops[1] + up * 0.05, &[board]);
    b.hold_centre(mid + up * 0.01, DVec3::ZERO, 150);
    assert_eq!(
        b.bodies_left(&stringers),
        0,
        "one with both: {:?}",
        b.told()
    );
    assert_eq!(b.game.server.world.carried(b.ada), Some(board), "held on");
    let held_still = (b.centre(board) - at_first).length();
    b.game.clients[0].0.command(Command::Drop);
    b.game.run(120, super::still);
    let w = &b.game.server.world;
    let s = &w.world.bodies[w.index(board).expect("the deck")].structure;
    let joints = (0..s.element_count())
        .filter(|&e| s.joint_ends(e).is_some())
        .count();
    let moved = (b.centre(board) - at_first).length();
    println!("held still to {held_still:.4} m while nailed; {moved:.4} m off after let go");
    assert_eq!(joints, 2, "{:?}", b.told());
    assert!(held_still < 0.01 && moved < 0.02, "{held_still} {moved}");
}

#[test]
fn a_stringer_lying_flat_is_rolled_onto_its_edge() {
    let mut b = Builder::new();
    let (east, north, up) = (b.east, b.north, b.up);
    let stringer = b.lay(
        timber(DVec3::new(3.0, 0.15, 0.075)),
        b.ground(0.0, -1.2),
        east,
    );
    {
        let w = &mut b.game.server.world;
        let i = w.index(stringer).expect("there");
        let body = &mut w.world.bodies[i];
        body.structure.orientation[0] = creeer_math::glam::DQuat::from_mat3(
            &creeer_math::glam::DMat3::from_cols(east, north, east.cross(north)),
        );
        body.solver.reset_history(&body.structure);
    }
    b.game.run(90, super::still);
    let deep = |b: &Builder| {
        let w = &b.game.server.world;
        let q = w.world.bodies[w.index(stringer).expect("there")]
            .structure
            .orientation[0];
        (q * DVec3::Y).dot(up).abs()
    };
    assert!(deep(&b) < 0.1, "flat to begin with: {}", deep(&b));
    b.take(stringer);
    let ahead = b.ground(1.3, 0.0);
    b.hold_centre(ahead + up * 0.4, DVec3::ZERO, 40);
    b.roll_quarter();
    b.hold_centre(ahead + up * 0.06, DVec3::ZERO, 120);
    let held = deep(&b);
    b.game.clients[0].0.command(Command::Drop);
    b.game.run(120, super::still);
    println!("on edge held {held:.3}, let go {:.3} (cosines)", deep(&b));
    assert!(held > 0.97 && deep(&b) > 0.97, "{held} {}", deep(&b));
}

#[test]
fn a_stringer_taken_across_the_view_is_turned_along_it() {
    let mut b = Builder::new();
    let (east, north, up) = (b.east, b.north, b.up);
    let item = timber(DVec3::new(3.0, 0.15, 0.075));
    let stringer = b.lay(item, b.ground(1.2, 0.0), north);
    b.game.run(90, super::still);
    b.take(stringer);
    let level = looking(east, up);
    // Lift into comfortable carry, then turn 90° along the view (wide two-hand span: crisp!).
    b.dist = 1.8;
    b.align_long_to(east);
    let along = |b: &Builder| {
        let w = &b.game.server.world;
        let q = w.world.bodies[w.index(stringer).expect("there")]
            .structure
            .orientation[0];
        creeer_math::det::acos((q * DVec3::X).dot(east).abs().min(1.0)).to_degrees()
    };
    for tick in 0..120u32 {
        b.hold_in_view(level, DVec3::ZERO, 1);
        if tick % 20 == 0 {
            println!("tick {tick}: {:.1}° off the view", along(&b));
        }
    }
    assert!(along(&b) < 3.0, "{:.1}° off the view", along(&b));
}

#[test]
fn a_heavy_pole_stood_up_and_set_in_its_hole() {
    let mut b = Builder::new();
    let (east, up) = (b.east, b.up);
    let mouth = b.ground(1.4, 0.0);
    b.dig(mouth, 0.7);
    let pole = b.lay(pole(3.0, 0.06), b.ground(0.0, -1.3), east);
    b.game.run(60, super::still);
    b.take(pole);
    // Lift clear of the ground, stand upright (R), and lower into the 0.7 m hole. Each hold
    // stops once its part is there (the counts below are the old fixed ones, kept as caps).
    let lifted = mouth + up * 1.75;
    b.hold_centre_until(lifted, DVec3::ZERO, 90, |b| {
        b.settled_at(pole, lifted, 0.04)
    });
    b.stand_or_lay(looking(east, up));
    let stood = mouth + up * 1.65;
    b.hold_centre_until(stood, DVec3::ZERO, 90, |b| {
        // At the height, still, and upright (R commanded the turn: arriving by centre alone
        // would leave the pole still rotating as it lowers, which its assertions catch).
        let w = &b.game.server.world;
        let q = w.world.bodies[w.index(pole).expect("there")]
            .structure
            .orientation[0];
        b.settled_at(pole, stood, 0.04) && (q * DVec3::X).dot(up).abs() > 0.95
    });
    b.hold_centre_until(mouth + up * 0.85, DVec3::ZERO, 120, |b| {
        let w = &b.game.server.world;
        let q = w.world.bodies[w.index(pole).expect("there")]
            .structure
            .orientation[0];
        let upright = (q * DVec3::X).dot(up).abs();
        let deep = (mouth - (b.centre(pole) - up * 1.5)).dot(up);
        b.settled_at(pole, mouth + up * 0.85, 0.1) && upright > 0.95 && deep > 0.55
    });
    let w = &b.game.server.world;
    let q = w.world.bodies[w.index(pole).expect("there")]
        .structure
        .orientation[0];
    let upright = (q * DVec3::X).dot(up).abs();
    println!(
        "pole held in its hole: {:.1}° from upright",
        creeer_math::det::acos(upright).to_degrees()
    );
    assert!(upright > 0.95, "it stands: {upright}");
    let deep = (mouth - (b.centre(pole) - up * 1.5)).dot(up);
    assert!(deep > 0.55, "its foot {deep:.2} m down");
    b.command(pole, mouth - east * 0.06, Command::SetPost);
    // The 8 s backfill lets go of its own accord (see posts.rs: BACKFILLING): hold until then.
    b.hold_centre_until(mouth + up * 0.85, DVec3::ZERO, 9 * 60, |b| {
        b.game.server.world.carried(b.ada).is_none()
    });
    assert!(
        b.game.server.world.carried(b.ada).is_none(),
        "set, let go: {:?}",
        b.told()
    );
    b.game.run(180, super::still);
    let w = &b.game.server.world;
    let s = &w.world.bodies[w.index(pole).expect("there")].structure;
    let along = |n: usize| s.position[n].dot(up);
    let (low, high) = (0..s.node_count()).fold((0, 0), |(l, h), n| {
        (
            if along(n) < along(l) { n } else { l },
            if along(n) > along(h) { n } else { h },
        )
    });
    let upright = (s.position[high] - s.position[low]).normalize().dot(up);
    assert!(upright > 0.95, "set, it stands: {upright}");
}
