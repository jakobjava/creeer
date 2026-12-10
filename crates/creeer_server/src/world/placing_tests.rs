//! Tests for kinematic placement carry (`Command::TakeToPlace`, `Command::Place`, `Command::Drop`).

use super::building_tests::{fasten, wait};
use super::tests::world;
use super::*;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::message::{Command, Target};

fn target_of(w: &ServerWorld, id: EntityId) -> Target {
    let i = w.index(id).expect("body exists");
    let pos = w.world.bodies[i].structure.position[0];
    #[allow(clippy::cast_precision_loss)]
    Target {
        body: Some(id),
        at: pos,
        seen: w.tick as f64,
    }
}

#[test]
fn take_to_place_and_place_conserves_mass_and_spawns_solid_part() {
    let mut w = world();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let me = w.world.bodies[w.index(ada).expect("ada")]
        .structure
        .position[0];
    let up = character::plumb(&w.world, me);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let spot = w.ground_under(me + east * 1.2);
    let item = w.kit_named("stringer").expect("stringer kit");
    let mass = item.mass();
    let id = w.add_item(item, spot + up * 0.1, true);
    wait(&mut w, ada, 60);
    assert!(w.carried_mass(ada).abs() < 1e-6);

    // Pick up into placement carry: body leaves active physics, mass stays on avatar.
    let tgt = target_of(&w, id);
    w.apply(&Command::TakeToPlace(tgt), Some(ada))
        .expect("take to place");
    assert!(w.index(id).is_none(), "removed from active physics");
    assert!((w.carried_mass(ada) - mass).abs() < 1e-6);
    assert!(w.inventory(ada).placing.is_some());

    // Place cleanly 2.5 m ahead on edge, zero velocity, full physics immediately resumes.
    let dest = w.ground_under(me + east * 2.5) + up * 0.075;
    let turn = DQuat::from_mat3(&DMat3::from_cols(east, up, east.cross(up))).normalize();
    w.apply(&Command::Place { at: dest, turn }, Some(ada))
        .expect("place");
    assert!(w.carried_mass(ada).abs() < 1e-6);
    assert!(w.inventory(ada).placing.is_none());

    // Wait 2 s: part rests solidly where placed, level and still.
    wait(&mut w, ada, 120);
    let placed = *w.items.bodies.keys().next().expect("placed stringer");
    let s = &w.world.bodies[w.index(placed).expect("in world")].structure;
    assert!((s.position[0] - dest).length() < 0.03);
    assert!(s.velocity[0].length() < 0.01);
    assert!((s.orientation[0] * DVec3::Y).dot(up).abs() > 0.99);
}

#[test]
fn too_heavy_and_built_structures_are_refused() {
    let mut w = world();
    w.creative = true;
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let me = w.world.bodies[w.index(ada).expect("ada")]
        .structure
        .position[0];
    let up = character::plumb(&w.world, me);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let spot = w.ground_under(me + east * 1.4) + up * 0.6;
    w.apply(&Command::Crate(spot), Some(ada)).expect("crate");
    wait(&mut w, ada, 60);
    let crate_id = *w.ids.iter().find(|&&id| id != ada).expect("crate");
    let mut tgt = target_of(&w, crate_id);
    let cq = w.world.bodies[w.index(crate_id).expect("crate")]
        .structure
        .orientation[0];
    tgt.at += cq * (DVec3::Y * 0.5);
    let err = w
        .apply(&Command::TakeToPlace(tgt), Some(ada))
        .expect_err("200 kg crate too heavy");
    assert!(err.contains("too heavy"), "{err}");

    // Drop cleans up parked parts cleanly.
    let board = w.add_item(
        w.kit_named("deck board").expect("board"),
        w.ground_under(me - east * 1.1) + up * 0.1,
        true,
    );
    wait(&mut w, ada, 60);
    let btgt = target_of(&w, board);
    w.apply(&Command::TakeToPlace(btgt), Some(ada))
        .expect("take board");
    w.apply(&Command::Drop, Some(ada)).expect("drop");
    assert!(w.inventory(ada).placing.is_none());
    assert!(w.carried_mass(ada).abs() < 1e-6);
    assert_eq!(w.items.bodies.len(), 1);
}

#[test]
fn bridge_deck_built_with_kinematic_place_and_fastened_solid() {
    let mut w = world();
    w.creative = true;
    let site = w.prepare_bridge_site();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let up = site.stand.normalize();
    let across = site.across;
    let along = site.along;
    let at = |w: &ServerWorld, x: f64, y: f64| w.ground_under(site.at(x, y));

    // Place 3 stringers on edge cleanly across the 2.3 m gully.
    let stringers: Vec<EntityId> = (0..3).filter_map(|k| site.item("stringer", k)).collect();
    let on_edge = DQuat::from_mat3(&DMat3::from_cols(across, up, across.cross(up))).normalize();
    let mut placed_stringers = Vec::new();
    let move_ada = |w: &mut ServerWorld, pos: DVec3| {
        let i = w.index(ada).expect("ada");
        let b = &mut w.world.bodies[i];
        b.structure.position[0] = pos;
        b.solver.reset_history(&b.structure);
    };
    for (id, y) in stringers.into_iter().zip([0.0, -0.4, 0.4]) {
        let p = w.world.bodies[w.index(id).expect("str")].structure.position[0];
        let dest_ada = w.ground_under(p - along * 0.9) + up * 0.95;
        move_ada(&mut w, dest_ada);
        wait(&mut w, ada, 5);
        let tgt = target_of(&w, id);
        w.apply(&Command::TakeToPlace(tgt), Some(ada))
            .expect("take stringer");
        let bank = at(&w, super::site::OUT - 1.7, y);
        move_ada(&mut w, bank + up * 0.95);
        wait(&mut w, ada, 5);
        let mid = 0.5 * (at(&w, super::site::OUT - 1.35, y) + at(&w, super::site::OUT + 1.35, y))
            + up * 0.075;
        w.apply(
            &Command::Place {
                at: mid,
                turn: on_edge,
            },
            Some(ada),
        )
        .expect("place stringer");
        let new_id = *w.ids.last().expect("new stringer");
        placed_stringers.push(new_id);
    }
    wait(&mut w, ada, 60);

    // Place a deck board flat across all 3 stringers and nail every crossing.
    let board = site.item("deck board", 0).expect("board");
    let bp = w.world.bodies[w.index(board).expect("b")]
        .structure
        .position[0];
    let dest_ada = w.ground_under(bp + across * 0.9) + up * 0.95;
    move_ada(&mut w, dest_ada);
    wait(&mut w, ada, 5);
    let btgt = target_of(&w, board);
    w.apply(&Command::TakeToPlace(btgt), Some(ada))
        .expect("take board");

    let x = super::site::OUT - 1.3;
    let dest_ada = at(&w, x - 0.9, 0.0) + up * 0.95;
    move_ada(&mut w, dest_ada);
    wait(&mut w, ada, 5);
    let top_y = w.world.bodies[w.index(placed_stringers[0]).expect("s0")]
        .structure
        .position[0]
        .dot(up)
        + 0.075;
    let b_pos = site.at(x, 0.0);
    let board_centre = b_pos + up * (top_y - b_pos.dot(up) + 0.025);
    let flat = DQuat::from_mat3(&DMat3::from_cols(along, up, along.cross(up))).normalize();
    w.apply(
        &Command::Place {
            at: board_centre,
            turn: flat,
        },
        Some(ada),
    )
    .expect("place board");
    let placed_board = *w.ids.last().expect("placed board");
    wait(&mut w, ada, 30);

    // Nail board to all 3 stringers with Eurocode 5 nails.
    for y in [0.0, -0.4, 0.4] {
        let nail_at = board_centre + along * y + up * 0.025;
        fasten(&mut w, ada, placed_board, nail_at, "").expect("nail crossing");
        wait(&mut w, ada, 160);
    }
    let s = &w.world.bodies[w.index(placed_board).expect("merged frame")].structure;
    let joints = (0..s.element_count())
        .filter(|&e| s.joint_ends(e).is_some())
        .count();
    assert_eq!(joints, 3, "all 3 stringer crossings nailed solid");
    assert_eq!(s.elements_broken(), 0, "zero broken stringers");

    // Placing a 25.5 kg granite block onto the nailed structure — even slightly overlapping its
    // top face — separates cleanly instead of firing an explosive Hertz impulse that snaps it.
    let block = site.item("granite block", 0).expect("granite block");
    let block_pos = w.world.bodies[w.index(block).expect("block")]
        .structure
        .position[0];
    let dest = w.ground_under(block_pos - along * 0.9) + up * 0.95;
    move_ada(&mut w, dest);
    wait(&mut w, ada, 5);
    let mut gtgt = target_of(&w, block);
    gtgt.at += up * 0.075;
    w.apply(&Command::TakeToPlace(gtgt), Some(ada))
        .expect("take granite block");
    let dest = at(&w, super::site::OUT - 1.5, 0.0) + up * 0.95;
    move_ada(&mut w, dest);
    wait(&mut w, ada, 5);
    // Deliberately aim 3 cm low into the centre stringer's midspan top.
    let mid_at = site.at(super::site::OUT, 0.0);
    let embedded = mid_at + up * (top_y - mid_at.dot(up) + 0.075 - 0.03);
    w.apply(
        &Command::Place {
            at: embedded,
            turn: on_edge,
        },
        Some(ada),
    )
    .expect("place granite block");
    wait(&mut w, ada, 90);
    let s = &w.world.bodies[w.index(placed_board).expect("bridge intact")].structure;
    assert_eq!(s.elements_broken(), 0, "bridge must not snap on placement");
    assert!(
        w.inspection(false).failures.is_empty(),
        "unexpected failures: {:?}",
        w.inspection(false).failures
    );
}

#[test]
#[ignore = "slow: profiler for stepping on un-nailed stacked planks"]
fn probe_unnailed_stacked_planks_walk() {
    let mut w = world();
    w.creative = true;
    let site = w.prepare_bridge_site();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let up = site.stand.normalize();
    let (across, along) = (site.across, site.along);
    let at = |w: &ServerWorld, x: f64, y: f64| w.ground_under(site.at(x, y));
    let move_ada = |w: &mut ServerWorld, pos: DVec3| {
        let i = w.index(ada).expect("ada");
        let b = &mut w.world.bodies[i];
        b.structure.position[0] = pos;
        b.solver.reset_history(&b.structure);
    };
    let on_edge = DQuat::from_mat3(&DMat3::from_cols(across, up, across.cross(up))).normalize();
    let mut placed_stringers = Vec::new();
    for (k, y) in [0.0, -0.4, 0.4].into_iter().enumerate() {
        let sid = site.item("stringer", k).expect("stringer");
        let spos = w.world.bodies[w.index(sid).expect("s")].structure.position[0];
        let dest = w.ground_under(spos - along * 0.9) + up * 0.95;
        move_ada(&mut w, dest);
        wait(&mut w, ada, 5);
        let tgt = target_of(&w, sid);
        w.apply(&Command::TakeToPlace(tgt), Some(ada))
            .expect("take stringer");
        let dest = at(&w, super::site::OUT - 1.8, y) + up * 0.95;
        move_ada(&mut w, dest);
        wait(&mut w, ada, 5);
        let mid = 0.5 * (at(&w, super::site::OUT - 1.4, y) + at(&w, super::site::OUT + 1.4, y))
            + up * 0.075;
        w.apply(
            &Command::Place {
                at: mid,
                turn: on_edge,
            },
            Some(ada),
        )
        .expect("place stringer");
        placed_stringers.push(*w.ids.last().expect("placed stringer"));
        wait(&mut w, ada, 5);
    }
    let top_y = w.world.bodies[w.index(placed_stringers[0]).expect("s0")]
        .structure
        .position[0]
        .dot(up)
        + 0.075;
    let flat = DQuat::from_mat3(&DMat3::from_cols(along, up, along.cross(up))).normalize();
    for k in 0..4 {
        let bid = site.item("deck board", 11 - k).expect("board");
        let bpos = w.world.bodies[w.index(bid).expect("b")].structure.position[0];
        let dest = w.ground_under(bpos + across * 0.7) + up * 0.95;
        move_ada(&mut w, dest);
        wait(&mut w, ada, 5);
        let tgt = target_of(&w, bid);
        w.apply(&Command::TakeToPlace(tgt), Some(ada))
            .expect("take board");
        let x = super::site::OUT - 1.35 + 0.25 * (k as f64);
        let dest = at(&w, x - 0.9, 0.0) + up * 0.95;
        move_ada(&mut w, dest);
        wait(&mut w, ada, 5);
        let p = site.at(x, 0.0);
        let board_centre = p + up * (top_y - p.dot(up) + 0.025);
        w.apply(
            &Command::Place {
                at: board_centre,
                turn: flat,
            },
            Some(ada),
        )
        .expect("place board");
        wait(&mut w, ada, 5);
    }
    // Stand right on the un-nailed boards and walk slowly across them.
    move_ada(
        &mut w,
        site.at(super::site::OUT - 1.25, 0.0) + up * (0.20 + 0.95),
    );
    let mut worst_ms = 0.0f64;
    for tick in 0..90 {
        let before: u64 = w
            .world
            .bodies
            .iter()
            .map(|b| b.solver.iterations_total)
            .sum();
        let _ = creeer_physics::profile::take();
        let t = std::time::Instant::now();
        w.steer(
            ada,
            &creeer_net::message::AvatarInput {
                walk: across * 0.8,
                ..Default::default()
            },
        );
        w.step();
        let ms = t.elapsed().as_secs_f64() * 1e3;
        worst_ms = worst_ms.max(ms);
        let phases = creeer_physics::profile::take();
        let work = w
            .world
            .bodies
            .iter()
            .map(|b| b.solver.iterations_total)
            .sum::<u64>()
            - before;
        if ms > 3.0 || tick % 15 == 0 {
            let detail: Vec<String> = creeer_physics::profile::NAMES
                .iter()
                .filter(|(s, _)| phases[*s as usize] > 0)
                .map(|(s, n)| {
                    let v = phases[*s as usize];
                    if creeer_physics::profile::is_count(*s) {
                        format!("{n} {v}")
                    } else {
                        #[allow(clippy::cast_precision_loss)]
                        let ms_p = v as f64 * 1e-6;
                        format!("{n} {ms_p:.2}ms")
                    }
                })
                .collect();
            println!(
                "tick {tick:2}: {ms:6.2} ms, {work:5} iter | {}",
                detail.join(", ")
            );
        }
    }
    println!("worst tick: {worst_ms:.2} ms");
}
