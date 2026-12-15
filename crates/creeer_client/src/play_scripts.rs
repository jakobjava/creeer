//! The players of `--play-bench` (`play_bench.rs`): what a knapper and a feller do, frame by
//! frame, from what their connection knows (as a player sees it).

use crate::planet_view::PlanetView;
use creeer_math::glam::DVec3;
use creeer_net::entity::Kind;
use creeer_net::message::Command;
use creeer_server::client::Aimed;

/// The fire play scene bench (`--play-bench heat`, G3.2 step 8): runs the
/// scripted scene headless at bench-tick speed (the burns are hour-scale;
/// a real-time frame bench cannot wait them out) and prints the outcome
/// bands, the tick distribution and the replay hash. `--gate` fails
/// outside the research bands (forge peak, melt-ready pool, clamp yield)
/// or the tick gates under the unified estimator (R2, fix round 1).
///
/// Honesty (R1): the scene is rig-composed — it steps the landed sim
/// rigs directly and bypasses the hosted world; no player build,
/// charge, stack or pump in play is exercised (the live formation/
/// routing hook is pending the lead engineer's decision).
///
/// # Errors
/// Under `--gate`, when an outcome band or tick gate is missed.
pub(crate) fn heat_bench(gate: bool) -> Result<(), Box<dyn std::error::Error>> {
    use creeer_server::world::heat_scene::{SCENE_TICK_WINDOW, tick_gates_pass};
    // First glow lookup builds the 2048-entry LUT on this bench path
    // (reported number, R8 — not a wall-clock assert).
    let lut_t0 = std::time::Instant::now();
    let _ = creeer_art::blackbody::glow_srgb(1000.0);
    let lut_ms = lut_t0.elapsed().as_secs_f64() * 1e3;
    let r = creeer_server::world::heat_scene::run();
    let worst = r.tick_ms.iter().copied().fold(0.0, f64::max);
    let p99 = creeer_server::world::heat_scene::percentile(&r.tick_ms, 99.0);
    let p50 = creeer_server::world::heat_scene::percentile(&r.tick_ms, 50.0);
    let scaled = r.char_per_200kg_airdry();
    println!(
        "heat scene: forge peak bed {:.0} C (band 1050-1350), final bed {:.0} C, \
         crucible charge {:.0} K, pool solid fraction min {:.3} (melt-ready < 1), \
         hand blast mean {:.0} L/min",
        r.forge.peak_bed_c,
        r.forge.final_bed_c,
        r.forge.final_charge_k,
        r.forge.min_fraction_solid,
        r.forge.mean_l_min,
    );
    println!(
        "clamp: char {:.3} kg = {:.1} kg per 200 kg air-dry (band 33-50; charge {:.1} kg dry), \
         virgin {:.3} kg, ash {:.3} kg, peak {:.0} C",
        r.clamp.char_kg,
        scaled,
        r.clamp.dry_kg,
        r.clamp.virgin_kg,
        r.clamp.ash_kg,
        r.clamp.peak_bed_c,
    );
    let gates_pass = tick_gates_pass(&r.tick_ms, SCENE_TICK_WINDOW);
    println!(
        "ticks ({} forge + {} clamp): p50 {p50:.3} ms, raw p99 {p99:.3} ms, raw worst {worst:.2} ms; \
         tick_gates_pass({SCENE_TICK_WINDOW}) = {gates_pass} (gates: worst <= 5 ms, p99 <= 2 ms in \
         a clean window); glow LUT first build {lut_ms:.1} ms; glow ramp colours: {}",
        r.forge_ticks,
        r.clamp_ticks,
        creeer_art::blackbody::ramp()
            .iter()
            .map(|(k, c)| format!("{k:.0}K {c}"))
            .collect::<Vec<_>>()
            .join(", "),
    );
    println!("outcome hash {:016x}", r.outcome_hash());
    if gate {
        if !(1050.0..=1350.0).contains(&r.forge.peak_bed_c) {
            return Err(
                format!("forge peak {:.0} C outside 1050-1350 C", r.forge.peak_bed_c).into(),
            );
        }
        if r.forge.min_fraction_solid >= 1.0 {
            return Err("crucible pool never went partly molten".into());
        }
        if !(33.0..=50.0).contains(&scaled) {
            return Err(format!("clamp char {scaled:.1} kg/200 kg outside 33-50").into());
        }
        if !gates_pass {
            return Err(format!(
                "tick gates fail under the unified estimator (raw p99 {p99:.2} ms worst {worst:.2} ms)"
            )
            .into());
        }
    }
    Ok(())
}

/// What the scripted player does next.
#[derive(Debug, Default)]
pub(crate) struct Player {
    /// Seconds since joined.
    pub(crate) t: f64,
    /// When it last struck (s), and whether it holds its stone (the knapper) or its axe.
    struck: f64,
    holding: bool,
    /// The tree it fells.
    tree: Option<u64>,
    /// The cog bench's ground and level ways (east, north), when staged.
    pub(crate) bench: Option<(DVec3, DVec3, DVec3)>,
}

/// A walk along the ground from `from` towards `to`, stopping `near` m from it (m/s).
fn towards(from: DVec3, to: DVec3, near: f64) -> DVec3 {
    let up = from.normalize();
    let d = (to - from).reject_from(up);
    if d.length() > near {
        d.normalize() * (d.length() - near).clamp(0.3, 1.2)
    } else {
        DVec3::ZERO
    }
}

/// The knapper's walk and acts this frame: where it looks.
pub(crate) fn knap(view: &mut PlanetView, p: &mut Player, me: DVec3) -> (DVec3, DVec3) {
    let c = &view.session.connection;
    // The station: the stones laid nearest the avatar's start, and where to stand before them.
    let mut stones: Vec<_> = (c.laid.values())
        .filter(|l| l.word == "stone" || l.word == "worked stone")
        .map(|l| (l.id, l.centre, l.mass))
        .collect();
    stones.sort_by(|a, b| (a.1 - me).length().total_cmp(&(b.1 - me).length()));
    // The core a blow left is a solid body now, not a laid stone: the
    // nearest solid to me is the station's centre then.
    let poses = c.poses();
    let solid = (c.kinds.iter())
        .filter_map(|(id, kind)| {
            let Kind::Solid(_) = kind else { return None };
            let pose = poses.get(id)?;
            Some((*id, pose.position))
        })
        .min_by(|a, b| (a.1 - me).length().total_cmp(&(b.1 - me).length()));
    let centre = match (stones.first(), solid) {
        (Some(s), _) => s.1,
        (None, Some((_, pos))) => pos,
        (None, None) => return (DVec3::ZERO, me),
    };
    let near: Vec<_> = (stones.iter())
        .filter(|s| (s.1 - centre).length() < 0.8)
        .copied()
        .collect();
    let up = centre.normalize();
    let stand = centre - (centre - me).reject_from(up).normalize_or_zero() * 0.7;
    // A blow knocks a loose core about: walk back to it whenever far.
    let walk = towards(me, stand, 0.15);
    if p.t > 2.5 && !p.holding {
        if let Some(h) = near.iter().min_by(|a, b| a.2.total_cmp(&b.2)) {
            let pick = Command::Pick {
                loose: h.0,
                pocket: false,
            };
            view.session.command(pick);
        }
        p.holding = true;
        p.struck = p.t;
    } else if p.holding && p.t - p.struck > 2.2 && p.t < 14.0 {
        if let Some(core) = near.iter().max_by(|a, b| a.2.total_cmp(&b.2)) {
            view.session.connection.strike_loose(core.0, None);
        } else if let Some((id, pos)) = solid {
            // Strike the solid core as seen, blow after blow.
            let up = pos.normalize();
            if let Some(aimed) = c
                .aim(pos + up * 1.5, -up, 3.0)
                .filter(|a| a.body == Some(id))
            {
                view.session.connection.strike(aimed);
            }
        }
        p.struck = p.t;
    }
    (walk, centre)
}

/// The bench player's walk and look this frame: to the bench's front
/// (south) side, facing the clamped blank on its top.
pub(crate) fn cog(view: &mut PlanetView, p: &mut Player, me: DVec3) -> (DVec3, DVec3) {
    let _ = view;
    let up = me.normalize();
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    let (ground, east, north) = p.bench.unwrap_or((me - up * 0.9, east, north));
    let stand = ground - north * 0.85 + up * (me - ground).dot(up);
    let look = ground - north * 0.08 + up * 0.94;
    let _ = east;
    (towards(me, stand, 0.12), look)
}

/// What the feller does this frame.
enum Blow {
    None,
    Tree(u64, Aimed, DVec3),
    Part(Aimed),
}

/// The feller's walk and acts this frame: where it looks.
pub(crate) fn fell(view: &mut PlanetView, p: &mut Player, me: DVec3) -> (DVec3, DVec3) {
    // The steel axe, once (commands are rate-limited: one a frame crowded out the blows).
    if !p.holding {
        view.session.command(Command::HandTool { tool: 2 });
        p.holding = true;
    }
    let (walk, look, blow) = felling(view, p, me);
    if !matches!(blow, Blow::None) && walk == DVec3::ZERO && p.t - p.struck > 2.1 {
        match blow {
            Blow::Tree(id, aimed, look) => view.session.connection.strike_tree(id, aimed, look),
            Blow::Part(aimed) => view.session.connection.strike(aimed),
            Blow::None => {}
        }
        p.struck = p.t;
    }
    (walk, look)
}

fn felling(view: &PlanetView, p: &mut Player, me: DVec3) -> (DVec3, DVec3, Blow) {
    let (Some(trees), c) = (&view.trees, &view.session.connection) else {
        return (DVec3::ZERO, me, Blow::None);
    };
    if p.tree.is_none() {
        let notched = (c.trees.values()).filter(|t| !t.down).filter_map(|t| {
            let (s, _) = trees.standing(t.id)?;
            Some((t.id, (s.base - me).length()))
        });
        p.tree = notched.min_by(|a, b| a.1.total_cmp(&b.1)).map(|t| t.0);
    }
    let Some((standing, forest)) = p.tree.and_then(|id| trees.standing(id)) else {
        return (DVec3::ZERO, me, Blow::None);
    };
    let down = c.trees.get(&standing.id).is_some_and(|t| t.down);
    if !down {
        let grown = forest.grow(&standing);
        let r = grown.radius(0.7);
        let stand = standing.base + standing.turn * (DVec3::NEG_X * (r + 0.6));
        // Aim as a player does: at the bowed surface point facing her, along her look.
        let species = &forest.species[usize::from(standing.species)];
        let leaned = creeer_sim::trees::spine::leaned_stem_turn(
            standing.turn,
            standing.seed,
            species.form.trunk_curve,
        );
        let on_axis = grown.centreline_at(0.7);
        let local_me = leaned.conjugate() * (me - standing.base);
        let from = (local_me - on_axis)
            .reject_from(DVec3::Z)
            .normalize_or(DVec3::X);
        let at = standing.base + leaned * (on_axis + from * grown.surface_radius(0.7));
        let aimed = Aimed {
            body: None,
            point: at,
            distance: (at - me).length(),
            seen: c.drawn_at(),
        };
        let look = (at - me).normalize_or(DVec3::X);
        return (
            towards(me, stand, 0.15),
            at,
            Blow::Tree(standing.id, aimed, look),
        );
    }
    // On the fallen crown: the nearest solid in view (stem or branch — both are real
    // geometry now), aimed by the one raycaster with no fabricated fallback.
    let poses = c.poses();
    let nearest = (c.kinds.iter())
        .filter_map(|(id, kind)| {
            let Kind::Solid(_) = kind else {
                return None;
            };
            poses.get(id).map(|p| (*id, p.position))
        })
        .min_by(|a, b| (a.1 - me).length().total_cmp(&(b.1 - me).length()));
    let Some((id, at)) = nearest else {
        return (DVec3::ZERO, me, Blow::None);
    };
    let up = at.normalize();
    match c
        .aim(at + up * 2.0, -up, 3.0)
        .filter(|a| a.body == Some(id))
    {
        Some(aimed) => (towards(me, at, 1.0), at, Blow::Part(aimed)),
        None => (towards(me, at, 1.0), at, Blow::None),
    }
}
