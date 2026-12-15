//! *lumberjack* (G1.10): four players in the forest, 45 m from the spawn's clearing, each with
//! the steel axe at a tree of 12–20 cm. The trees stand notched half through on their far side,
//! as a feller leaves them before the back cut (a notch takes minutes of blows, more than a
//! scene's 40 s): each player cuts in from the near side until its tree goes over, then bucks
//! its trunk where it lies. Trees fall, hinge, roll and come apart while the others work.

use super::Play;
use super::record::Act;
use super::scenes::world;
use super::work::{apart, at, towards};
use crate::ServerWorld;
use creeer_math::glam::DVec3;
use creeer_net::message::Command;
use creeer_sim::trees::Standing;
use creeer_terrain::Terrain;
use creeer_terrain::geology::deposits::tangent_frame;
use std::sync::Arc;

/// How far from the spawn the forest is worked (m: past the clearing), and how high the cut is.
const OUT: f64 = 45.0;
const CUT: f64 = 0.7;
/// The trees' girths (m at breast height), and how far apart they stand at least (m).
const GIRTH: (f64, f64) = (0.12, 0.20);
const APART: f64 = 6.0;
/// The ticks between a player's blows (a swing's cycle and a little).
const EVERY: u32 = 125;

/// The world: the spawn moved into the forest, and the four trees notched from the east.
pub fn lumber_world(terrain: Arc<Terrain>) -> ServerWorld {
    let mut w = world(terrain);
    let (east, _) = tangent_frame(w.spawn().normalize());
    let there = w.ground_under(w.spawn() + east * OUT);
    w.set_spawn(there);
    for t in trees(&w) {
        assert!(w.notch_tree(t.id, CUT, 0.0), "a standing tree");
    }
    w
}

/// The four trees worked, nearest the spawn first, each apart from the others.
pub fn trees(w: &ServerWorld) -> Vec<Standing> {
    let Some(forest) = w.forest() else {
        return Vec::new();
    };
    let spawn = w.spawn();
    let mut near: Vec<Standing> = (forest.cells_near(spawn, 30.0).into_iter())
        .flat_map(|c| forest.in_cell(&w.terrain, c))
        .filter(|t| (GIRTH.0..GIRTH.1).contains(&t.dbh))
        .collect();
    near.sort_by(|a, b| {
        let d = |t: &Standing| (t.base - spawn).length();
        d(a).total_cmp(&d(b)).then(a.id.cmp(&b.id))
    });
    let mut chosen: Vec<Standing> = Vec::new();
    for t in near {
        if chosen.iter().all(|c| (c.base - t.base).length() > APART) {
            chosen.push(t);
        }
        if chosen.len() == 4 {
            break;
        }
    }
    chosen
}

/// *lumberjack*'s acts this tick.
pub fn lumberjack(tick: u32, play: &Play) -> Vec<Act> {
    let w = &play.server.world;
    let trees = trees(w);
    let parts = w.tree_parts();
    (0..play.players())
        .map(|k| {
            let Some(t) = trees.get(k) else {
                return Act::default();
            };
            let me = play.avatar(k);
            let index = u32::try_from(k).unwrap_or(0);
            let mine = tick % EVERY == (31 * index) % EVERY;
            if tick == 1 {
                let mut act = Act::default();
                act.commands.push(Command::HandTool { tool: 2 });
                return act;
            }
            if !w.down(t.id) {
                return felling(play, k, t, me, mine);
            }
            // The down part nearest it (its own tree's trunk or another's, whichever it
            // stands by: the k-th part by creation is across the clearing as often as not,
            // behind standing trunks it cannot walk through).
            let part = parts
                .iter()
                .filter_map(|&id| at(play, id).map(|p| (apart(me, p), id)))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, id)| id)
                .or_else(|| parts.last().copied());
            part.map_or_else(Act::default, |id| bucking(play, k, id, me, mine))
        })
        .collect()
}

/// To the tree's west, its notch's far side, and a blow into it every cycle.
fn felling(play: &Play, k: usize, t: &Standing, me: DVec3, mine: bool) -> Act {
    let forest = play.server.world.forest();
    let grown = forest.map(|f| f.grow(t));
    let r = grown.as_ref().map_or(0.1, |g| g.radius(CUT));
    let stand = t.base + t.turn * (DVec3::NEG_X * (r + 0.6));
    let mut act = Act::walk(towards(me, stand, 0.15));
    if mine
        && apart(me, stand) < 0.5
        && let (Some(forest), Some(grown)) = (forest, &grown)
    {
        // Aim as a player does: at the bowed surface point facing her, along her look.
        let species = &forest.species[usize::from(t.species)];
        let leaned =
            creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
        let on_axis = grown.centreline_at(CUT);
        let local_me = leaned.conjugate() * (me - t.base);
        let from = (local_me - on_axis)
            .reject_from(DVec3::Z)
            .normalize_or(DVec3::X);
        let at = t.base + leaned * (on_axis + from * grown.surface_radius(CUT));
        let look = (at - me).normalize_or(DVec3::X);
        let seen = play.client(k).drawn_at();
        act.commands
            .push(play.client(k).strike_tree_command(t.id, at, look, seen));
    }
    act
}

/// To the down trunk `id`, and a blow on its middle every cycle.
fn bucking(play: &Play, k: usize, id: creeer_net::entity::EntityId, me: DVec3, mine: bool) -> Act {
    // The trunk's pith points nearest the player first: walking to mid-span ends
    // against the trunk's side metres short (the prediction walks through where
    // the server stops), and the nearest point may be the thin tip end, whose
    // drawn radius the eye ray can miss while the trunk settles (measured).
    let near: Vec<DVec3> = {
        let w = &play.server.world;
        let Some((pos, turn)) = w.piece_world_pose(id) else {
            return Act::default();
        };
        let Some(pith) = w.solid_pith(id) else {
            return Act::default();
        };
        let mut pts: Vec<DVec3> = pith.iter().map(|p| pos + turn * *p).collect();
        pts.sort_by(|a, b| {
            (a - me)
                .length_squared()
                .total_cmp(&(b - me).length_squared())
        });
        pts
    };
    let Some(&there) = near.first() else {
        return Act::default();
    };
    // Stand beside the trunk at its middle (walking at the axis point itself ends against
    // the trunk's side metres short, the prediction walking through where the server stops).
    let side0 = (me - there)
        .reject_from(there.normalize())
        .normalize_or(DVec3::X);
    let mut act = Act::walk(towards(me, there + side0 * 1.3, 0.25));
    if mine && apart(me, there) < 1.6 {
        let client = play.client(k);
        // Aim from the player's eye at the trunk, scanning the nearest pith
        // points as a player's crosshair would: the point lands beside her,
        // inside reach. (Aiming from a point beyond the trunk, or down at its
        // centre from above, lands metres along the stem where she cannot
        // reach — measured refused at 4.9 m from the hands; and crown branches
        // lying over the stem occlude a centre aim but not the surface facing
        // her at some point along it.)
        let up = me.normalize();
        let eye = creeer_sim::reach::eye(me, up);
        let landed = near
            .iter()
            .take(12)
            .filter_map(|p| {
                let dir = (*p - eye).normalize_or(DVec3::X);
                client.aim(eye, dir, 5.0)
            })
            .find(|a| a.body == Some(id));
        if let Some(a) = landed {
            act.commands.push(client.strike_command(a));
        }
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::play::scenes::{scene, terrain};

    /// The stems of `trees` player `k` draws now (m): each standing tree's up to its cut if
    /// down, and the down parts in view. `heights` is each tree's grown height, grown
    /// once by the caller: a standing tree's height never changes, and growing it here, per
    /// tree per tick per client, rebuilt the same skeleton thousands of times.
    fn drawn_stems(play: &Play, k: usize, trees: &[Standing], heights: &[f64]) -> f64 {
        let c = play.client(k);
        let standing: f64 = (trees.iter().zip(heights))
            .map(
                |(t, height)| match c.trees.get(&t.id).filter(|cut| cut.down) {
                    Some(cut) => cut.z,
                    None => *height,
                },
            )
            .sum();
        let poses = c.poses();
        let stems: std::collections::BTreeSet<_> =
            play.server.world.tree_parts().into_iter().collect();
        let parts: f64 = (c.kinds.iter())
            .filter(|(id, _)| poses.contains_key(id) && stems.contains(id))
            .filter_map(|(_, kind)| match kind {
                creeer_net::entity::Kind::Solid(sol) => {
                    let spec: creeer_sim::solid::codec::SolidSpec =
                        creeer_math::codec::Reader::new(&sol.spec).get().ok()?;
                    let solid = creeer_sim::solid::SolidBody::from_spec(spec);
                    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                    for cell in solid.cells().iter() {
                        lo = lo.min(cell.bounds.0.z);
                        hi = hi.max(cell.bounds.1.z);
                    }
                    (hi > lo).then_some(hi - lo)
                }
                _ => None,
            })
            .sum();
        standing + parts
    }

    /// The whole scene: every tree goes over, and blows then fall on the trunks where they lie.
    /// Every client draws the four trees' stems whole every tick (2026-10-28, the user: "the
    /// tree flashes when the branch gets removed"): a part limbed or bucked was drawn by none
    /// for 3 ticks, its pieces drawn only once the past drawn reached them (`client/held.rs`).
    #[test]
    fn the_lumberjacks_fell_their_trees_and_buck_them() {
        let s = scene("lumberjack").expect("the scene");
        let mut play = Play::new((s.build)(terrain()), s.name, s.players, &terrain());
        let chosen = trees(&play.server.world);
        assert_eq!(chosen.len(), 4, "four trees to fell");
        let heights: Vec<f64> = {
            let forest = play.server.world.forest().expect("a forest");
            chosen.iter().map(|t| forest.grow(t).height).collect()
        };
        let whole: Vec<f64> = (0..4)
            .map(|k| drawn_stems(&play, k, &chosen, &heights))
            .collect();
        let (mut asked, mut fell, mut on_trunks) = (0, 0, 0);
        for t in 0..s.ticks.0 {
            let acts = (s.script)(t, &play);
            asked += acts.iter().map(|a| a.commands.len()).sum::<usize>();
            play.tick(&acts);
            // (Less only the kerfs, a few centimetres each.)
            for (k, whole) in whole.iter().enumerate() {
                let drawn = drawn_stems(&play, k, &chosen, &heights);
                assert!(
                    drawn > whole - 0.3,
                    "tick {t}: player {k} draws {drawn:.2} m of the stems' {whole:.2} m"
                );
            }
            // Aimed at along every down part, twice: the second builds no shape (2026-10-28:
            // every part's hull was built at every aim, 0.7 ms each, twice a frame).
            if t % 60 == 0 {
                let c = play.client(0);
                let eye = c
                    .avatar()
                    .map_or(DVec3::ZERO, |a| a.position + a.position.normalize() * 1.6);
                let poses = c.poses();
                let stems: std::collections::BTreeSet<_> =
                    play.server.world.tree_parts().into_iter().collect();
                let rays: Vec<DVec3> = (c.kinds.iter())
                    .filter(|(id, k)| {
                        stems.contains(id) && matches!(k, creeer_net::entity::Kind::Solid(_))
                    })
                    .filter_map(|(id, _)| Some((poses.get(id)?.position - eye).normalize()))
                    .collect();
                let mut built = Vec::new();
                for _ in 0..2 {
                    for &d in &rays {
                        let _ = c.aim(eye, d, 40.0);
                    }
                    built.push(c.aim_shapes_built());
                }
                assert_eq!(built[0], built[1], "tick {t}: shapes built again");
            }
            let blows = play.server.world.take_blows();
            let parts = play.server.world.tree_parts();
            on_trunks += blows
                .iter()
                .filter(|b| b.on.is_some_and(|on| parts.contains(&on)))
                .count();
            fell += blows.len();
        }
        let w = &play.server.world;
        let down = chosen.iter().filter(|t| w.down(t.id)).count();
        println!("{asked} asked, {fell} blows, {on_trunks} on trunks; {down} down");
        assert_eq!(down, 4, "every tree went over");
        assert!(on_trunks >= 4, "blows on the trunks where they lie");
    }
}

#[cfg(test)]
mod probe {
    use crate::play::scenes::{scene, terrain};

    #[test]
    #[ignore = "slow: prints whether the down parts come to rest"]
    fn felled_parts_rest() {
        let s = scene("lumberjack").unwrap();
        let mut play = crate::play::Play::new((s.build)(terrain()), s.name, s.players, &terrain());
        for t in 0..3000 {
            let acts = if t < 1200 {
                (s.script)(t, &play)
            } else {
                vec![super::Act::default(); 4]
            };
            let c = play.tick(&acts);
            if t % 150 == 0 {
                let w = &play.server.world;
                let asleep: Vec<String> = (w.tree_parts().iter())
                    .map(|id| {
                        let b = &w.world.bodies[w.index(*id).unwrap()];
                        let s = &b.structure;
                        format!(
                            "{} v{:.3} w{:.3} h{}",
                            b.sleep.asleep,
                            s.velocity[0].length(),
                            s.angular_velocity[0].length(),
                            w.hinged_part(*id)
                        )
                    })
                    .collect();
                println!("tick {t}: {:.1} ms; parts asleep {asleep:?}", c.ms);
            }
        }
    }
}
