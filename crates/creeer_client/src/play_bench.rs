//! `creeer_client --play-bench <knap|fell|bridge|aim|cog|heat> [--seconds <s>] [--each-second] [--gate]`
//! (2026-10-28): a singleplayer game as the window plays it, headless, its frames timed phase
//! by phase. The server is hosted on its own thread in real time (`host.rs`); each frame does
//! what `app/planet.rs` does while walking (the session's ticks and its prediction, the player's
//! acts and the hands' placing, the terrain, trees and loose things about the camera, the
//! snapshot drawn, the scene built, the crosshair's aim, the frame rendered at 1600 × 900
//! off-screen), paced at 60 a second. A script plays the player (`play_scripts.rs`):
//!
//! - `knap`: *toolmaking*'s world; to the first station, the lighter stone taken up, the core
//!   struck every 2.2 s, as the user knapped (2026-10-28: "30 ms frames");
//! - `fell`: *lumberjack*'s world; the steel axe, the nearest notched tree cut until it goes
//!   over, then its branches struck off where it lies ("slow frames", "the tree flashes");
//! - `bridge` (G2.11 A5, ADR-0043): the bridge site with its footbridge built and nailed
//!   (`creeer_server::client::bridge_bench`), in first person: among the spare timber, a handrail
//!   post taken, carried before the eyes to the bridge's near end, held there, put down.
//! - `cog` (G3.1 phase 2): the cog bench staged (`creeer_server::play::cog`: nailed bench,
//!   gear blank against the hook, holdfast jammed past it), the player standing at its front
//!   looking at the clamped blank, ready for hand work;
//! - `heat` (G3.2 step 8): the rig-composed fire scene bypassing the hosted world
//!   (no player build/pump in play; `creeer_server::world::heat_scene`); `--seconds`
//!   does not apply, `--gate` fails outside the research bands and tick gates;
//! - `aim` (2026-12-11): *lumberjack*'s feller in first person with the steel axe held, the
//!   crosshair's target computed every frame, the real aimed-hold update
//!   (`holding.update_with_draft`) each frame and the solids (the notched stem, then its parts)
//!   drawn through `SolidView` — the path the user plays with a tool in hand, whose per-frame
//!   aim/poses/solid costs the other variants never switch on.
//!
//! It prints the frames over budget with their phases, each phase's p50 and worst, the hosted
//! server's ticks, and the frames a down part is drawn by none (a flash). `--gate` fails on
//! a flash, or a frame whose own work (all but the render) passes [`OWN_GATE`]: on the
//! development machine, otherwise idle (the render and the server share its cores).

use crate::DemoMeshes;
use crate::physics_view;
use crate::planet_view::{PlanetView, place};
use creeer_math::glam::DVec3;
use creeer_net::entity::Kind;

use creeer_render::{DebugLines, Frame, Lighting, Renderer, Scene};
use creeer_server::client::Status;

use std::time::{Duration, Instant};

/// The phases of a frame, as timed: the player's acts (the script's aims, the hands' placing),
/// the session (snapshots taken in, the prediction set back and replayed, the inputs predicted),
/// the world streamed about the camera, the snapshot drawn, the scene built (the people
/// animated), the crosshair's aim and the render.
const PHASES: [&str; 7] = [
    "acts", "session", "terrain", "snapshot", "scene", "aim", "render",
];
/// The frame budget at 60 Hz (ms).
const BUDGET: f64 = 16.7;
/// What a frame's own work (all but the render) may take at worst under `--gate` (ms): the
/// budget less the render's 8.6 ms p50 at 1600 × 900 on the development machine, less a margin.
const OWN_GATE: f64 = 6.0;
/// The seconds after joining the gate leaves out: the world about the camera streaming in (its
/// terrain's chunks, its trees' and loose things' cells), as `--planet-bench` leaves out its
/// first frame.
const WARMING: f64 = 3.0;

/// Runs the bench.
///
/// # Errors
/// If the planet or the renderer cannot be made, or the scene is unknown.
pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let at = (args.iter().position(|a| a == "--play-bench")).expect("called with --play-bench");
    let what = args.get(at + 1).map_or("knap", String::as_str).to_owned();
    let seconds: f64 = (args.iter().position(|a| a == "--seconds"))
        .and_then(|i| args.get(i + 1)?.parse().ok())
        .unwrap_or(match what.as_str() {
            "fell" => 45.0,
            "aim" => 30.0,
            "bridge" => 40.0,
            "cog" => 20.0,
            _ => 16.0,
        });
    if what == "heat" {
        let gate = args.iter().any(|a| a == "--gate");
        return crate::play_scripts::heat_bench(gate);
    }
    let data = crate::content::data();
    let terrain = creeer_server::world::load_terrain(&data, crate::planet_net::PLANET)?;
    let mut cog_site = None;
    let (world, mut builder) = match what.as_str() {
        "bridge" => {
            let (world, site) = creeer_server::client::bridge_bench::site(terrain);
            (
                world,
                Some(creeer_server::client::bridge_bench::Builder::new(site)),
            )
        }
        "cog" => {
            let (world, site) = creeer_server::play::cog::cog_world(terrain);
            cog_site = Some(site);
            (world, None)
        }
        "knap" | "fell" | "aim" => {
            let name = if what == "knap" {
                "toolmaking"
            } else {
                "lumberjack"
            };
            let scene = creeer_server::play::scenes::scene(name).ok_or("no such scene")?;
            let mut world = (scene.build)(terrain);
            // The user's game is survival; the feller takes the creative steel axe.
            world.creative = what != "knap";
            (world, None)
        }
        other => {
            return Err(
                format!("no play bench `{other}` (knap, fell, bridge, aim, cog, heat)").into(),
            );
        }
    };
    let mut view = PlanetView::hosting(world)?;
    view.walking = true;
    let mut renderer = pollster::block_on(Renderer::new_headless((1600, 900)))?;
    let meshes = DemoMeshes::register_for(&mut renderer);
    let mut people = crate::people::People::register(&mut renderer)?;
    let sky = view.sky();
    let mut lighting = Lighting::default();
    let mut camera = view.orbit_camera();
    let mut player = crate::play_scripts::Player::default();
    player.bench = cog_site.as_ref().map(|s| (s.ground, s.east, s.north));
    let mut times: Vec<[f64; 7]> = Vec::new();
    let mut gpu = crate::gpu_passes::GpuPasses::default();
    let mut drawn: Vec<(f64, usize)> = Vec::new();
    let (mut ticks, mut ticked, mut own) = (Vec::new(), 0, 0.0f64);
    let every = args.iter().any(|a| a == "--each-second");
    let frame = Duration::from_secs_f64(1.0 / 60.0);
    let (mut next, mut last, mut joined) = (Instant::now(), Instant::now(), None);
    let start = Instant::now();
    while start.elapsed().as_secs_f64() < seconds + 20.0 {
        if let Some(rest) = next.checked_duration_since(Instant::now()) {
            std::thread::sleep(rest);
        }
        next += frame;
        let dt = last.elapsed().as_secs_f64();
        last = Instant::now();
        let mut ms = [0.0; 7];
        let mut lap = Instant::now();
        let mut mark = |k: usize, lap: &mut Instant| {
            ms[k] = lap.elapsed().as_secs_f64() * 1e3;
            *lap = Instant::now();
        };
        let me = view.session.connection.avatar().map(|a| a.position);
        let ready = view.session.connection.status() == &Status::Joined && me.is_some();
        let since = ready.then(|| *joined.get_or_insert_with(Instant::now));
        // Where the player looks: a point (third person behind), or its view (first person).
        let mut first_person = None;
        let (walk, look) = match (since, me) {
            (Some(s), Some(me)) => {
                player.t = s.elapsed().as_secs_f64();
                match (&mut builder, what.as_str()) {
                    (Some(b), _) => {
                        let (walk, turn) = b.act(&mut view.session.connection);
                        first_person = Some(turn);
                        (walk, me)
                    }
                    (None, "fell") => crate::play_scripts::fell(&mut view, &mut player, me),
                    (None, "aim") => {
                        // The feller's walk and blows, but at his eyes looking at the cut
                        // (first person, as played with a tool in hand).
                        let (walk, look) = crate::play_scripts::fell(&mut view, &mut player, me);
                        let up = me.normalize();
                        let eye = creeer_sim::reach::eye(me, up);
                        let ahead = look - eye;
                        if ahead.length_squared() > 1e-9 {
                            first_person = Some(creeer_server::client::bridge_bench::looking(
                                ahead.normalize(),
                                up,
                            ));
                        }
                        (walk, look)
                    }
                    (None, "cog") => crate::play_scripts::cog(&mut view, &mut player, me),
                    (None, _) => crate::play_scripts::knap(&mut view, &mut player, me),
                }
            }
            _ => (DVec3::ZERO, DVec3::ZERO),
        };
        mark(0, &mut lap);
        view.session.update(dt, (walk, false, DVec3::ZERO));
        mark(1, &mut lap);
        if let Some(me) = view.session.connection.avatar().map(|a| a.position) {
            let up = me.normalize();
            camera = match first_person {
                // At the eyes, as the game is played since G2.10.
                Some(turn) => place(creeer_sim::reach::eye(me, up), turn * DVec3::NEG_Z),
                None => {
                    let eye = me + up * 1.7;
                    let to = (look - eye).normalize_or(up.any_orthonormal_vector());
                    place(eye - to * 2.5 + up * 0.5, to)
                }
            };
        }
        if what == "aim" {
            // The aimed-hold update as the app runs it every frame (`app/planet.rs`),
            // here with this frame's camera (the app's is last frame's follow camera).
            view.holding
                .update_with_draft(&camera, &mut view.session.connection, None);
        }
        view.update_terrain(&mut renderer, camera.position);
        mark(2, &mut lap);
        let snapshot = view.snapshot();
        mark(3, &mut lap);
        let mut scene = Scene::default();
        physics_view::draw(
            &mut scene,
            &meshes,
            DVec3::ZERO,
            (&snapshot, &snapshot, 1.0),
            crate::demo::Overlay::Off,
        );
        let ground =
            crate::people_ground::PlanetGround::new(&view.terrain, &view.session.connection);
        people.draw(&snapshot.people, dt, &ground, &mut scene);
        if what == "aim" {
            // The solids as the app draws them (`SolidView::draw_planet`): the notched
            // stem's meshes rebuilt per blow, the down parts' solids emitted per frame.
            crate::solid_view::SolidView::draw_planet(&mut view, &mut renderer.meshes, &mut scene);
        }
        mark(4, &mut lap);
        let _ = crate::planet_aim::target(&view, &camera);
        mark(5, &mut lap);
        if times.is_empty() {
            lighting = sky.lighting(camera.position, view.sun_direction(), &Lighting::default());
        }
        renderer.render_offscreen(Frame {
            camera: &camera,
            scene: &scene,
            terrain: &view.draw,
            terrain_frames: &[],
            lighting: &lighting,
            lines: &DebugLines::default(),
            sky: Some(&sky),
            heatmap: None,
            overlay: None,
            clear_color: crate::BACKGROUND,
        });
        mark(6, &mut lap);
        gpu.push(renderer.gpu_times());
        // The hosted server's ticks since the last frame (on its own thread).
        let (stats, tick) =
            (view.session.tick_times()).unwrap_or_else(|| (creeer_core::TimingStats::new(1), 0));
        let new = usize::try_from(tick.saturating_sub(ticked)).unwrap_or(0);
        ticked = tick;
        let fresh: Vec<f64> = stats
            .samples_ms()
            .skip(stats.len().saturating_sub(new))
            .collect();
        let server = fresh.iter().copied().fold(0.0, f64::max);
        if let Some(s) = since {
            if s.elapsed().as_secs_f64() > seconds {
                break;
            }
            let t = s.elapsed().as_secs_f64();
            let total: f64 = ms.iter().sum();
            if total > BUDGET || server > BUDGET {
                let parts: Vec<String> = (PHASES.iter().zip(ms))
                    .map(|(n, m)| format!("{n} {m:.1}"))
                    .collect();
                let noted = view.session.connection.noted.as_ref().map(|n| n.0.clone());
                println!(
                    "{t:6.2} s: {total:5.1} ms ({}); server's worst tick since {server:.1} ms; {noted:?}",
                    parts.join(", ")
                );
            }
            times.push(ms);
            if t > WARMING {
                own = own.max(ms[..6].iter().sum());
            }
            ticks.extend(fresh);
            drawn.push((t, felled_rods(&view)));
            // A line a second (`--each-second`): each phase's worst in it.
            if every && times.len().is_multiple_of(60) {
                let last = &times[times.len() - 60..];
                let worst: Vec<String> = (PHASES.iter().enumerate())
                    .map(|(k, n)| {
                        format!("{n} {:.1}", last.iter().map(|m| m[k]).fold(0.0, f64::max))
                    })
                    .collect();
                let server = ticks.iter().rev().take(60).copied().fold(0.0, f64::max);
                println!(
                    "{t:6.2} s, worst of the second: {}; server {server:.1}",
                    worst.join(", ")
                );
            }
        }
    }
    let flashes = report(&times, &drawn);
    println!("{}", gpu.report());
    println!("a frame's own work after the first {WARMING} s: worst {own:.2} ms");
    let c = &view.session.connection;
    // Flakes laid, and flakes as solids (a chip's flake is a solid now;
    // at this station a flake is grams where a core is kilos).
    let flakes = c.laid.values().filter(|l| l.word == "flake").count()
        + c.kinds
            .values()
            .filter(|kind| {
                matches!(kind, creeer_net::entity::Kind::Solid(sol) if sol.matter.mass < 0.5)
            })
            .count();
    let down = c.trees.values().filter(|t| t.down).count();
    let solids = c
        .kinds
        .values()
        .filter(|k| matches!(k, Kind::Solid(_)))
        .count();
    println!(
        "flakes lying {flakes}, trees down {down}, solids in view {solids}; \
         aim shapes built {}, pose samples {}; the builder {:?}; last note {:?}",
        c.aim_shapes_built(),
        c.pose_samples(),
        builder.as_ref().map(|b| b.doing),
        c.noted.as_ref().map(|n| &n.0)
    );
    let p = c.corrections();
    println!(
        "the prediction: set back {}, rewound {} ({} inputs replayed); {} Newton iterations",
        p.count, p.rewinds, p.replayed, p.work
    );
    let pct = |q: f64| percentile(ticks.clone(), q);
    println!(
        "server    p50 {:6.2} p99 {:6.2} worst {:6.2} ms ({} ticks, on its own thread)",
        pct(50.0),
        pct(99.0),
        pct(100.0),
        ticks.len()
    );
    // `--gate`: no flash, and every frame's own work within what the render leaves of 60 Hz.
    if args.iter().any(|a| a == "--gate") {
        if flashes > 0 {
            return Err(format!("{flashes} down parts drawn by none for a frame or more").into());
        }
        if own > OWN_GATE {
            return Err(format!("a frame's own work {own:.2} ms, over its gate {OWN_GATE}").into());
        }
    }
    Ok(())
}

/// The value at percentile `q` (0–100) of `v`.
fn percentile(mut v: Vec<f64>, q: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let i = ((q / 100.0) * (v.len().max(1) - 1) as f64).round() as usize;
    v.get(i).copied().unwrap_or(0.0)
}

/// The solids of the down trees drawn this frame (their stems and branches are born
/// solids now, told as `Kind::Solid`).
fn felled_rods(view: &PlanetView) -> usize {
    let c = &view.session.connection;
    let poses = c.poses();
    (c.kinds.iter())
        .filter(|(id, k)| matches!(k, Kind::Solid(_)) && poses.contains_key(id))
        .count()
}

/// Prints the frames' phases and the flashes: how many.
fn report(times: &[[f64; 7]], drawn: &[(f64, usize)]) -> usize {
    let pct = percentile;
    for (k, name) in PHASES.iter().enumerate() {
        let v: Vec<f64> = times.iter().map(|t| t[k]).collect();
        println!(
            "{name:9} p50 {:6.2} p99 {:6.2} worst {:6.2} ms",
            pct(v.clone(), 50.0),
            pct(v.clone(), 99.0),
            pct(v, 100.0)
        );
    }
    let total: Vec<f64> = times.iter().map(|t| t.iter().sum()).collect();
    let over = total.iter().filter(|t| **t > BUDGET).count();
    println!(
        "frame     p50 {:6.2} p99 {:6.2} worst {:6.2} ms; {over} of {} frames over {BUDGET} ms",
        pct(total.clone(), 50.0),
        pct(total.clone(), 99.0),
        pct(total, 100.0),
        times.len()
    );
    // A down part drawn by none for a frame or more (fewer drawn, then as many again within
    // a fifth of a second: one replaced by its pieces): when, and for how many frames.
    let mut flashes = Vec::new();
    for i in 1..drawn.len() {
        if drawn[i].1 >= drawn[i - 1].1 {
            continue;
        }
        let back = (i..drawn.len().min(i + 12)).find(|&j| drawn[j].1 >= drawn[i - 1].1);
        if let Some(j) = back {
            flashes.push((drawn[i].0, j - i));
        }
    }
    println!("down parts drawn by none (s, frames): {flashes:.2?}");
    flashes.len()
}
