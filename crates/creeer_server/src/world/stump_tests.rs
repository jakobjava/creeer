//! A tree felled with a stone axe, its stump struck and what still holds it cut, by a player's
//! commands alone (ADR-0170): blows go on doing something, a stump stays a stump, and a trunk
//! does not hang on twigs.

use super::tests::world;
use super::trees_tests::{stand, wait};
use super::trees_tests_d::{laid_mass, surface_point};
use super::*;
use creeer_math::glam::DQuat;
use creeer_net::message::Target;
use creeer_sim::trees::Standing;

/// The `pick`th nearest conifer a stone axe takes down in reasonable time, felled by ada, who
/// stands before it still; and where from.
fn cut_down(pick: usize) -> (ServerWorld, EntityId, Standing, DVec3) {
    let mut w = world().with_nothing().expect("a beginning");
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 30);
    let (spawn, up) = (w.spawn, w.spawn.normalize());
    let forest = w.forest().expect("trees");
    let mut thin: Vec<_> = (forest.cells_near(spawn, 30.0).into_iter())
        .flat_map(|c| forest.in_cell(&w.terrain, c))
        .filter(|t| {
            let wood = &forest.species[usize::from(t.species)].wood;
            (0.12..0.35).contains(&t.dbh) && !wood.contains("birch")
        })
        .collect();
    thin.sort_by(|a, b| {
        ((a.base - spawn).length_squared()).total_cmp(&(b.base - spawn).length_squared())
    });
    let (t, tree) = w.standing(thin[pick].id).expect("it stands");
    let from = (spawn - t.base).reject_from(up).normalize();
    stand(&mut w, ada, &t, from, 1.2);
    w.creative = true;
    w.apply(&Command::HandTool { tool: 2 }, Some(ada))
        .expect("the stone axe");
    wait(&mut w, ada, 60);
    for _ in 0..40 {
        let blow = super::strike_aim_tests::strike_tree_command(&w, ada, &t, &tree, 0.9);
        let _ = w.apply(&blow, Some(ada));
        wait(&mut w, ada, 125);
        if w.trees.down.contains_key(&t.id) {
            return (w, ada, t, from);
        }
    }
    panic!("it stands after forty blows");
}

fn strike(w: &mut ServerWorld, ada: EntityId, body: EntityId, at: DVec3) -> Vec<String> {
    w.take_notes();
    let started = w.tick as f64;
    let target = Target {
        body: Some(body),
        at,
        seen: started,
    };
    w.apply(&Command::Strike { target, started }, Some(ada))
        .expect("a blow");
    wait(w, ada, 125);
    w.take_notes().into_iter().map(|(_, n)| n).collect()
}

/// No body without its matter, none of other mass than it (a splinter that took the trunk's
/// name left a trunk of nothing where it lay).
fn no_ghosts(w: &ServerWorld) {
    for (id, tree) in &w.solids.stems {
        let Some(i) = w.index(*id) else { continue };
        let solid = w.solids.bodies.get(id);
        let own = solid.unwrap_or_else(|| panic!("{id:?} of {tree}: a body of nothing"));
        let (body, own) = (w.world.bodies[i].structure.total_mass(), own.mass());
        assert!(
            body > own * 0.99,
            "{id:?}: {body:.2} kg, its wood {own:.2} kg"
        );
    }
}

/// Blow after blow on a stump takes chips and splinters off it. It stays in the ground, its
/// wood all there, and is told as the piece of wood it is, parted or not.
#[test]
fn a_struck_stump_stays_a_stump_and_is_told() {
    let (mut w, ada, t, from) = cut_down(7);
    wait(&mut w, ada, 300);
    let up = t.base.normalize();
    let whole = w.solids.bodies[&w.rooted_of(t.id).expect("a stump")].mass();
    let first = w.rooted_of(t.id);
    let (mut did, mut laid) = (0, laid_mass(&w));
    let at_first = laid;
    let stands = |w: &ServerWorld| {
        let stump = w.rooted_of(t.id).expect("the stump, in the ground still");
        let (pos, turn) = w.piece_world_pose(stump).expect("a stump");
        let (lo, hi) = w.solids.bodies[&stump].bounds().expect("wood");
        let top = pos + turn * DVec3::new(0.0, 0.0, hi.z);
        let drawn = w.solid_drawn(stump).expect("told as a body").5;
        let body = &w.world.bodies[w.index(stump).expect("a body")].structure;
        let seen = body.position[0] + body.orientation[0] * (drawn + DVec3::Z * hi.z);
        assert!((seen - top).length() < 1e-6, "drawn beside where it is");
        ((top - t.base).dot(up), hi.z - lo.z)
    };
    let stood = stands(&w);
    for blow in 0..8 {
        let stump = w.rooted_of(t.id).expect("the stump, in the ground");
        let at = surface_point(&w, stump, t.base + up * 0.6, from);
        let notes = strike(&mut w, ada, stump, at);
        assert!(
            !notes.iter().any(|n| n.contains("nothing moves")),
            "blow {blow}: {notes:?}"
        );
        did += usize::from(!notes.is_empty() || laid_mass(&w) > laid);
        laid = laid_mass(&w);
        let stump = w.rooted_of(t.id).expect("the stump, in the ground still");
        assert!(w.is_rooted_root(stump), "blow {blow}: loose");
        assert!(
            w.solid_drawn(stump).is_some() && !w.told_with_tree(stump),
            "blow {blow}: not told"
        );
        let now = stands(&w);
        assert!(now.0 < stood.0 + 0.01, "blow {blow}: {stood:?} to {now:?}");
        assert!(now.1 > stood.1 - 0.15, "blow {blow}: {stood:?} to {now:?}");
        no_ghosts(&w);
    }
    assert!(did >= 6, "{did} of 8 blows did something");
    let left = w.solids.bodies[&w.rooted_of(t.id).expect("the stump")].mass();
    println!(
        "{first:?} {whole:.1} kg, after eight blows {:?} {left:.1} kg, {:.2} kg laid about",
        w.rooted_of(t.id),
        laid - at_first
    );
    assert!(left > 0.8 * whole, "{left:.1} of {whole:.1} kg left");
    // (The trunk did not stay up on the two branches it came down on, its butt 3 m high.)
    let trunk = (w.solids.stems.iter())
        .filter(|(_, tree)| **tree == t.id)
        .max_by(|a, b| {
            let mass = |id: &EntityId| {
                w.solids
                    .bodies
                    .get(id)
                    .map_or(0.0_f64, creeer_sim::solid::SolidBody::mass)
            };
            mass(a.0).total_cmp(&mass(b.0))
        });
    let trunk = *trunk.expect("the trunk").0;
    let (pos, turn) = w.piece_world_pose(trunk).expect("the trunk");
    let (lo, _) = w.solids.bodies[&trunk].bounds().expect("wood");
    let butt = pos + turn * DVec3::new(0.0, 0.0, lo.z);
    let (gap, _) = (w.world.ground.as_ref().expect("ground")).density_gradient(butt);
    println!(
        "the butt {gap:.2} m up, leaning {:.0} degrees",
        lean(&w, trunk)
    );
    assert!(gap < 0.6, "the butt {gap:.2} m up");
}

/// A tree that hangs in its neighbour comes off its stump when the strip that holds it is cut.
#[test]
fn what_still_holds_a_hung_tree_is_cut_through() {
    let (mut w, ada, t, _) = cut_down(2);
    wait(&mut w, ada, 480);
    let stem = *w.trees.hinged.iter().next().expect("it hangs, held");
    let hung = lean(&w, stem);
    let up = t.base.normalize();
    let (pos, turn) = w.piece_world_pose(stem).expect("a stem");
    let strip = pos + turn * w.trees.hinged_pivots[&stem].0;
    let me = w.world.bodies[w.index(ada).expect("ada")]
        .structure
        .position[0];
    let side = (strip - me).reject_from(up).normalize();
    stand(&mut w, ada, &t, side, 1.25);
    for blow in 0..30 {
        if !w.trees.hinged.contains(&stem) {
            println!("off its stump after {blow} blows");
            break;
        }
        let eye = w.world.bodies[w.index(ada).expect("ada")]
            .structure
            .position[0]
            + up * 0.75;
        let look = (strip + up * 0.01 - eye).normalize();
        // (What they see there: the nearest of the stump and the stem.)
        let (_, body, at) = ([Some(stem), w.rooted_of(t.id)].into_iter().flatten())
            .filter_map(|id| {
                let (pos, turn) = w.piece_world_pose(id)?;
                let own = turn.conjugate();
                let hit = w.solids.bodies[&id].raycast(own * (eye - pos), own * look, 3.0)?;
                let at = pos + turn * hit.point;
                Some(((at - eye).length(), id, at))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .expect("wood before them");
        strike(&mut w, ada, body, at);
        no_ghosts(&w);
    }
    assert!(!w.trees.hinged.contains(&stem), "held after thirty blows");
    wait(&mut w, ada, 400);
    let now = lean(&w, stem);
    println!("it leant {hung:.1} degrees, now {now:.1}");
    assert!(now > hung + 5.0, "it leant {hung:.1} degrees, now {now:.1}");
}

/// How far from upright a stem leans (degrees).
fn lean(w: &ServerWorld, stem: EntityId) -> f64 {
    let (pos, turn) = w.piece_world_pose(stem).expect("the trunk");
    let along = turn * DVec3::Z;
    along.angle_between(pos.normalize()).to_degrees()
}

/// A branch pressed along itself bends the more the nearer it comes to Euler's load, and folds
/// there; drawn along itself it does not.
#[test]
fn a_branch_pressed_along_itself_bows_and_folds() {
    let (mut w, _, t, _) = cut_down(7);
    let stem = (w.solids.bonds.iter())
        .map(|b| b.stem)
        .find(|stem| w.solids.stems.get(stem) == Some(&t.id) && !w.is_rooted_root(*stem))
        .expect("a crown");
    w.refresh_compound_cache(stem);
    let cache = w.solids.compound_cache[&stem].clone();
    let bond = (w.solids.bonds.iter()).find(|b| b.stem == stem).cloned();
    let bond = bond.expect("a branch");
    let piece = (cache.pieces.iter()).find(|p| p.0 == bond.branch);
    let piece = piece.expect("its piece");
    let along = (piece.3 - bond.stem_local).normalize();
    let bowed = |newtons: f64| w.bowed(&bond, piece, -along * newtons);
    assert!((bowed(0.0) - 1.0).abs() < 1e-12 && (bowed(-1e9) - 1.0).abs() < 1e-12);
    // Where it bends twice as much, half of Euler's load; it folds at twice that.
    let (mut lo, mut hi) = (0.0, 1e9);
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if bowed(mid) < 2.0 { lo = mid } else { hi = mid }
    }
    println!("folds at {:.0} N", 2.0 * lo);
    assert!(lo > 1.0 && bowed(1.98 * lo).is_finite() && bowed(2.02 * lo).is_infinite());
}

/// Waits till a tree that came down has done breaking what it lies on: no branch has come off
/// for four seconds. It does so within a minute.
pub(super) fn till_it_lies(w: &mut ServerWorld, by: EntityId) {
    let (mut held, mut still) = (w.solids.bonds.len(), 0);
    for _ in 0..3600 {
        wait(w, by, 1);
        let now = w.solids.bonds.len();
        still = if now == held { still + 1 } else { 0 };
        held = now;
        if still == 240 {
            return;
        }
    }
    panic!("its branches still break after a minute");
}

/// Turns the axe in `by`'s hands to chop piece `id` across its grain, as one does with the wheel:
/// along it the same blow splits. The turn to hold it at.
pub(super) fn axe_across(w: &mut ServerWorld, by: EntityId, id: EntityId) -> DQuat {
    let (at, lies) = w.piece_world_pose(id).expect("a piece");
    let grain = lies * w.solids.bodies[&id].grain.unwrap_or(DVec3::Z);
    let across = grain.cross(at).normalize();
    let now = super::tools_items_tests3::held_turn(w, by);
    if (now * DVec3::X).dot(across).abs() > 0.99 {
        return now;
    }
    super::tools_items_tests3::steer_haft_along(w, by, across)
}
