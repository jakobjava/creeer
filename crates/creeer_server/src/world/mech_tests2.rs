/// A crank engagement lives only while its player stands at the crank: a nonexistent or
/// non-crank part, a fake player, or a player who is gone must leave the shaft to its
/// bearing friction alone (mech #7).
use creeer_net::message::{Command, MechCommand, MechSpec};

#[test]
fn crank_engagement_ends_with_the_player() {
    use super::tests::world;
    use creeer_net::entity::EntityId;

    let mut w = world();
    let ada = w.avatar_of("ada");
    let spawn = w.spawn();
    let up = spawn.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = spawn + east * 0.8 + up * 1.0;
    w.apply_mech(
        &MechCommand::MountAxle {
            host: None,
            at,
            axis: east,
            radius: 0.04,
            length: 0.8,
        },
        None,
    )
    .unwrap();
    w.apply_mech(
        &MechCommand::Attach {
            axle: 1,
            spec: MechSpec::Crank { arm_radius: 0.30 },
            along: 0.0,
        },
        None,
    )
    .unwrap();
    // Refused: no such part, not a crank, no such player.
    assert!(
        w.apply_mech(&MechCommand::Crank { crank: 99, dir: 1 }, Some(ada))
            .is_err()
    );
    assert!(
        w.apply_mech(&MechCommand::Crank { crank: 1, dir: 1 }, Some(ada))
            .is_err()
    );
    assert!(
        w.apply_mech(
            &MechCommand::Crank { crank: 2, dir: 1 },
            Some(EntityId(999))
        )
        .is_err()
    );
    w.apply_mech(&MechCommand::Crank { crank: 2, dir: 1 }, Some(ada))
        .unwrap();
    let idle = creeer_net::message::AvatarInput::default();
    for _ in 0..60 {
        w.steer(ada, &idle);
        w.step();
    }
    let spun = w.mech_view().parts[0].speed.abs();
    assert!(spun > 2.0, "cranked shaft should spin up: {spun}");
    // The player entity goes away (disconnect/removal): no phantom hands remain.
    let map = w.world.retain_bodies(|i, _| w.ids[i] != ada);
    w.surroundings.retain(&map);
    (w.ids, w.players) = (
        map.iter()
            .zip(&w.ids)
            .filter_map(|(m, id)| m.map(|_| *id))
            .collect(),
        map.iter()
            .zip(&w.players)
            .filter_map(|(m, p)| m.map(|_| p.clone()))
            .collect(),
    );
    w.reindex();
    let mut speeds = Vec::new();
    for _ in 0..12 {
        for _ in 0..5 {
            w.step();
        }
        speeds.push(w.mech_view().parts[0].speed.abs());
    }
    assert!(
        w.mech.cranks.is_empty(),
        "crank map emptied with the player"
    );
    for pair in speeds.windows(2) {
        if pair[0] > 0.2 {
            assert!(
                pair[1] < pair[0],
                "shaft decays under bearing friction alone: {speeds:?}"
            );
        }
    }
    assert!(
        *speeds.last().unwrap() < spun * 0.5,
        "no constant-speed plateau from phantom cranking: {speeds:?} (was {spun})"
    );
}

/// A machine bolted to a resting frame must not vanish because the frame parks unseen
/// 3 km away: parked is absent for a while, not destroyed (mech #1).
#[test]
fn mech_parts_survive_host_parking() {
    use super::tests::{above, world};
    use creeer_math::glam::DVec3;

    let mut w = world();
    let ada = w.avatar_of("ada");
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    // A crate 4 km east, left to rest there.
    w.apply(&Command::Crate(above(&w, 4_000.0, 0.6)), None)
        .unwrap();
    let frame = *w.ids().last().unwrap();
    for _ in 0..180 {
        for id in w.avatars() {
            w.steer(id, &creeer_net::message::AvatarInput::default());
        }
        w.step();
    }
    let frame_pos = w.world.bodies[w.index(frame).unwrap()].structure.position[0];
    let up = frame_pos.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let mount = |w: &mut super::ServerWorld, at: DVec3| {
        w.apply_mech(
            &MechCommand::MountAxle {
                host: Some(frame),
                at,
                axis: east,
                radius: 0.05,
                length: 0.9,
            },
            None,
        )
        .expect("axle mounted on the frame");
    };
    mount(&mut w, frame_pos + up * 0.8);
    mount(&mut w, frame_pos + east * 1.2 + up * 0.8);
    for (axle, along) in [(1_u32, 0.0_f64), (2, 0.0)] {
        w.apply_mech(
            &MechCommand::Attach {
                axle,
                spec: MechSpec::Pulley { radius: 0.2 },
                along,
            },
            None,
        )
        .expect("pulley attached");
    }
    w.apply_mech(
        &MechCommand::LinkBelt {
            a: 3,
            b: 4,
            pretension: 300.0,
        },
        None,
    )
    .expect("belt linked");
    let view = w.mech_view();
    assert_eq!(view.parts.len(), 4, "two axles and two pulleys mounted");
    assert_eq!(view.belts.len(), 1);
    let revision = w.mech_revision();
    let run = |w: &mut super::ServerWorld, centres: &[DVec3]| {
        for id in w.avatars() {
            w.steer(id, &creeer_net::message::AvatarInput::default());
        }
        w.regions(centres);
        w.step();
    };
    let mut ticks = 0;
    while !w.is_parked(frame) {
        run(&mut w, &[centre]);
        ticks += 1;
        assert!(ticks < 3_000, "the frame never parked");
    }
    assert!(w.index(frame).is_none(), "parked frame leaves the live ids");
    for _ in 0..10 {
        run(&mut w, &[centre]);
    }
    let view = w.mech_view();
    assert_eq!(
        view.parts.len(),
        4,
        "parked host keeps its machine: {view:?}"
    );
    assert_eq!(view.belts.len(), 1);
    assert_eq!(
        w.mech_revision(),
        revision,
        "parking must not delete (or revise) the machine"
    );
    // Coming back near puts the frame (and its machine) back.
    let mut ticks = 0;
    while w.index(frame).is_none() {
        run(&mut w, &[frame_pos]);
        ticks += 1;
        assert!(ticks < 3_000, "the frame never came back");
    }
    for _ in 0..10 {
        run(&mut w, &[frame_pos]);
    }
    let view = w.mech_view();
    assert_eq!(
        view.parts.len(),
        4,
        "machine still there after the frame returned"
    );
    assert_eq!(view.belts.len(), 1);
}

/// A trip-hammer blow on a framed (multi-node) anvil adds no more energy than the
/// hammer carried: the impulse's momentum is booked at the body's total mass, not
/// dumped into joint 0 at joint 0's mass (mech #10).
#[test]
fn cam_strike_on_structure_adds_no_energy() {
    use creeer_math::glam::DVec3;
    use creeer_physics::structure::{Section, StructureBuilder};
    let data = creeer_data::Data::base();
    let materials = creeer_materials::MaterialTable::from_data(&data).expect("materials");
    let spruce: creeer_physics::structure::Material = materials
        .get("spruce_c24")
        .expect("spruce_c24")
        .structural(293.15)
        .into();
    // A five-node timber beam, 1.2 m joints (the anvil frame a hammer might hit).
    let mut b = StructureBuilder::new();
    let nodes: Vec<_> = (0..5)
        .map(|i| b.node(DVec3::new(1.2 * f64::from(i), 0.0, 0.0)))
        .collect();
    for w in nodes.windows(2) {
        b.beam_oriented(w[0], w[1], Section::rectangle(0.15, 0.15), spruce, DVec3::Y);
    }
    let mut s = b.build();
    assert_eq!(s.node_count(), 5);
    let total = s.total_mass();
    assert!(total > 5.0, "beam mass sane: {total}");
    let j = DVec3::new(0.0, -30.0, 0.0); // 30 N·s hammer blow, downward
    let ke_of = |s: &creeer_physics::structure::Structure| -> f64 {
        s.masses()
            .iter()
            .zip(&s.velocity)
            .map(|(m, v)| 0.5 * m * v.length_squared())
            .sum()
    };
    assert_eq!(ke_of(&s), 0.0);
    super::mech_step::apply_strike_impulse(&mut s, j);
    let ke = ke_of(&s);
    let bound = 0.5 * j.length_squared() / total;
    assert!(
        ke <= bound * (1.0 + 1e-9),
        "KE gain {ke} J exceeds the blow's {bound} J at total mass {total} kg"
    );
    for v in &s.velocity {
        assert!(
            v.length() <= 2.0 * j.length() / total,
            "no joint kicked past the rigid share: |dv| = {}",
            v.length()
        );
    }
    // Momentum booked equals the blow, exactly.
    let p: DVec3 = s
        .masses()
        .iter()
        .zip(&s.velocity)
        .map(|(m, v)| *v * *m)
        .sum();
    assert!(
        (p - j).length() < 1e-9,
        "momentum conserved into the body: {p} vs {j}"
    );
}
