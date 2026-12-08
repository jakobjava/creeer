//! Server-authoritative tests for G3.1 Phase 4 primary lumber breakdown & powered sawmill.

use super::*;
use crate::play::scenes::{terrain, world};
use creeer_net::message::{Command, LumberOp, MechCommand, MechSpec, Target};
use creeer_sim::items::{Edge, Form, Item, Piece};

fn spawn_spruce_log(w: &mut ServerWorld, at: DVec3) -> EntityId {
    let rho = w
        .items
        .densities
        .as_ref()
        .and_then(|d| d.of("spruce_green"))
        .unwrap_or(550.0);
    let log = Item::Piece(
        Piece::solid(
            "spruce_green",
            rho,
            Form::Rod {
                radius: 0.13,
                length: 1.6,
            },
        ),
        Vec::new(),
    );
    w.add_item(log, at, true)
}

fn give_flint_flake(w: &mut ServerWorld, av: EntityId) {
    let rho = w
        .items
        .densities
        .as_ref()
        .and_then(|d| d.of("flint"))
        .unwrap_or(2600.0);
    let mut flake = Piece::solid(
        "flint",
        rho,
        Form::Block {
            size: DVec3::new(0.11, 0.02, 0.06),
        },
    );
    flake.edge = Some(Edge {
        angle: 0.45,
        length: 0.09,
        radius: 2e-5,
    });
    w.put_in_hands(av, Item::Piece(flake, Vec::new()))
        .expect("flake in hands");
}

fn target_body(w: &ServerWorld, id: EntityId) -> Target {
    let i = w.index(id).expect("body present");
    let pos = w.world.bodies[i].structure.position[0];
    let up = pos.normalize();
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    Target {
        body: Some(id),
        at: pos + up * 0.13,
        seen,
    }
}

#[test]
fn stone_flake_rives_log_into_planks_and_conserves_mass() {
    let terrain = terrain();
    let mut w = world(terrain);
    let av = w.avatar_of("ada");
    let up = w.spawn().normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let log_at = w.ground_under(w.spawn() + east * 0.9) + up * 0.2;
    let log = spawn_spruce_log(&mut w, log_at);
    let orig_mass = w.items.bodies[&log].mass();
    for _ in 0..5 {
        w.step();
    }

    // Bare hands cannot rive timber.
    let err = w
        .apply(
            &Command::WorkLumber {
                target: target_body(&w, log),
                op: LumberOp::Rive,
            },
            Some(av),
        )
        .unwrap_err();
    assert!(err.contains("stone flake"), "clear bare-hand hint: {err}");

    give_flint_flake(&mut w, av);
    let mut passes = 0;
    while w.index(log).is_some() && passes < 40 {
        w.apply(
            &Command::WorkLumber {
                target: target_body(&w, log),
                op: LumberOp::Rive,
            },
            Some(av),
        )
        .expect("rive pass succeeds");
        passes += 1;
    }
    assert!(
        w.index(log).is_none(),
        "log should be replaced by planks within 40 passes"
    );
    assert!(passes > 1, "riving should take multiple deliberate passes");

    let planks: Vec<&Piece> = w
        .items
        .bodies
        .values()
        .filter_map(|it| match it {
            Item::Piece(p, _) if p.material == "spruce_green" => Some(p),
            _ => None,
        })
        .collect();
    assert!(planks.len() >= 2, "at least 2 riven planks produced");
    for p in &planks {
        assert!(matches!(p.form, Form::Block { .. }), "planks are blocks");
    }
    let plank_mass: f64 = planks.iter().map(|p| p.mass()).sum();
    let chip_mass: f64 = w
        .items
        .laid
        .values()
        .filter_map(|(it, _, _)| match it {
            Item::Bulk(b) => Some(b.mass),
            _ => None,
        })
        .sum();
    assert!(chip_mass > 1.0, "wood chips laid beside planks");
    assert!(
        (plank_mass + chip_mass - orig_mass).abs() < 1e-4,
        "exact mass conservation: planks {plank_mass} + chips {chip_mass} vs {orig_mass}"
    );
}

#[test]
fn hew_shave_and_slab_produce_expected_forms() {
    let terrain = terrain();
    for (op, expect_rod) in [
        (LumberOp::Hew, false),
        (LumberOp::Shave, true),
        (LumberOp::Slab, false),
    ] {
        let mut w = world(terrain.clone());
        let av = w.avatar_of("ada");
        give_flint_flake(&mut w, av);
        let up = w.spawn().normalize();
        let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        let at = w.ground_under(w.spawn() + east * 0.9) + up * 0.2;
        let log = spawn_spruce_log(&mut w, at);
        for _ in 0..3 {
            w.step();
        }
        let mut passes = 0;
        while w.index(log).is_some() && passes < 60 {
            w.apply(
                &Command::WorkLumber {
                    target: target_body(&w, log),
                    op,
                },
                Some(av),
            )
            .expect("work pass");
            passes += 1;
        }
        assert!(w.index(log).is_none(), "{op:?} completed");
        let produced: Vec<&Piece> = w
            .items
            .bodies
            .values()
            .filter_map(|it| match it {
                Item::Piece(p, _) if p.material == "spruce_green" => Some(p),
                _ => None,
            })
            .collect();
        assert!(!produced.is_empty(), "{op:?} spawned timber");
        for p in produced {
            assert_eq!(
                matches!(p.form, Form::Rod { .. }),
                expect_rod,
                "{op:?} output form mismatch: {:?}",
                p.form
            );
        }
    }
}

#[test]
fn metal_saw_finishes_faster_and_yields_more_planks_than_stone_flake() {
    let terrain = terrain();
    let run = |use_saw: bool| -> (usize, f64) {
        let mut w = world(terrain.clone());
        let av = w.avatar_of("ada");
        if use_saw {
            let saw_idx = w
                .tools
                .iter()
                .position(|t| t.kind == creeer_sim::tools::Kind::Saw)
                .expect("saw tool in data/tools.ron");
            #[allow(clippy::cast_possible_truncation)]
            w.apply(
                &Command::Wield {
                    tool: Some(saw_idx as u8),
                },
                Some(av),
            )
            .expect("wield saw");
        } else {
            give_flint_flake(&mut w, av);
        }
        let up = w.spawn().normalize();
        let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        let at = w.ground_under(w.spawn() + east * 0.9) + up * 0.2;
        let log = spawn_spruce_log(&mut w, at);
        for _ in 0..3 {
            w.step();
        }
        let mut passes = 0;
        while w.index(log).is_some() && passes < 60 {
            w.apply(
                &Command::WorkLumber {
                    target: target_body(&w, log),
                    op: LumberOp::Rive,
                },
                Some(av),
            )
            .expect("work pass");
            passes += 1;
        }
        let mass: f64 = w
            .items
            .bodies
            .values()
            .filter_map(|it| match it {
                Item::Piece(p, _) if p.material == "spruce_green" => Some(p.mass()),
                _ => None,
            })
            .sum();
        (passes, mass)
    };
    let (stone_passes, stone_mass) = run(false);
    let (saw_passes, saw_mass) = run(true);
    assert!(
        saw_passes < stone_passes,
        "metal saw ({saw_passes}) faster than stone flake ({stone_passes})"
    );
    assert!(
        saw_mass > stone_mass,
        "metal saw ({saw_mass:.1} kg) yields more lumber than stone ({stone_mass:.1} kg)"
    );
}

#[test]
fn powered_circular_sawmill_automatically_saws_log_into_planks_and_sawdust() {
    let terrain = terrain();
    let mut w = world(terrain);
    let up = w.spawn().normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let saw_at = w.ground_under(w.spawn() + east * 3.0) + up * 0.6;
    w.set_wind(east * 12.0);
    // Wind rotor + circular saw on one shaft.
    w.apply_mech(
        &MechCommand::MountAxle {
            host: None,
            at: saw_at,
            axis: east,
            radius: 0.05,
            length: 1.0,
        },
        None,
    )
    .unwrap();
    w.apply_mech(
        &MechCommand::Attach {
            axle: 1,
            spec: MechSpec::Blades {
                count: 4,
                length: 1.6,
                chord: 0.32,
                pitch: 22.0_f64.to_radians(),
            },
            along: -0.4,
        },
        None,
    )
    .unwrap();
    w.apply_mech(
        &MechCommand::Attach {
            axle: 1,
            spec: MechSpec::Saw { radius: 0.30 },
            along: 0.2,
        },
        None,
    )
    .unwrap();
    // Spin up the blade first.
    for _ in 0..90 {
        w.step();
    }
    // Feed a debarked spruce log right against the spinning blade at `saw_at + east * 0.2`.
    let blade_pos = saw_at + east * 0.2;
    let log = spawn_spruce_log(&mut w, blade_pos + north * 0.05);
    let orig_mass = w.items.bodies[&log].mass();
    if let Some(i) = w.index(log) {
        let b = &mut w.world.bodies[i];
        b.structure.position[0] = blade_pos + north * 0.05;
        b.solver.reset_history(&b.structure);
    }
    for _ in 0..240 {
        if let Some(i) = w.index(log) {
            // Keep the log gently pressed on the sawbench against the blade.
            w.world.bodies[i].structure.position[0] = blade_pos + north * 0.05;
            w.world.bodies[i].structure.velocity[0] = DVec3::ZERO;
        }
        w.step();
        if w.index(log).is_none() {
            break;
        }
    }
    assert!(
        w.index(log).is_none(),
        "spinning circular sawmill must finish sawing the fed log into planks"
    );
    let planks: Vec<&Piece> = w
        .items
        .bodies
        .values()
        .filter_map(|it| match it {
            Item::Piece(p, _) if p.material == "spruce_green" => Some(p),
            _ => None,
        })
        .collect();
    assert!(
        planks.len() >= 3,
        "powered sawmill produces clean thin planks (got {})",
        planks.len()
    );
    let plank_mass: f64 = planks.iter().map(|p| p.mass()).sum();
    let sawdust: f64 = w
        .items
        .laid
        .values()
        .filter_map(|(it, _, _)| match it {
            Item::Bulk(b) => Some(b.mass),
            _ => None,
        })
        .sum();
    assert!(
        (plank_mass + sawdust - orig_mass).abs() < 1e-4,
        "sawmill conserves mass: planks {plank_mass} + sawdust {sawdust} vs {orig_mass}"
    );
}
