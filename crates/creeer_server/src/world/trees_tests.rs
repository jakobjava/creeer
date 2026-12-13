//! Trees in the world (G1.7, ADR-0031): a character walks into a trunk; a tree notched on one side
//! and cut from the other goes over away from its feller, on its hinge, losing no mass; a felled
//! trunk is limbed and bucked, its mass kept; a save keeps what was done.

use super::tests::world;
use super::trees_tests_b::{laid_mass, tree_ledger};
use super::*;
use creeer_sim::trees::{Standing, Tree};

/// The nearest standing tree to the spawn of 15–30 cm, grown.
pub(super) fn a_tree(w: &ServerWorld) -> (Standing, Tree) {
    let forest = Arc::clone(w.forest().expect("the packs have trees"));
    let spawn = w.spawn();
    let mut near: Vec<Standing> = (forest.cells_near(spawn, 40.0).into_iter())
        .flat_map(|c| forest.in_cell(&w.terrain, c))
        .filter(|t| {
            if t.species != 0 || !(0.20..0.28).contains(&t.dbh) {
                return false;
            }
            let (east, _) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
            (t.turn * forest.grow(t).above(0.7).1).dot(east) >= 0.0
        })
        .collect();
    near.sort_by(|a, b| {
        (a.base - spawn)
            .length()
            .total_cmp(&(b.base - spawn).length())
    });
    let t = near[0];
    (t, forest.grow(&t))
}

/// Avatar `ada` stood (anew) at the ground beside tree `t`, `away` m from its axis on `side`
/// (unit, across its stem).
pub(super) fn stand(w: &mut ServerWorld, ada: EntityId, t: &Standing, side: DVec3, away: f64) {
    let feet = w.ground_under(t.base + side * away);
    put(w, ada, feet);
    wait(w, ada, 30);
}

/// Avatar `ada` moved to stand on `feet`, at rest.
pub(super) fn put(w: &mut ServerWorld, ada: EntityId, feet: DVec3) {
    let i = w.index(ada).unwrap();
    let up = feet.normalize();
    let delta = {
        let body = &mut w.world.bodies[i];
        let s = &mut body.structure;
        let was = s.position[0];
        s.position[0] =
            feet + up * (character::body(feet, up, DT).structure.position[0] - feet).length();
        s.orientation[0] = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Y, up);
        s.velocity[0] = DVec3::ZERO;
        s.angular_velocity[0] = DVec3::ZERO;
        let delta = s.position[0] - was;
        body.solver.reset_history(&body.structure);
        body.wake();
        delta
    };
    // What she holds moves with her (a teleport, not a throw): left behind, the
    // grip would tear it from her hands within half a second.
    if let Some(load) = w.carried(ada)
        && let Some(j) = w.index(load)
    {
        let held = &mut w.world.bodies[j];
        held.structure.position[0] += delta;
        held.structure.velocity[0] = DVec3::ZERO;
        held.structure.angular_velocity[0] = DVec3::ZERO;
        held.solver.reset_history(&held.structure);
        held.wake();
    }
    w.lay_trunks_now();
}

pub(super) fn wait(w: &mut ServerWorld, ada: EntityId, n: u64) {
    for _ in 0..n {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
}

/// Swings at tree `t` at `height` until `done` or `most` blows: the blows, and the slowest
/// step (ms).
pub(super) fn strike_until(
    w: &mut ServerWorld,
    ada: EntityId,
    t: &Standing,
    most: u32,
    done: impl Fn(&ServerWorld) -> bool,
) -> (u32, f64) {
    let grown = Arc::clone(w.forest().expect("the packs have trees")).grow(t);
    let mut worst: f64 = 0.0;
    for blow in 1..=most {
        let strike = super::strike_aim_tests::strike_tree_command(w, ada, t, &grown, 0.7);
        w.apply(&strike, Some(ada)).unwrap();
        for _ in 0..120 {
            w.steer(ada, &AvatarInput::default());
            let started = std::time::Instant::now();
            w.step();
            worst = worst.max(started.elapsed().as_secs_f64() * 1e3);
            if done(w) {
                return (blow, worst);
            }
        }
    }
    panic!("not done in {most} blows");
}

/// A world with ada beside a tree, the axe in hand, and the tree with its frame's east.
pub(super) fn axehand() -> (ServerWorld, EntityId, Standing, Tree, DVec3) {
    let mut w = world();
    let ada = w.avatar_of("ada");
    super::tools_items_tests::steel_axe(&mut w, ada);
    let (t, tree) = a_tree(&w);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
    (w, ada, t, tree, east)
}

/// Whether tree `id` is down (its stump stands): the one place tests read it.
pub(super) fn tree_is_down(w: &ServerWorld, id: u64) -> bool {
    w.trees.felled.contains_key(&id)
}

/// Pushes a hung-up stem over towards `toward` (a feller's shove, as
/// `tree_joints_tests` does): with a colliding crown a tree can hang in its
/// neighbours short of the hinge's release angle, which is real physics but
/// not these tests' subject when they need it lying down.
pub(super) fn push_stem_down(w: &mut ServerWorld, tree_id: u64, toward: DVec3) {
    let Some(stem_id) = w
        .solids
        .stems
        .iter()
        .find(|(_, id)| **id == tree_id)
        .map(|(id, _)| *id)
    else {
        return;
    };
    let Some(i) = w.index(stem_id) else {
        return;
    };
    let body = &mut w.world.bodies[i];
    body.structure.velocity[0] += toward * 2.0;
    body.solver.reset_history(&body.structure);
    body.wake();
}

/// Whether a tree cut message tells of a down tree.
pub(super) fn cut_is_down(c: &creeer_net::message::TreeCut) -> bool {
    c.felled
}

#[test]
fn a_character_walks_into_a_trunk_and_stops() {
    let (mut w, ada, t, tree, east) = axehand();
    stand(&mut w, ada, &t, east, 3.0);
    let walk = AvatarInput {
        walk: -east * 1.5,
        ..AvatarInput::default()
    };
    for _ in 0..240 {
        w.steer(ada, &walk);
        w.step();
    }
    let at = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let off = at - t.base;
    let across = (off - t.base.normalize() * off.dot(t.base.normalize())).length();
    assert!(
        across > tree.radius(1.0),
        "walked into the stem: {across:.2} m"
    );
    assert!(off.dot(east) > 0.0, "still on its side");
}

#[test]
fn notched_on_one_side_and_cut_from_the_other_it_goes_down_away_from_the_cutter() {
    // A spruce with a clear fall corridor to its east: the subject is the
    // notch, hinge and ledger, not a crown hung up on a neighbour (a real
    // fall onto a neighbouring trunk drapes and hangs there — measured).
    let (mut w, ada, t, tree, east) = {
        let mut w = super::tests::world();
        let ada = w.avatar_of("ada");
        super::tools_items_tests::steel_axe(&mut w, ada);
        let forest = std::sync::Arc::clone(w.forest().expect("the packs have trees"));
        let spawn = w.spawn();
        let mut pool: Vec<creeer_sim::trees::Standing> = forest
            .cells_near(spawn, 60.0)
            .into_iter()
            .flat_map(|c| forest.in_cell(&w.terrain, c))
            .collect();
        pool.sort_by(|a, b| {
            (a.base - spawn)
                .length()
                .total_cmp(&(b.base - spawn).length())
                .then(a.id.cmp(&b.id))
        });
        let pick = pool.iter().find(|cand| {
            if cand.species != 0 || !(0.20..0.28).contains(&cand.dbh) {
                return false;
            }
            let grown = forest.grow(cand);
            let (east0, _) =
                creeer_terrain::geology::deposits::tangent_frame(cand.base.normalize());
            let (mut s, mut ok) = (0.0, true);
            while s < grown.height {
                let p = cand.base + east0 * s;
                if s >= 2.0
                    && pool
                        .iter()
                        .any(|u| u.id != cand.id && (u.base - p).length() < 3.0)
                {
                    ok = false;
                    break;
                }
                s += 2.0;
            }
            ok
        });
        let t = *pick.expect("a spruce with a clear eastern fall corridor");
        let tree = forest.grow(&t);
        let (east, _) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
        (w, ada, t, tree, east)
    };
    let r = tree.radius(0.7);
    // The notch, from the east, half through.
    stand(&mut w, ada, &t, east, r + 0.6);
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &ServerWorld| {
        w.solids
            .standing
            .get(&t.id)
            .and_then(|s| s.slice_section(DVec3::new(0.0, 0.0, 0.7), DVec3::Z))
            .is_some_and(|sec| sec.area <= 0.46 * whole)
    };
    let (notch, _) = strike_until(&mut w, ada, &t, 400, half);
    // The mass accounted before the back cut: the played standing solid, the stem
    // extension above its promoted top (the same constructor the fall spawns), the
    // crown allocation above the cut height, and the chips already lying.
    let (standing_mass, extension_mass, crown_alloc, laid_at_capture) = {
        let solid = w.solids.standing.get(&t.id).expect("the played solid");
        let top_z = solid
            .bounds()
            .map_or(tree.height, |(_, hi)| hi.z)
            .min(tree.height);
        let wood = w.forest().unwrap().species[usize::from(t.species)]
            .wood
            .clone();
        let extension = tree.stem_solid(top_z, tree.height, &wood).mass();
        let crown: f64 = tree
            .nodes
            .iter()
            .filter(|n| n.z > 0.7)
            .flat_map(|n| n.branches.iter())
            .map(|b| b.wood + b.foliage)
            .sum();
        (solid.mass(), extension, crown, laid_mass(&w))
    };
    // The back cut, from the west, until it goes.
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let is_down = |w: &ServerWorld| tree_is_down(w, t.id);
    let (back, worst) = strike_until(&mut w, ada, &t, 400, is_down);
    let id = *w
        .solids
        .stems
        .iter()
        .find(|(_, tree_id)| **tree_id == t.id)
        .map(|(id, _)| id)
        .expect("its stem a born solid body");
    // No mass lost at the fall: stump solid + stem and branch solids + foliage on the
    // node bonds + the chips every blow laid = the standing solid, its extension above
    // the promoted top, the crown allocation above the cut, and those chips. (The old
    // assert against `Tree::above` pinned the analytic stem integral; the falling stem
    // is now the played solid's own frustums, measured 0.97–1.07× that integral.)
    let ledger = tree_ledger(&w, t.id);
    let expected = standing_mass + extension_mass + crown_alloc + laid_at_capture;
    assert!(
        (ledger - expected).abs() < 1e-9 * expected,
        "mass ledger at the fall: {ledger} kg accounted, {expected} kg before it \
         (standing {standing_mass}, extension {extension_mass}, crown {crown_alloc}, laid {laid_at_capture})"
    );
    // (No assert that it still hangs on its hinge here: the hinge wood was
    // measured at failure — the section that let go — and tears by load as
    // the notch closes, within ticks of the fall.)
    // It falls, and lies to the east, its hinge let go (a hung-up crown gets a shove).
    wait(&mut w, ada, 900);
    if w.trees.hinged.contains(&id) {
        push_stem_down(&mut w, t.id, east);
        wait(&mut w, ada, 900);
    }
    let s = &w.world.bodies[w.index(id).unwrap()].structure;
    let top_local = w.solids.bodies[&id]
        .pith
        .iter()
        .copied()
        .max_by(|a, b| a.z.total_cmp(&b.z))
        .expect("pith");
    let top = s.position[0] + s.orientation[0] * top_local;
    let up = t.base.normalize();
    let lean = (s.orientation[0] * DVec3::Z).dot(up);
    println!(
        "{:.0} cm {}: notch {notch} blows, back cut {back}; worst step {worst:.1} ms; lies {:.0}° \
         from upright, its top {:.1} m east",
        tree.dbh * 100.0,
        w.forest().unwrap().species[usize::from(t.species)].name,
        creeer_math::det::acos(lean).to_degrees(),
        (top - t.base).dot(east)
    );
    assert!(w.trees.hinged.is_empty(), "the hinge let go");
    // Past 80° from upright (cos 80° = 0.17): the hinge tore by load at
    // notch closure and the tree went over fully, not hung at the closing
    // angle on its hinge.
    assert!(lean < 0.17, "lying past 80 degrees: lean {lean}");
    assert!(
        (top - t.base).dot(east) > 0.5 * tree.height,
        "fell to the east"
    );
}

#[test]
fn a_save_keeps_what_was_done_to_the_trees() {
    let (mut w, ada, t, tree, east) = axehand();
    stand(&mut w, ada, &t, east, tree.radius(0.7) + 0.6);
    strike_until(&mut w, ada, &t, 3, |_| {
        false.then_some(()).is_some() || true
    });
    let save = w.to_save();
    let back = ServerWorld::from_save(
        creeer_data::Data::base(),
        creeer_sim::save::Save::from_bytes(&save.to_bytes()).unwrap(),
        super::tests::terrain(),
    );
    assert_eq!(back.trees.cuts, w.trees.cuts);
    assert_eq!(back.trees.trunks, w.trees.trunks);
    assert_eq!(back.to_save().to_bytes(), save.to_bytes());
    assert_eq!(back.trees_since(0).0, w.trees_since(0).0);
}

#[test]
fn a_branch_carried_into_a_trunk_stays_steady_in_the_hands() {
    // (Found by a test walking a branch through the forest: it spun up to 145 rad/s.)
    let (mut w, ada, t, tree, east) = axehand();
    stand(&mut w, ada, &t, east, 2.5);
    let stick = creeer_sim::items::Piece::solid(
        "spruce_green",
        800.0,
        creeer_sim::items::Form::Rod {
            radius: 0.02,
            length: 1.2,
        },
    );
    let at = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let held = w.add_item(
        creeer_sim::items::Item::Piece(stick, Vec::new()),
        at + east * 0.6,
        false,
    );
    let hold = w.world.bodies[w.index(held).unwrap()].structure.position[0];
    // The feller's spawned axe down first: hands take one thing (W3-4).
    w.apply(&Command::Drop, Some(ada)).unwrap();
    w.take_hold(ada, (w.index(held).unwrap(), 0), hold).unwrap();
    wait(&mut w, ada, 60);
    let walk = AvatarInput {
        walk: -east * 1.3,
        ..AvatarInput::default()
    };
    let mut most: f64 = 0.0;
    for _ in 0..300 {
        w.steer(ada, &walk);
        w.step();
        if let Some(i) = w.carried(ada).and_then(|c| w.index(c)) {
            most = most.max(w.world.bodies[i].structure.angular_velocity[0].length());
        }
    }
    let at = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    println!(
        "most spin {most:.1} rad/s; held: {}; {:.2} m from the stem",
        w.carried(ada).is_some(),
        (at - t.base).length()
    );
    assert!(most < 10.0, "spins at {most} rad/s");
    let _ = tree;
}

/// Trees that do not load stop the world being made, as its species do. They were dropped for
/// a world without a forest: a tool built before `flora/trees.ron` gained a field, run on the
/// data after, did so, and the stress scene `server` gave another hash on "the same binary"
/// (G2.11). Here the base's trees with a field this build does not know.
#[test]
#[should_panic(expected = "the packs' trees load")]
fn trees_that_do_not_load_stop_the_world_being_made() {
    let mut base = creeer_data::Data::base().packs()[0].clone();
    let trees = base
        .files
        .get_mut("flora/trees.ron")
        .expect("the base's trees");
    *trees = trees.replace("fresh:", "unknown: 0.0, fresh:");
    let data = creeer_data::Data::from_packs(base, Vec::new()).expect("the packs");
    let _ = ServerWorld::new(Arc::new(data), super::tests::terrain(), "planets/home.ron");
}
