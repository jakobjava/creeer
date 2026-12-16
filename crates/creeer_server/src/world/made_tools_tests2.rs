//! Working trees with a made tool (continued from made_tools_tests): a tool made by
//! hand in play — knapped, peel-stripped and bound by contact (GS-14) — cuts a
//! standing tree and holds together.

use super::strike_aim_tests::strike_tree_command;
use super::trees_tests::{axehand, stand, wait};
use super::*;
use creeer_net::message::Target;
use creeer_sim::items::{Form, Item, Piece};

/// The whole of it as a player does it (the user's play, G2.8): a chert core knapped with a
/// hammerstone, a branch stripped, the sharpest flake bound on, and a standing tree struck.
#[test]
fn a_tool_made_by_hand_cuts_a_standing_tree_and_holds_together() {
    let (mut w, ada, t, tree, east) = axehand();
    stand(&mut w, ada, &t, east, tree.radius(0.7) + 0.6);
    // The feller's spawned axe down: she makes her tools by hand from here.
    w.apply(&Command::Drop, Some(ada)).unwrap();
    let feet = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = feet.normalize();
    let side = east.cross(up).normalize();
    let ground = |w: &ServerWorld, d: DVec3| w.ground_under(feet + d);
    let turn = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, up);
    let lump = |m: &str, rho: f64, s: DVec3| {
        Item::Piece(Piece::solid(m, rho, Form::Lump { size: s }), Vec::new())
    };
    let at = ground(&w, side * 0.5);
    w.lay(
        lump("chert", 2580.0, DVec3::new(0.14, 0.10, 0.06)),
        at,
        turn,
    );
    let at = ground(&w, -side * 0.5);
    let hammer = w.lay(
        lump("basalt", 2900.0, DVec3::new(0.10, 0.08, 0.06)),
        at,
        turn,
    );
    let branch = Piece::solid(
        "spruce_green",
        800.0,
        Form::Rod {
            radius: 0.015,
            length: 0.6,
        },
    );
    let at = ground(&w, -east * 0.4);
    let stick = w.lay(Item::Piece(branch, Vec::new()), at, turn);
    let pick = |w: &mut ServerWorld, loose: u64| {
        w.apply(
            &Command::Pick {
                loose,
                pocket: false,
            },
            Some(ada),
        )
        .unwrap();
        wait(w, ada, 30);
    };
    let chert = |w: &ServerWorld| -> Vec<u64> {
        let mut c: Vec<(u64, f64)> = (w.items.laid.iter())
            .filter(|(_, l)| matches!(&l.0, Item::Piece(p, _) if p.material == "chert"))
            .map(|(k, l)| (*k, l.0.mass()))
            .collect();
        c.sort_by(|a, b| b.1.total_cmp(&a.1));
        c.into_iter().map(|c| c.0).collect()
    };
    // Aiming at a body's top, as a player sees it.
    let aim_top = |w: &ServerWorld, id: EntityId| -> Target {
        let body = &w.world.bodies[w.index(id).unwrap()];
        let c = body.structure.position[0];
        let up = character::plumb(&w.world, c);
        let half = body.shapes[0].1.extent(body.structure.orientation[0], up);
        #[allow(clippy::cast_precision_loss)]
        let seen = w.tick as f64;
        Target {
            body: Some(id),
            at: c + up * half,
            seen,
        }
    };
    pick(&mut w, hammer);
    // Bob holds the core fast while Ada knaps it three times (a loose
    // core struck full swing skitters away; both stand steered).
    let bob = w.avatar_of("bob");
    let wait_both = |w: &mut ServerWorld, n: u32| {
        for _ in 0..n {
            w.steer(ada, &AvatarInput::default());
            w.steer(bob, &AvatarInput::default());
            w.step();
        }
    };
    wait_both(&mut w, 30);
    // Bob walks from the spawn to the core (Ada stands by her tree).
    let core_at = w.items.laid[&chert(&w)[0]].1;
    for _ in 0..1800 {
        let me = w.world.bodies[w.index(bob).unwrap()].structure.position[0];
        let up = me.normalize();
        let d = (core_at - me).reject_from(up);
        if d.length() <= 1.2 {
            break;
        }
        let walk = d.normalize() * (d.length() - 1.2).clamp(0.3, 1.2);
        w.steer(ada, &AvatarInput::default());
        w.steer(
            bob,
            &AvatarInput {
                walk,
                ..AvatarInput::default()
            },
        );
        w.step();
    }
    w.apply(
        &Command::Pick {
            loose: chert(&w)[0],
            pocket: false,
        },
        Some(bob),
    )
    .unwrap();
    wait_both(&mut w, 60);
    let core = w.carried(bob).expect("bob holds the core");
    for _ in 0..3 {
        #[allow(clippy::cast_precision_loss)]
        let started = w.tick as f64;
        w.apply(
            &Command::Strike {
                target: aim_top(&w, core),
                started,
            },
            Some(ada),
        )
        .unwrap();
        wait_both(&mut w, 160);
    }
    w.apply(&Command::Drop, Some(bob)).unwrap();
    wait_both(&mut w, 30);
    w.apply(&Command::Drop, Some(ada)).unwrap();
    wait(&mut w, ada, 30);
    pick(&mut w, stick);
    // Peel the held stick by a graze strike along it (GS-14), then pick the
    // laid bast strips up into the pockets to wind with.
    let held_stick = w.carried(ada).expect("the stick in hand");
    // The held stick sways a little in the hands between aim and blow, so a
    // graze may bruise: re-aim and strike again, as a player does. Strips
    // lay at the spruce law's 8 mm (ADR-00XX), so she peels successive
    // stations along the stick until enough bast lies there for the two
    // turns a joint takes (0.10 kg ≈ 0.33 m of strip at the laid size).
    for along in [0.0, -0.08, 0.08, -0.16, 0.16] {
        if super::making_tests::graze_strike_at(&mut w, ada, held_stick, 0.015, along, 0.0)
            && super::making_tests::laid_bast_mass(&w, "spruce_bast") >= 0.10
        {
            break;
        }
    }
    let bast_ids: Vec<u64> = w
        .items
        .laid
        .iter()
        .filter(|(_, l)| match &l.0 {
            Item::Piece(p, _) => p.material.ends_with("bast"),
            _ => false,
        })
        .map(|(id, _)| *id)
        .collect();
    assert!(
        !bast_ids.is_empty(),
        "the peel laid bast: {:?}",
        w.take_notes()
    );
    for id in &bast_ids {
        w.apply(
            &Command::Pick {
                loose: *id,
                pocket: true,
            },
            Some(ada),
        )
        .unwrap();
    }
    wait(&mut w, ada, 30);
    // The sharpest flake: the heaviest thin chert solid lying there.
    let flake = w
        .solids
        .bodies
        .iter()
        .filter(|(_, s)| s.material == "chert")
        .filter_map(|(id, s)| {
            let (lo, hi) = s.bounds()?;
            let e = hi - lo;
            (e.min_element() < 0.35 * e.max_element()).then_some((*id, s.mass()))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("no flake: {:?}", w.take_notes()));
    // Bind the flake by fastening it with a lashing (GS-14): the timed queue
    // winds the pocket bast on, over the lashing's seconds.
    w.apply(
        &Command::Fasten {
            target: aim_top(&w, flake),
            fastener: "bast_lashing".into(),
        },
        Some(ada),
    )
    .unwrap();
    wait(&mut w, ada, 600);
    println!("{:?}", w.take_notes());
    for _ in 0..5 {
        let strike = strike_tree_command(&w, ada, &t, &tree, 0.7);
        w.apply(&strike, Some(ada)).unwrap();
        wait(&mut w, ada, 120);
        let notes = w.take_notes();
        println!("{notes:?}");
        assert!(
            w.carried(ada).is_some(),
            "the made axe came apart: {notes:?}"
        );
        // Its flake cuts (its haft's blunt end struck, bruising the bark, G2.8): the cut
        // itself, not a note totalling it (ADR-0053), holds wood taken out of the stem.
        let stem_revision = w
            .rooted_of(t.id)
            .and_then(|r| w.solids.bodies.get(&r))
            .map_or(0, |s| s.revision);
        assert!(
            stem_revision > 1,
            "it cut nothing: stem revision {stem_revision}, notes {notes:?}"
        );
    }
}
