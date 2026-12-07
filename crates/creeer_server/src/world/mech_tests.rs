//! End-to-end integration test for G3.1 mechanical power inside [`ServerWorld`] & [`Play`]:
//! mounts a winch + hand crank above a real 25 kg granite block, hooks the rope, cranks it,
//! verifies the granite block is physically hoisted by the physics solver, and checks client
//! replication of `MechNetState`.

use crate::play::Play;
use crate::play::record::Act;
use crate::play::scenes::{terrain, world};
use creeer_net::message::{Command, MechCommand, MechSpec};

#[test]
fn cranked_winch_physically_hoists_granite_block_and_replicates() {
    let terrain = terrain();
    let mut w = world(terrain.clone());
    w.creative = true;
    let site = w.prepare_bridge_site();
    let block = site.item("granite block", 0).expect("granite block laid");
    let up = site.stand.normalize();
    let mut play = Play::new(w, "mech_winch", &["ada"], &terrain);
    // Let the granite block settle on the bank.
    for _ in 0..30 {
        play.tick(&[Act::default()]);
    }
    let start_pos = {
        let i = play.server.world.index(block).unwrap();
        play.server.world.world.bodies[i].structure.position[0]
    };
    let drum_at = start_pos + up * 2.2;
    let axis = site.along;
    // Mount axle anchored in world above the block, attach winch & crank, hook the block.
    let mut setup = Act::default();
    setup.commands.push(Command::Mech(MechCommand::MountAxle {
        host: None,
        at: drum_at,
        axis,
        radius: 0.05,
        length: 0.9,
    }));
    setup.commands.push(Command::Mech(MechCommand::Attach {
        axle: 1,
        spec: MechSpec::Winch {
            radius: 0.12,
            max_rope: 8.0,
        },
        along: 0.0,
    }));
    setup.commands.push(Command::Mech(MechCommand::Attach {
        axle: 1,
        spec: MechSpec::Crank { arm_radius: 0.35 },
        along: 0.35,
    }));
    setup.commands.push(Command::Mech(MechCommand::HookWinch {
        winch: 2,
        target: Some(block),
    }));
    setup
        .commands
        .push(Command::Mech(MechCommand::Crank { crank: 3, dir: 1 }));
    play.tick(&[setup]);
    for _ in 0..150 {
        play.tick(&[Act::default()]);
    }
    let end_pos = {
        let i = play.server.world.index(block).unwrap();
        play.server.world.world.bodies[i].structure.position[0]
    };
    let rise = (end_pos - start_pos).dot(up);
    assert!(
        rise > 0.35,
        "cranked winch should hoist 25 kg granite block in real physics: rose {rise:.2} m"
    );
    // Client must have received replicated mechanical state.
    let mech = &play.client(0).mech;
    assert_eq!(mech.parts.len(), 3, "axle + winch + crank replicated");
    assert!(
        mech.parts[0].speed > 0.5,
        "client sees live spinning shaft speed"
    );
}
