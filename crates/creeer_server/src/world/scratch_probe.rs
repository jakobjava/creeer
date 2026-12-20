
use super::*;
use crate::world::tools_items_tests::{log_and_ada};
use crate::world::tools_items_tests3::haft_across_grain;
use crate::world::trees_tests::wait;
use creeer_math::glam::DQuat;
use creeer_net::message::Target;

fn strike_soft(w: &mut ServerWorld, ada: EntityId, body: Option<EntityId>, at: DVec3) {
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    let r = w.apply(&Command::Strike { target: Target { body, at, seen: now }, started: now }, Some(ada));
    println!("strike apply {:?}", r.is_ok());
    wait(w, ada, 130);
}

#[test]
fn scratch_poll_blow() {
    let (mut w, ada, id, _at, _way) = log_and_ada();
    w.apply(&Command::HandTool { tool: 2 }, Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    haft_across_grain(&mut w, ada, id);
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = pos.normalize();
    let to_ada = (me - pos).reject_from(up).normalize();
    let side = pos + to_ada * 0.15;
    let before = w.solids.bodies[&id].volume();
    strike_soft(&mut w, ada, Some(id), side);
    let removed = before - w.solids.bodies[&id].volume();
    println!("SCRATCH normal edge side removed {removed:.3e} notes {:?}", w.take_notes());
    let hold_turn = crate::world::tools_items_tests3::held_turn(&w, ada);
    let rolled = hold_turn * DQuat::from_axis_angle(DVec3::X, std::f64::consts::PI);
    crate::world::tools_items_tests3::steer_held_turn(&mut w, ada, rolled, 60);
    wait(&mut w, ada, 60);
    let before2 = w.solids.bodies[&id].volume();
    strike_soft(&mut w, ada, Some(id), side);
    let removed2 = before2 - w.solids.bodies[&id].volume();
    println!("SCRATCH rolled-half-turn removed {removed2:.3e} notes {:?}", w.take_notes());
}

#[test]
fn scratch_lum_debug() {
    let s = crate::play::scenes::scene("lumberjack").expect("scene");
    let mut play = crate::play::Play::new((s.build)(crate::play::scenes::terrain()), s.name, s.players, &crate::play::scenes::terrain());
    println!("scratch loop");
    let mut total = 0;
    for t in 0..s.ticks.0 {
        let acts = (s.script)(t, &play);
        play.tick(&acts);
        let blows = play.server.world.take_blows();
        let misses = play.server.world.take_misses();
        if !blows.is_empty() || !misses.is_empty() {
            total += blows.len();
            if t == 400 {
                for n in [271u64, 272, 273, 274] {
                    if let Some(l) = play.server.world.lock_head(creeer_net::entity::EntityId(n as u32)) {
                        println!("LH400 by{} prof {:?} eax {:?} worldedge {:?}", n, l.profile, l.edge_axis_piece, play.server.world.locked_edge_world(&l));
                    }
                }
            }
            println!("tick {t} notes {:?} blows {} on {:?} misses {} at {:?}", play.server.world.take_notes().iter().map(|(_,n)|n.clone()).collect::<Vec<_>>(), blows.len(), blows.iter().map(|b| format!("by{} on{:?} at{:.2}", b.by.0, b.on.map(|o| o.0), b.at.length())).collect::<Vec<_>>(), misses.len(), misses.iter().map(|m| format!("{:.2}", m.at.length())).collect::<Vec<_>>());
        }
    }
    println!("scratch total blows {total}");
    let w = &play.server.world;
}
