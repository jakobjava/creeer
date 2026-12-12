//! Staging helpers for the piece-by-piece crown test (split from
//! `trees_tests_c` for the 400-line rule): hand distance, the mass ledger's
//! parts, waiting for a landed crown to stop, and standing once per target.

use super::trees_tests::{put, wait};
use super::trees_tests_b::surface_point;
use super::*;

/// Hand-to-target distance (m) as the reach law measures it (hands from her centre).
pub(super) fn hands_dist(w: &ServerWorld, ada: EntityId, at: DVec3) -> f64 {
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    (at - creeer_sim::reach::hands(centre, centre.normalize())).length()
}

/// The ledger's parts (stump, solid bodies, bond foliage, laid loose), kg.
pub(super) fn ledger_parts(w: &ServerWorld, tree_id: u64) -> [f64; 4] {
    [
        w.solids.standing.get(&tree_id).map_or(0.0, |s| s.mass()),
        w.solids.bodies.values().map(|s| s.mass()).sum(),
        w.solids.bonds.iter().map(|b| b.foliage_kg).sum(),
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
pub(super) fn stage_at(
    w: &mut ServerWorld,
    ada: EntityId,
    axe: &mut EntityId,
    id: EntityId,
    at_local: DVec3,
    prefer: DVec3,
) -> DVec3 {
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
        *axe = retake_axe(w, ada, *axe);
        let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let drift = (centre - feet).reject_from(feet.normalize()).length();
        let d = hands_dist(w, ada, at);
        let fallen = w.person(ada).is_some_and(|p| p.fallen());
        eprintln!("CUTDBG stage id {id:?} hands {d:.2} drift {drift:.2} fallen {fallen}");
        if drift < 0.6 && !fallen && d < 2.2 {
            return dir;
        }
    }
    panic!("no side to stand at for {id:?} (every side ejected her or was out of reach)");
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
