//! Staging helpers for the piece-by-piece crown test (split from
//! `trees_tests_c` for the 400-line rule): hand distance, the mass ledger's
//! parts, waiting for a landed crown to stop, and standing once per target.

use super::trees_tests::{push_stem_down, put, stand, strike_until, tree_is_down, wait};
use super::*;
use creeer_math::glam::DVec2;
use creeer_net::message::Target;

/// Hand-to-target distance (m) as the reach law measures it (hands from her centre).
pub(super) fn hands_dist(w: &ServerWorld, ada: EntityId, at: DVec3) -> f64 {
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    (at - creeer_sim::reach::hands(centre, centre.normalize())).length()
}

/// Every solid id carrying this tree's matter (GS-9: the world holds every
/// materialised neighbour's pieces too, so the ledger scopes to this tree):
/// its rooted stump, its tagged stems/fragments, pieces carrying its foliage
/// seed (severed branch pieces inherit it), and compound pieces of those.
pub(super) fn tree_matter_ids(
    w: &ServerWorld,
    tree_id: u64,
) -> std::collections::BTreeSet<EntityId> {
    let mut ids = std::collections::BTreeSet::new();
    if let Some(root) = w.rooted_of(tree_id) {
        ids.insert(root);
    }
    for (id, tid) in &w.solids.stems {
        if *tid == tree_id {
            ids.insert(*id);
        }
    }
    if let Some(forest) = w.forest()
        && let Some(standing) = forest.find(&w.terrain, tree_id)
    {
        for (id, seed) in &w.solids.foliage {
            if *seed == standing.seed {
                ids.insert(*id);
            }
        }
    }
    let roots: Vec<EntityId> = ids.iter().copied().collect();
    for (pid, (root, _, _)) in &w.solids.piece_pose {
        if roots.contains(root) {
            ids.insert(*pid);
        }
    }
    ids
}

/// The ledger's parts (stump, solid bodies, bond foliage, laid loose), kg,
/// scoped to this tree's matter (`tree_matter_ids`).
pub(super) fn ledger_parts(w: &ServerWorld, tree_id: u64) -> [f64; 4] {
    let stump_id = w.rooted_of(tree_id);
    let ids = tree_matter_ids(w, tree_id);
    [
        w.solids
            .bodies
            .get(&w.rooted_of(tree_id).expect("rooted"))
            .map_or(0.0, |s| s.mass()),
        w.solids
            .bodies
            .iter()
            .filter(|(id, _)| ids.contains(id) && Some(**id) != stump_id)
            .map(|(_, s)| s.mass())
            .sum(),
        w.solids
            .bonds
            .iter()
            .filter(|b| ids.contains(&b.stem))
            .map(|b| b.foliage_kg)
            .sum(),
        w.items.laid.values().map(|(item, ..)| item.mass()).sum(),
    ]
}

pub(super) fn print_ledger(tag: &str, w: &ServerWorld, tree_id: u64) {
    let p = ledger_parts(w, tree_id);
    eprintln!(
        "LEDGERDBG {tag}: stump {:.6} bodies {:.6} foliage {:.6} laid {:.6} total {:.6}",
        p[0],
        p[1],
        p[2],
        p[3],
        p.iter().sum::<f64>()
    );
}

/// Stages ada ONCE for a target at `at_local` on `id`: a fixed horizontal side
/// (tried in order of closeness to `prefer`), 1.0 m out from the aimed surface
/// point, keeping the first side where she stands still, upright and in reach
/// after settling — a side under the crown or down a steep face ejects or
/// slides her (measured: 45 m in 200 blows when the side was blind).
/// Tries to place Ada on a clear standing side around `at_local` of `id`,
/// returning the chosen outward direction or `None` if every side is blocked.
pub(super) fn try_stage_at(
    w: &mut ServerWorld,
    ada: EntityId,
    axe: &mut EntityId,
    id: EntityId,
    at_local: DVec3,
    prefer: DVec3,
) -> Option<DVec3> {
    let pose = |w: &ServerWorld| w.piece_world_pose(id).expect("target a piece pose");
    let (pos, turn) = pose(w);
    let axis0 = pos + turn * at_local;
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(axis0.normalize());
    let mut dirs: Vec<DVec3> = (0..8)
        .map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let a = k as f64 * std::f64::consts::FRAC_PI_4;
            (east * creeer_math::det::cos(a) + north * creeer_math::det::sin(a))
                .reject_from(axis0.normalize())
                .normalize_or(east)
        })
        .collect();
    dirs.sort_by(|a, b| b.dot(prefer).total_cmp(&a.dot(prefer)));
    for dir in dirs {
        let (pos, turn) = pose(w);
        let at = surface_point(w, id, pos + turn * at_local, dir);
        let feet = w.ground_under(at + dir * 1.0);
        put(w, ada, feet);
        wait(w, ada, 25);
        let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let drift = (centre - feet).reject_from(feet.normalize()).length();
        let d = hands_dist(w, ada, at);
        let fallen = w.person(ada).is_some_and(|p| p.fallen());
        if drift < 0.6 && !fallen && d < 2.2 {
            *axe = retake_axe(w, ada, *axe);
            return Some(dir);
        }
    }
    None
}

pub(super) fn stage_at(
    w: &mut ServerWorld,
    ada: EntityId,
    axe: &mut EntityId,
    id: EntityId,
    at_local: DVec3,
    prefer: DVec3,
) -> DVec3 {
    try_stage_at(w, ada, axe, id, at_local, prefer).unwrap_or_else(|| {
        panic!("no side to stand at for {id:?} (every side ejected her or was out of reach)")
    })
}

/// Waits until the given bodies stop moving (still for three 60-tick polls, or
/// 6000 ticks): a felled crown on a slope can creep and roll for metres after
/// landing (measured 33 m), and no staging survives a moving target.
pub(super) fn wait_for_rest(w: &mut ServerWorld, ada: EntityId, ids: &[EntityId]) {
    // Pieces ride their compound root's body: track roots (deduped).
    let roots_of = |w: &ServerWorld| -> Vec<EntityId> {
        let mut roots: Vec<EntityId> = ids.iter().map(|id| w.compound_root_of(*id)).collect();
        roots.sort();
        roots.dedup();
        roots
    };
    let origins = |w: &ServerWorld| -> Vec<(EntityId, DVec3)> {
        roots_of(w)
            .into_iter()
            .filter_map(|root| {
                w.index(root)
                    .map(|i| (root, w.world.bodies[i].structure.position[0]))
            })
            .collect()
    };
    let mut prev = origins(w);
    let mut calm = 0;
    for _ in 0..50 {
        wait(w, ada, 60);
        let now = origins(w);
        let moved = now
            .iter()
            .map(|(id, p)| {
                prev.iter()
                    .find(|(q, _)| q == id)
                    .map_or(0.0, |(_, b)| (*p - *b).length())
            })
            .fold(0.0, f64::max);
        let fast = roots_of(w).iter().filter_map(|id| w.index(*id)).any(|i| {
            let s = &w.world.bodies[i].structure;
            s.velocity[0].length() > 0.02 || s.angular_velocity[0].length() > 0.02
        });
        if moved < 0.005 && !fast {
            calm += 1;
            if calm >= 3 {
                return;
            }
        } else {
            calm = 0;
        }
        prev = now;
    }
    eprintln!("CUTDBG wait_for_rest gave up after 3000 ticks");
}

/// Takes the axe up again if a blow tore it loose (she does not move).
pub(super) fn retake_axe(w: &mut ServerWorld, ada: EntityId, axe: EntityId) -> EntityId {
    if w.carried(ada) != Some(axe)
        && !w.person(ada).is_some_and(|p| p.fallen())
        && let Some(item) = w.remove_item(axe)
    {
        let _ = w.apply(&Command::Drop, Some(ada));
        w.put_in_hands(ada, item).ok();
        if let Some(now) = w.carried(ada) {
            wait(w, ada, 30);
            return now;
        }
    }
    axe
}

pub(super) fn tree_ledger(w: &ServerWorld, tree_id: u64) -> f64 {
    ledger_parts(w, tree_id).iter().sum()
}

/// Everything laid loose in the world (kg of items on the ground).
pub(super) fn laid_mass(w: &ServerWorld) -> f64 {
    w.items.laid.values().map(|(item, ..)| item.mass()).sum()
}

/// The world surface point of `id`'s solid cast from `outside` (a world point 0.5 m out
/// from `axis_point` along `outward`) towards the solid: where a player's aim lands.
pub(super) fn surface_point(
    w: &ServerWorld,
    id: EntityId,
    axis_point: DVec3,
    outward: DVec3,
) -> DVec3 {
    // `id` is a piece solid id: its world pose is its compound root's body
    // pose composed with its pose in the root frame.
    let (pos, turn) = w.piece_world_pose(id).expect("a piece pose");
    let solid = w.solids.bodies.get(&id).expect("a solid");
    let inv = turn.conjugate();
    let origin = inv * (axis_point + outward * 0.5 - pos);
    let dir = (inv * -outward).normalize_or(DVec3::NEG_X);
    solid
        .raycast(origin, dir, 2.0)
        .map_or(axis_point, |h| pos + turn * h.point)
}

/// Strikes `id` at world `at` with ada's axe (re-taking it if a blow tore it loose),
/// standing on the ground `off` m out from the point towards where ada already stands.
/// Returns true when the strike command was accepted.
#[allow(dead_code)]
pub(super) fn strike_at(
    w: &mut ServerWorld,
    ada: EntityId,
    axe: EntityId,
    id: EntityId,
    at: DVec3,
    off: f64,
) -> bool {
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let side = (me - at).reject_from(at.normalize()).normalize_or(DVec3::X);
    let feet = w.ground_under(at + side * off);
    put(w, ada, feet);
    wait(w, ada, 10);
    if w.carried(ada) != Some(axe)
        && let Some(item) = w.remove_item(axe)
    {
        w.put_in_hands(ada, item).ok();
        wait(w, ada, 30);
    }
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    let res = w.apply(
        &Command::Strike {
            target: Target {
                body: Some(id),
                at,
                seen: now,
            },
            started: now,
        },
        Some(ada),
    );
    if let Err(e) = &res {
        eprintln!("STRIKEDBG rejected: {e}");
    }
    res.is_ok()
}

/// Fells the axehand tree by real blows (notch, back cut, a push if it hangs).
pub(super) fn down_by_blows(
    w: &mut ServerWorld,
    ada: EntityId,
    t: &creeer_sim::trees::Standing,
    tree: &creeer_sim::trees::Tree,
    east: DVec3,
) {
    let r = tree.radius(0.7);
    stand(w, ada, t, east, r + 0.6);
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &ServerWorld| {
        w.solids
            .bodies
            .get(&w.rooted_of(t.id).expect("rooted"))
            .and_then(|s| s.slice_section(DVec3::new(0.0, 0.0, 0.7), DVec3::Z))
            .is_some_and(|sec| sec.area <= 0.46 * whole)
    };
    strike_until(w, ada, t, 400, half);
    stand(w, ada, &t.clone(), -east, r + 0.6);
    wait(w, ada, 90);
    let is_down = |w: &ServerWorld| tree_is_down(w, t.id);
    strike_until(w, ada, t, 400, is_down);
    wait(w, ada, 900);
    push_stem_down(w, t.id, east);
    wait(w, ada, 600);
}

/// Fells the axehand tree directly (no blows): its compound stands ready.
pub(super) fn down_directly(
    w: &mut ServerWorld,
    t: &creeer_sim::trees::Standing,
    tree: &creeer_sim::trees::Tree,
) -> EntityId {
    w.ensure_rooted(t.id).expect("the rooted tree");
    let pivot2 = tree.centreline_at(0.7).truncate();
    w.go_over(t.id, (t, tree), 0.7, Some((pivot2, DVec2::X)));
    super::trees_tests::falling_stem(w, t.id)
}

/// A spruce with a clear fall corridor to its east (no neighbour trunk
/// within 3 m of its fall line), staged with ada and her steel axe; with
/// `flat`, the ground along the corridor must also rise less than 1.5 m
/// (on a slope a landed crown creeps and rolls when struck — measured).
pub(super) fn corridor_tree(
    flat: bool,
) -> (
    ServerWorld,
    EntityId,
    creeer_sim::trees::Standing,
    creeer_sim::trees::Tree,
    DVec3,
) {
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    super::tools_items_tests::steel_axe(&mut w, ada);
    let forest = std::sync::Arc::clone(w.forest().expect("the packs have trees"));
    let spawn = w.spawn();
    let (east0, _) = creeer_terrain::geology::deposits::tangent_frame(spawn.normalize());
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
        let (mut lo, mut hi, mut s) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
        while s < grown.height {
            let p = cand.base + east0 * s;
            if s >= 2.0
                && pool
                    .iter()
                    .any(|u| u.id != cand.id && (u.base - p).length() < 3.0)
            {
                return false;
            }
            let h = w.ground_under(p).dot(p.normalize());
            lo = lo.min(h);
            hi = hi.max(h);
            s += 2.0;
        }
        !flat || hi - lo < 1.5
    });
    let t = *pick.expect("a spruce with a clear eastern fall corridor");
    let tree = forest.grow(&t);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
    (w, ada, t, tree, east)
}
