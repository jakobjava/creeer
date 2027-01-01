//! Working trees with a made tool (G2.3, G2.8): a flake as knapping gives it (a fifth as thick as long), split-hafted and bound with bast, cuts a standing tree and a felled stem.

use super::strike_aim_tests::strike_tree_command;
use super::trees_tests::{axehand, put, stand, strike_until, tree_is_down, wait};
use super::*;
use creeer_net::message::Target;
use creeer_sim::items::{Assembly, Edge, Form, Item, Piece};

/// A 10 cm chert flake as knapping gives it, in a 36 mm green spruce haft's split end, bound with bast (green spruce across its grain), as the game binds it.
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
    creeer_sim::making::bind_split(haft, flake, bast, 20e6, Some(1.8e6), 0.4).expect("binds")
}

/// Struck at a standing tree, a made axe holds together (every blow broke one off its haft: the flake was thicker than the haft's radius, so only lashed on).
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

/// A felled stem cut through with a made axe: its binding holds (an edge cutting in stops over the depth it cuts, not in a millisecond: taken so, every blow on a felled part broke it).
#[test]
fn a_made_axe_cuts_a_felled_stem_through_and_holds_together() {
    let (mut w, ada, t, tree, east) = axehand();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    // Notch, then back cut (a one-sided notch can hang in the neighbours now that the crown collides; the fall itself is not this test's subject).
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &ServerWorld| {
        w.solids
            .bodies
            .get(&w.rooted_of(t.id).expect("rooted"))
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
        let stem_id = super::trees_tests::falling_stem(&w, t.id);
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
        // GS-3 round-2 staging: haft across the stem's grain, held through the swing (ADR round-2 note).
        let haft_turn = super::tools_items_tests3::haft_across_grain(&mut w, ada, stem_id);
        // Aim last, from the stem's pose now: cast it from her shoulder line toward its axis, so the swing meets the face squarely.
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

/// The axe made of what lies about where a game begins fells a thin tree before one tires of it, and
/// notches it: carried pointing a little off the blow, as it hangs, it slit the trunk along its
/// grain and swung through its own slit (2027-01-01).
#[test]
fn the_first_axe_notches_a_trunk_however_it_hangs() {
    for off in [-0.08, 0.0, 0.08] {
        let (mut w, ada, t, tree, east) = axehand();
        stand(&mut w, ada, &t, east, tree.radius(0.9) + 0.6);
        w.apply(&Command::Drop, Some(ada)).unwrap();
        let axe = crate::world::beginning::found_axe().expect("it is bound");
        w.put_in_hands(ada, Item::Made(Box::new(axe)))
            .expect("in the hands");
        wait(&mut w, ada, 60);
        let wood = |w: &ServerWorld| w.solids.bodies[&w.rooted_of(t.id).expect("rooted")].volume();
        let up = t.base.normalize();
        let blow = |w: &mut ServerWorld| {
            let Command::StrikeTree {
                tree,
                target,
                look,
                started,
            } = strike_tree_command(w, ada, &t, &tree, 0.9)
            else {
                unreachable!()
            };
            let look = (look + up * off).normalize();
            let strike = Command::StrikeTree {
                tree,
                target,
                look,
                started,
            };
            w.apply(&strike, Some(ada)).unwrap();
            wait(w, ada, 125);
        };
        blow(&mut w);
        let was = wood(&w);
        for _ in 0..6 {
            blow(&mut w);
        }
        let out = was - wood(&w);
        // (A notch takes more with every blow; a slit takes next to none.)
        assert!(out > 1.5e-4, "{out} m3 in six blows, {off} off it");
        let split = (w.solids.bodies[&w.rooted_of(t.id).expect("rooted")]
            .cells()
            .iter())
        .any(|c| (c.faces.iter()).any(|f| f.surface == creeer_sim::solid::FaceSurface::Split));
        assert!(!split, "it was split along its grain, {off} off it");
        assert!(w.carried(ada).is_some(), "the axe holds together");
    }
}
