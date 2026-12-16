//! *toolmaking* (G1.10): four players making their first tool, as a survival player does. Two
//! stations 3 m out from the spawn, each with a chert core, a basalt hammerstone and two
//! fresh spruce branches. At each station one player holds the core fast in his hands (a
//! loose core struck full swing skitters and rolls away) while the other knaps it three
//! times; then each puts his load down, takes up a branch, graze-peels its bark with a
//! strike along it, picks the bast up, fastens a flake on as a head with a lashing, and
//! digs the ground before it with the axe he made, a blow every cycle.

use super::Play;
use super::record::Act;
use super::scenes::world;
use super::work::{apart, towards};
use crate::ServerWorld;
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::{EntityId, Kind};
use creeer_net::message::{Command, Target};
use creeer_sim::items::{Form, Item, Piece};
use creeer_terrain::Terrain;
use creeer_terrain::geology::deposits::tangent_frame;
use std::sync::Arc;

/// How far out the stations are (m), and how far before them the players stand.
const OUT: f64 = 3.0;
const BEFORE: f64 = 0.7;
/// When each step is asked (ticks; each player a few ticks after the one before).
const TAKE: u32 = 500;
const KNAP: [u32; 3] = [640, 770, 900];
const PUT_DOWN: u32 = 1040;
const TAKE_BRANCH: u32 = 1100;
const STRIP: u32 = 1120;
const PICK_BAST: u32 = 2700;
const BIND: u32 = 3000;
const DIG_FROM: u32 = 3560;
const EVERY: u32 = 125;

/// Station `k`'s centre on the ground, where its players stand, and the way out. Players
/// pair up: `k / 2` is the station (two stations for four players).
fn station(w: &ServerWorld, k: usize) -> (DVec3, DVec3, DVec3) {
    let spawn = w.spawn();
    let (east, north) = tangent_frame(spawn.normalize());
    #[allow(clippy::cast_precision_loss)] // two stations
    let (s, c) = det::sin_cos((k / 2) as f64 * std::f64::consts::FRAC_PI_2 + 0.4);
    let out = east * c + north * s;
    let centre = w.ground_under(spawn + out * OUT);
    let stand = w.ground_under(spawn + out * (OUT - BEFORE));
    (centre, stand, out)
}

fn lump(material: &str, density: f64, size: DVec3) -> Item {
    Item::Piece(
        Piece::solid(material, density, Form::Lump { size }),
        Vec::new(),
    )
}

/// The world: at each station a core, a hammerstone and two branches, lying (one branch
/// per player of the pair).
pub fn toolmaking_world(terrain: Arc<Terrain>) -> ServerWorld {
    let mut w = world(terrain);
    for k in 0..2 {
        let (centre, _, out) = station(&w, k * 2);
        let up = centre.normalize();
        let side = out.cross(up).normalize();
        let turn = DQuat::from_rotation_arc(DVec3::Z, up);
        let core = lump("chert", 2580.0, DVec3::new(0.14, 0.10, 0.06));
        let hammer = lump("basalt", 2900.0, DVec3::new(0.10, 0.08, 0.06));
        let branch = || {
            Item::Piece(
                Piece::solid(
                    "spruce_green",
                    800.0,
                    Form::Rod {
                        radius: 0.015,
                        length: 0.6,
                    },
                ),
                Vec::new(),
            )
        };
        w.lay(core, centre, turn);
        w.lay(hammer, centre + side * 0.35, turn);
        w.lay(branch(), centre - side * 0.4, turn);
        w.lay(branch(), centre - side * 0.62, turn);
    }
    w
}

/// The laid things near `at` that `pick` takes, by the client's view of them: the first.
fn near(
    play: &Play,
    k: usize,
    at: DVec3,
    pick: impl Fn(&creeer_net::message::Laid) -> bool,
) -> Option<u64> {
    let mut found: Vec<(u64, f64)> = (play.client(k).laid.values())
        .filter(|l| (l.centre - at).length() < 0.8 && pick(l))
        .map(|l| (l.id, (l.centre - at).length()))
        .collect();
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    found.first().map(|f| f.0)
}

/// Laid bast by material (law-thick sheets are no longer "strip"-thin).
fn is_bast(l: &creeer_net::message::Laid) -> bool {
    l.word == "strip" || l.material.ends_with("_bast")
}

/// How many bast strips lie within `within` m of `at`.
fn strips_near(play: &Play, k: usize, at: DVec3, within: f64) -> usize {
    play.client(k)
        .laid
        .values()
        .filter(|l| is_bast(l) && (l.centre - at).length() < within)
        .count()
}

/// The nearest bast strip laid within 2 m of `at` (a peel lays its strips
/// offset from the branch, some a metre off): its laid id.
fn bast_near(play: &Play, k: usize, at: DVec3) -> Option<u64> {
    play.client(k)
        .laid
        .values()
        .filter(|l| is_bast(l))
        .min_by(|a, b| {
            (a.centre - at)
                .length()
                .total_cmp(&(b.centre - at).length())
        })
        .filter(|l| (l.centre - at).length() < 2.0)
        .map(|l| l.id)
}

/// Aim at the `rank`-th heaviest flake solid near `centre` (under half
/// a kilo; the core is kilos): the ray as a player casts it, the solid
/// itself as the fallback aim (a thin flake can slip the ray).
fn flake_aim(play: &Play, k: usize, centre: DVec3, rank: usize) -> Option<crate::client::Aimed> {
    let client = play.client(k);
    let poses = client.poses();
    // Held things are no flakes: a peeled branch in hand is a solid of
    // flake-like mass and would otherwise be aimed at as its own head.
    let held: Vec<EntityId> = (0..play.players())
        .filter_map(|j| {
            let avatar = play.client(j).welcome.as_ref()?.avatar;
            play.server.world.carried(avatar)
        })
        .collect();
    let mut flakes: Vec<(f64, EntityId, DVec3)> = (client.kinds.iter())
        .filter_map(|(id, kind)| {
            let Kind::Solid(sol) = kind else { return None };
            if held.contains(id) {
                return None;
            }
            let pos = poses.get(id)?.position;
            (sol.matter.mass < 0.5 && (pos - centre).length() < 2.5).then_some((
                sol.matter.mass,
                *id,
                pos,
            ))
        })
        .collect();
    flakes.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (_, id, pos) = flakes.get(rank)?;
    super::work::aim(play, k, *id).or_else(|| {
        Some(crate::client::Aimed {
            body: Some(*id),
            point: *pos,
            distance: 0.0,
            seen: client.drawn_at(),
        })
    })
}

/// *toolmaking*'s acts this tick.
pub fn toolmaking(tick: u32, play: &Play) -> Vec<Act> {
    (0..play.players())
        .map(|k| {
            let w = &play.server.world;
            let (centre, stand, out) = station(w, k);
            // Pairs share a station: the even player holds the core fast
            // (on the flat spot beside the stand, where a standing player
            // does not creep), the odd strikes it from behind him.
            let holder = k % 2 == 0;
            let up0 = centre.normalize();
            let side0 = out.cross(up0).normalize();
            let stand = stand + side0 * 0.9 - if holder { DVec3::ZERO } else { out * 0.9 };
            let me = play.avatar(k);
            // The ground underfoot: laid bast lies there, ~1 m below the
            // avatar's centre, outside a search about the centre itself.
            let ground_me = me - me.normalize() * 0.9;
            let mut act = Act::walk(towards(me, stand, 0.1));
            if apart(me, stand) > 0.5 {
                return act;
            }
            let index = u32::try_from(k).unwrap_or(0);
            let t = tick.saturating_sub(7 * index);
            let stone = |l: &creeer_net::message::Laid| l.word == "stone";
            let command = match t {
                TAKE => {
                    // The holder takes the heavier stone (the core, to
                    // hold fast); the striker the lighter (the hammer).
                    let laid = play
                        .client(k)
                        .laid
                        .values()
                        .filter(|l| (l.centre - centre).length() < 0.8 && stone(l));
                    let pick = if holder {
                        laid.max_by(|a, b| a.mass.total_cmp(&b.mass))
                    } else {
                        laid.min_by(|a, b| a.mass.total_cmp(&b.mass))
                    };
                    pick.map(|s| Command::Pick {
                        loose: s.id,
                        pocket: false,
                    })
                }
                _ if KNAP.contains(&t) => {
                    // The striker strikes the core in the holder's hands.
                    if holder {
                        None
                    } else {
                        let client = play.client(k);
                        let holder_id = play
                            .client(k - 1)
                            .welcome
                            .as_ref()
                            .map(|welcome| welcome.avatar);
                        let held = holder_id.and_then(|id| w.carried(id));
                        held.and_then(|id| super::work::aim(play, k, id))
                            .map(|a| client.strike_command(a))
                    }
                }
                PUT_DOWN => Some(Command::Drop),
                TAKE_BRANCH => {
                    near(play, k, centre, |l| l.word == "stick").map(|id| Command::Pick {
                        loose: id,
                        pocket: false,
                    })
                }
                _ if t >= STRIP
                    && (t - STRIP).is_multiple_of(50)
                    && strips_near(play, k, ground_me, 2.0) < 10 =>
                {
                    // Graze-peel the branch in hand: strike its side where
                    // the swing's way runs along the bark (the player's aim).
                    // The held branch sways between aim and blow, so this is
                    // re-aimed every 50 ticks until bast lies there: strips
                    // lay at the law's bark thickness (ADR-00XX), so one
                    // peel winds less and the players peel more of the branch.
                    let client = play.client(k);
                    let avatar = client.welcome.as_ref().map(|w| w.avatar);
                    let held = avatar.and_then(|id| w.carried(id));
                    held.and_then(|hid| {
                        let poses = client.poses();
                        let pose = poses.get(&hid)?;
                        let c = pose.position;
                        let up = c.normalize();
                        // Long axis: rod local x; promoted solid's stem local z.
                        let local = if matches!(client.kinds.get(&hid), Some(Kind::Solid(_))) {
                            DVec3::Z
                        } else {
                            DVec3::X
                        };
                        let axis = (pose.orientation * local).normalize();
                        let shoulders = creeer_sim::reach::shoulders(me, up);
                        let r0 = (c - shoulders).normalize();
                        let side = r0.cross(up).normalize();
                        let mut way = side.cross(r0);
                        if way.dot(up) > 0.0 {
                            way = -way;
                        }
                        // Surface point square to the way (see graze_target), turned
                        // per attempt for sway; stations walk along the branch.
                        #[allow(clippy::cast_precision_loss)]
                        let attempt = (t - STRIP) / 50;
                        let turn = attempt as f64 * std::f64::consts::FRAC_PI_6;
                        let normal = (DQuat::from_axis_angle(axis, turn)
                            * way.cross(axis).normalize())
                        .normalize();
                        let station =
                            [-0.15, -0.05, 0.05, 0.15][usize::try_from(attempt % 4).unwrap_or(0)];
                        let aimed = crate::client::Aimed {
                            body: Some(hid),
                            point: c + normal * 0.015 + axis * station,
                            distance: 0.0,
                            seen: client.drawn_at(),
                        };
                        Some(client.strike_command(aimed))
                    })
                }
                _ if (PICK_BAST..PICK_BAST + 300).contains(&t)
                    && (t - PICK_BAST).is_multiple_of(10)
                    && play
                        .client(k)
                        .inventory
                        .pockets
                        .iter()
                        .flat_map(|p| p.items.iter())
                        .filter(|i| i.word == "strip")
                        .count()
                        < 4 =>
                {
                    // Pick the peeled bast up into a pocket, strip by strip,
                    // until four lie there (two turns wound from two).
                    bast_near(play, k, ground_me).map(|id| Command::Pick {
                        loose: id,
                        pocket: true,
                    })
                }
                // Each binds his own flake by fastening it with a lashing:
                // the holder the largest, the striker the next.
                BIND => flake_aim(play, k, centre, usize::from(!holder)).map(|a| Command::Fasten {
                    target: Target {
                        body: a.body,
                        at: a.point,
                        seen: a.seen,
                    },
                    fastener: "bast_lashing".into(),
                }),
                _ if t >= DIG_FROM && (t - DIG_FROM).is_multiple_of(EVERY) => {
                    let client = play.client(k);
                    let up = me.normalize();
                    let ground = w.ground_under(me + out * 0.4);
                    client
                        .aim(ground + up, -up, 2.0)
                        .filter(|a| a.body.is_none())
                        .map(|a| client.strike_command(a))
                }
                _ => None,
            };
            act.commands.extend(command);
            act
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::play::scenes::{scene, terrain};

    /// The whole scene: every player makes an axe and digs with it.
    #[test]
    fn every_player_makes_a_tool_and_digs_with_it() {
        let s = scene("toolmaking").expect("the scene");
        let mut play = Play::new((s.build)(terrain()), s.name, s.players, &terrain());
        let (mut blows, mut made, mut knapping) = (0, 0, 0);
        for t in 0..s.ticks.0 {
            let acts = (s.script)(t, &play);
            let cost = play.tick(&acts);
            // While they knap, before the hammerstones are put down.
            if t < PUT_DOWN {
                knapping = knapping.max(cost.client_work);
            }
            blows += play.server.world.take_blows().len();
            if t == DIG_FROM + 30 {
                made = (0..4)
                    .filter(|&k| {
                        (play.client(k).inventory.hands.as_ref()).is_some_and(|h| h.word == "tool")
                    })
                    .count();
            }
        }
        let refused: Vec<_> = (0..4).map(|k| play.client(k).refused.clone()).collect();
        println!("{made} tools made, {blows} blows; refused {refused:?}");
        assert_eq!(made, 4, "every player made a tool");
        assert!(blows >= 4 * 3 + 4 * 3, "knapped and dug: {blows} blows");
        // A client's prediction while knapping (2026-10-28, the user's "30 ms frames"): 120 Newton
        // iterations in a tick while the struck cores rocked as bodies through their swings, 6 now
        // they are bodies from their blows on (ADR-0030, amended). A tenth above.
        assert!(
            knapping <= 7,
            "a client's prediction took {knapping} knapping"
        );
    }
}

#[cfg(test)]
mod probe {
    #[test]
    #[ignore = "slow: prints the slow ticks and their phases"]
    fn slow_ticks() {
        let s = crate::play::scenes::scene("toolmaking").unwrap();
        crate::play::scenes::run_with(s, s.ticks.0, |t, c| {
            if c.ms > 3.0 {
                let phases: Vec<String> = (creeer_physics::profile::NAMES.iter())
                    .zip(c.phases)
                    .filter(|(_, ns)| *ns > 300_000)
                    .map(|((_, n), ns)| {
                        format!(
                            "{n} {:.1}",
                            1e-6 * f64::from(u32::try_from(ns).unwrap_or(u32::MAX))
                        )
                    })
                    .collect();
                println!("tick {t}: {:.1} ms, work {}; {phases:?}", c.ms, c.work);
            }
        });
    }
}
