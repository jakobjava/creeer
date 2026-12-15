//! Working trees with a made tool (G2.3, G2.8): a flake as knapping gives it (a fifth as thick
//! as long), split-hafted and bound with bast, cuts a standing tree and a felled stem.

use super::strike_aim_tests::strike_tree_command;
use super::trees_tests::{axehand, put, stand, strike_until, tree_is_down, wait};
use super::*;
use creeer_net::message::Target;
use creeer_sim::items::{Assembly, Edge, Form, Item, Piece};

/// A 10 cm chert flake as knapping gives it, in a 36 mm green spruce haft's split end, bound
/// with bast (green spruce across its grain), as the game binds it.
pub(super) fn made_axe() -> Assembly {
    let haft = Piece::solid(
        "spruce_green",
        800.0,
        Form::Rod {
            radius: 0.018,
            length: 0.6,
        },
    );
    let mut flake = Piece::solid(
        "chert",
        2580.0,
        Form::Lump {
            size: DVec3::new(0.10, 0.08, 0.02),
        },
    );
    flake.edge = Some(Edge {
        angle: 40.0,
        length: 0.05,
        radius: 2e-5,
    });
    let bast = Piece::solid(
        "spruce_bast",
        600.0,
        Form::Block {
            size: DVec3::new(0.9, 0.02, 0.0015),
        },
    );
    creeer_sim::making::bind_split(haft, flake, bast, 20e6, Some(1.8e6)).expect("binds")
}

/// Struck at a standing tree, a made axe holds together (every blow broke one off its haft: the
/// flake was thicker than the haft's radius, so only lashed on).
#[test]
fn a_made_axe_cuts_a_standing_tree_and_holds_together() {
    let (mut w, ada, t, tree, east) = axehand();
    stand(&mut w, ada, &t, east, tree.radius(0.7) + 0.6);
    // The feller's spawned axe down first: hands take one thing (W3-4).
    w.apply(&Command::Drop, Some(ada)).unwrap();
    w.put_in_hands(ada, Item::Made(Box::new(made_axe())))
        .expect("in the hands");
    wait(&mut w, ada, 60);
    for _ in 0..5 {
        let strike = strike_tree_command(&w, ada, &t, &tree, 0.7);
        w.apply(&strike, Some(ada)).unwrap();
        wait(&mut w, ada, 120);
        assert!(
            w.carried(ada).is_some(),
            "the made axe came apart: {:?}",
            w.take_notes()
        );
    }
}

/// A felled stem cut through with a made axe: its binding holds (an edge cutting in stops over
/// the depth it cuts, not in a millisecond: taken so, every blow on a felled part broke it).
#[test]
fn a_made_axe_cuts_a_felled_stem_through_and_holds_together() {
    let (mut w, ada, t, tree, east) = axehand();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    // Notch, then back cut (a one-sided notch can hang in the neighbours now that the
    // crown collides; the fall itself is not this test's subject).
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &ServerWorld| {
        w.solids
            .standing
            .get(&t.id)
            .and_then(|s| s.slice_section(DVec3::new(0.0, 0.0, 0.7), DVec3::Z))
            .is_some_and(|sec| sec.area <= 0.46 * whole)
    };
    strike_until(&mut w, ada, &t, 400, half);
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let is_down = |w: &ServerWorld| tree_is_down(w, t.id);
    strike_until(&mut w, ada, &t, 400, is_down);
    for _ in 0..900 {
        // settle cap: step until this tree's born solids sleep
        wait(&mut w, ada, 1);
        let resting = w
            .solids
            .stems
            .iter()
            .filter(|(_, tree_id)| **tree_id == t.id)
            .all(|(id, _)| w.index(*id).is_none_or(|i| w.world.bodies[i].sleep.asleep));
        if resting {
            break;
        }
    }
    let mut made = Some(made_axe());
    // Progress counted physically: wood out, a bond severed, or the stem parted.
    let progress = |w: &ServerWorld| -> (f64, usize, usize) {
        let wood: f64 = w
            .solids
            .stems
            .iter()
            .filter(|(_, tree_id)| **tree_id == t.id)
            .filter_map(|(id, _)| w.solids.bodies.get(id))
            .map(|s| s.mass())
            .sum();
        let bonds = w.solids.bonds.len();
        let stems = w.solids.stems.values().filter(|v| **v == t.id).count();
        (wood, bonds, stems)
    };
    let before = progress(&w);
    // (Through, measured: 221 blows holding; 20 here. Refused strikes retried, not counted.)
    let mut landed = 0usize;
    for _try in 0..200 {
        if landed >= 20 {
            break;
        }
        let Some(stem_id) = w
            .solids
            .stems
            .iter()
            .find(|(_, tree_id)| **tree_id == t.id)
            .map(|(id, _)| *id)
        else {
            break;
        };
        let solid = w.solids.bodies[&stem_id].clone();
        let (pos, turn) = w.piece_world_pose(stem_id).expect("the stem a piece pose");
        // The lowest stem point at least a metre from the butt end (a hanging stem's
        // mid-span can be metres up in its neighbours; low sections stay reachable).
        let butt_z = solid.pith.first().map_or(0.0, |p| p.z);
        let mid = solid
            .pith
            .iter()
            .enumerate()
            .filter(|(_, p)| p.z > butt_z + 1.0)
            .min_by(|(_, a), (_, b)| {
                let ha = {
                    let world = pos + turn * **a;
                    (world - w.ground_under(world)).dot(world.normalize())
                };
                let hb = {
                    let world = pos + turn * **b;
                    (world - w.ground_under(world)).dot(world.normalize())
                };
                ha.total_cmp(&hb)
            })
            .map_or(solid.pith[solid.pith.len() / 2], |(_, p)| *p);
        let axis = pos + turn * mid;
        let up = axis.normalize();
        let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let outward = (me - axis).reject_from(up).normalize_or(DVec3::X);
        // Beside it every blow (the stem settles on its crown as bonds part), standing
        // clear of the crown; the made tool goes in her hands on the first blow.
        let feet = w.ground_under(axis + outward * 1.6);
        // Stand beside it again only if she is no longer beside it (a put re-lays every
        // trunk about her; beside a settled stem she simply stays).
        if (me - axis).length() > 2.0 {
            put(&mut w, ada, feet);
            wait(&mut w, ada, 30);
        }
        if let Some(m) = made.take() {
            w.apply(&Command::Drop, Some(ada)).unwrap();
            w.put_in_hands(ada, Item::Made(Box::new(m)))
                .expect("in the hands");
            wait(&mut w, ada, 60);
        }
        wait(&mut w, ada, 10);
        // GS-3 round-2 staging: hold the haft across the stem's grain
        // (the notch pose the deleted flag played from), steered through
        // the hands and held through the swing below. Under the merged
        // hull physics the stem settles differently and the relaxed
        // diagonal carry grazes (normal_cos 0.43 measured) where the
        // across-grain presentation bites square.
        let grain = super::tools_items_tests3::grain_world(&w, stem_id);
        let axis_now = w
            .piece_world_pose(stem_id)
            .map(|(p, t)| p + t * mid)
            .expect("the stem a piece pose");
        let haft_turn = super::tools_items_tests3::steer_haft_along(
            &mut w,
            ada,
            grain.cross(axis_now.normalize()),
        );
        // Aim last, from the stem's pose now (it settles between blows):
        // cast the stem from her shoulder line toward its axis, so the
        // swing meets the face it aims at squarely.
        let (pos, turn) = w.piece_world_pose(stem_id).expect("the stem a piece pose");
        let axis = pos + turn * mid;
        let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let shoulders = creeer_sim::reach::shoulders(me, axis.normalize());
        let at = {
            let solid = &w.solids.bodies[&stem_id];
            let inv = turn.conjugate();
            let origin = inv * (shoulders - pos);
            let dir = (inv * (axis - shoulders)).normalize_or(DVec3::NEG_X);
            solid
                .raycast(origin, dir, (axis - shoulders).length() + 1.0)
                .map_or(axis, |h| pos + turn * h.point)
        };
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        let target = Target {
            body: Some(stem_id),
            at,
            seen: now,
        };
        if w.apply(
            &Command::Strike {
                target,
                started: now,
            },
            Some(ada),
        )
        .is_err()
        {
            continue;
        }
        landed += 1;
        super::tools_items_tests3::steer_held_turn(&mut w, ada, haft_turn, 120);
        assert!(
            w.carried(ada).is_some(),
            "the made axe came apart: {:?}",
            w.take_notes()
        );
    }
    let notes = w.take_notes();
    // No note totals the cut (ADR-0053 deleted the "% through" strings): the cut itself
    // is the evidence — wood taken out of the stem, a bond severed, or the stem parted.
    assert!(
        !notes.iter().any(|(_, n)| n.contains("% through")),
        "a percentage note remains: {notes:?}"
    );
    let after = progress(&w);
    let progressed = after.0 < before.0 - 1e-9
        || after.1 < before.1
        || after.2 > before.2
        || notes.iter().any(|(_, n)| n.contains("cut through"));
    assert!(
        progressed,
        "it cut nothing: {before:?} -> {after:?}, {notes:?}"
    );
}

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
    w.apply(&Command::Strip, Some(ada)).unwrap();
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
    w.apply(&Command::Bind(aim_top(&w, flake)), Some(ada))
        .unwrap();
    wait(&mut w, ada, 30);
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
        let cut = w.trees.cuts.get(&t.id).is_some_and(|c| c.removed() > 0.0);
        assert!(
            cut,
            "it cut nothing: cuts {:?}, notes {notes:?}",
            w.trees.cuts.get(&t.id)
        );
    }
}
