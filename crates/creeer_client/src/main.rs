//! Game client: window, input, rendering, UI.
//!
//! Tech sandbox: a free-fly camera over an orbiting test system (running on its own
//! simulation thread) and an optional factory of 10,000 instanced parts. The overlay shows
//! frame and tick timings and has switches to prove requirements live:
//! - render/simulation decoupling (add artificial tick time; the frame rate stays smooth),
//! - camera-relative precision (move the scene 500 km from the origin; nothing jitters),
//! - the F1 instancing budget (10,000 parts at 60 FPS).
//!
//! The planet sandbox is a survival game (G1.6b: the clothes worn and nothing else); started
//! with `--creative`, it has the sandbox's tools, the jetpack and the creative kit.
//!
//! `creeer_client --screenshot <file.png> [--view <name>] [--far] [--no-factory] [--sun <deg>]
//! [--time <s>] [--overlay <off|temperature|stress|utilisation>] [--physics <bridge|crash|stacking|rock>
//! [--physics-time <s>]]` renders
//! one frame headless (no window) and saves it, for reviewing rendering changes.
//! `creeer_client --bench <frames> [--view <name>] [--no-factory] [--players <glb> <n>]` renders frames headless
//! and reports frame-time percentiles (CPU scene build + GPU, no vsync).
//! `creeer_client --style-board <file.png>` and `creeer_client --shimmer [--frames <n>]` judge
//! the look (G1.3): the crate at its ages, and how much of the image flickers in slow motion.
//! `creeer_client --icon <model> [--out <dir>]` renders an item's icons (G1.3h).
//! `creeer_client --sound <dir>` and `--sound-play <dir>` render sound to WAV files without a
//! sound device (ADR-0037, `sound_render.rs`).
//!
//! The F3 planet sandbox (button in the Sandbox window) streams the reference planet around the
//! camera, with physics, day and night, digging and filling. Headless:
//! `creeer_client --planet <orbit|high|low|coast|surface|avatar|tunnel|night> <file.png> [--sun <deg>]`, and
//! `creeer_client --planet-bench [seconds]` flies from orbit to the ground (frame times), and
//! `creeer_client --play-bench <knap|fell> [--gate]` plays a scripted singleplayer game, its
//! frames timed phase by phase (`play_bench.rs`).
//!
//! The F4 solar-system sandbox (button in the Sandbox window): a generated solar system with
//! n-body orbits, ships in orbit, time warp, pushing bodies, and the map (M). Headless:
//! `creeer_client --system <home|orbit|moon|map|system|lagrange|transfer> <file.png>` and
//! `creeer_client --system-bench` (frame times in orbit, on the map, at warp).
//!
//! The planet sandbox is a client of a server (F5): of one it hosts itself, or with
//! `creeer_client --connect <address:port> [--name <player>]` of a dedicated server
//! (`creeer_server`), joined at once, walking.
//!
//! `creeer_client --bridge` starts at the bridge site (G2.11, ADR-0039; `bridge_site.rs`): a
//! creative game beside a gully, the timber for a footbridge and its loads a few steps away.
//!
//! `creeer_client --cog` starts at the cog bench (G3.1 phase 2 step 3; `cog_site.rs`): a
//! creative game whose world is the staged bench `creeer_server::play::cog` makes ready, the
//! player at its front looking at the clamped blank.
//!
//! `creeer_client --forge-preview` starts at the raw-matter G3.3 forge clearing
//! (`forge_site.rs`): stone/clay hearth pieces, charcoal, ore, crucible, moulds, bellows raw
//! parts, steel striker, chert cobble and dry tinder — zero magic boxes.
//!
//! `creeer_client --sawmill-preview` starts at the G3.3 mechanical sawmill & drivetrain clearing
//! (`sawmill_site.rs`): anchored timber frame, shafts, meshed gears, belt drive, crank, steel
//! circular saw, spruce stock, granite block, and hand framing tools.
//!
//! `creeer_client --from-nothing` starts the game itself (`nothing_site.rs`): in the woods with
//! clothes on and nothing else, survival, nothing staged; `--first-axe` there, the axe made.
//!
//! `creeer_client --board` starts before a bench with one board on it, `--drawing` before one
//! with a blank to cut a drawn part from (`board_site.rs`).
//!
//! `creeer_client --woodworking-preview` starts at the same bench as `--cog`, with hand tools
//! and raw spruce lying beside it (`woodworking_site.rs`).

mod action_wheel;
mod animate;
mod app;
mod bench_camera;
mod bindings;
mod bindings_keys;
mod board_site;
mod bridge_site;
mod build_play;
mod build_play_deck;
mod build_play_hands;
mod build_play_saw;
mod build_play_scripts;
mod build_play_shot;
mod build_play_site;
mod build_play_strike;
mod circuit_bench;
mod cog_site;
mod content;
mod control_panel;
mod control_rigs;
mod crossings;
mod demo;
mod draft_site;
mod draft_slots;
mod draft_snap;
mod draft_snap_geom;
mod draft_stake;
mod draft_ui;
mod drive_bench;
mod fastening;
mod fly_camera;
mod forge_site;
mod golden;
mod gpu_passes;
mod ground_cover;
mod ground_look;
mod headless;
mod heap_view;
mod held_load;
mod holding;
mod hud;
mod hud_crosshair;
mod hud_feedback;
mod hud_hands;
mod hud_seen;
mod hud_shot;
mod hulls;
mod icon_image;
mod icons;
mod inventory_ui;
mod kit_ui;
mod lab;
mod lab_ellingham;
mod lab_plots;
mod lab_runs;
#[cfg(test)]
mod lab_tests;
mod loose_view;
mod measure;
mod mech_aim;
mod mech_meshes;
mod mech_panel;
mod mech_preview;
mod mech_ui;
mod mech_view;
mod mech_view_parts;
mod member_runs;
mod menu;
mod menu_controls;
mod models;
mod nothing_site;
mod part_crate;
mod part_fit;
mod part_meshes;
mod part_view;
mod people;
mod people_ground;
mod people_held;
mod physics_bench;
mod physics_drive;
mod physics_fluids;
mod physics_heat;
#[cfg(test)]
mod physics_profile;
mod physics_rocks;
mod physics_sandbox;
mod physics_scenes;
#[cfg(test)]
mod physics_states;
mod physics_view;
#[cfg(test)]
mod physics_view_tests;
mod planet_aim;
mod planet_camera;
mod planet_eyes;
mod planet_net;
mod planet_shot;
mod planet_shot_bridge;
mod planet_shot_build;
mod planet_shot_things;
mod planet_shot_walk;
mod planet_ui;
mod planet_view;
mod play_bench;
#[cfg(test)]
mod play_bench_tests;
mod play_scripts;
mod players_bench;
mod powerhouse_panel;
mod profiler_ui;
#[cfg(test)]
mod profiler_ui_tests;
mod prompts;
mod sandbox;
mod sawmill_site;
mod settings;
mod shaving_fx;
mod shimmer;
mod sleep_ui;
#[cfg(test)]
mod sleep_ui_tests;
mod solid_end_grain;
mod solid_face;
mod solid_foliage;
mod solid_marks;
mod solid_meshes;
mod solid_paint;
mod solid_pieces;
mod solid_shared;
mod solid_shaved;
mod solid_slots;
mod solid_view;
mod sound_render;
mod sounds;
mod sounds_blows;
mod sounds_bodies;
mod sounds_breaks;
mod sounds_strokes;
mod sounds_things;
mod spark_fx;
mod standing_notch;
mod stress_view;
#[cfg(test)]
mod struck_bench_tests;
mod style_board;
mod style_grips;
mod style_holding;
mod style_people;
mod style_putting;
mod style_strikes;
mod system_bench;
mod system_cmd;
mod system_frame;
mod system_map;
mod system_shot;
mod system_sim;
mod system_ui;
mod system_view;
mod take;
mod terrain_mesh;
mod tree_aim;
mod tree_draw;
mod tree_view;
mod vessel_view;
mod water_bench;
mod woodworking_site;
mod work_sheet;
mod work_view;

use app::App;
use headless::{ScreenshotOptions, bench, screenshot};

use creeer_core::{RateMeter, SimThread, Simulation, TimingStats};
use creeer_math::glam::DVec3;
use creeer_render::{
    Camera, DebugLines, Frame, Lighting, OverlayFrame, Renderer, Scene, ShadowQuality, wgpu,
};
use creeer_ui::{PerfInfo, egui, heatmap_legend, perf_window};
use demo::{DemoFrame, DemoMeshes, OrbitView, Overlay};
use fly_camera::FlyCamera;
use sandbox::{OrbitSandbox, SandboxSnapshot};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowId};

pub(crate) const TICK_RATE_HZ: u32 = 60;
/// Where the scene moves to for the precision test: the surface of a 500 km planet.
const FAR_ORIGIN: DVec3 = DVec3::new(0.0, 500_000.0, 0.0);
/// Default sun elevation above the horizon (degrees): late morning.
const DEFAULT_SUN_ELEVATION: f64 = 40.0;
/// Behind the sky nothing is visible; the atmosphere pass covers every empty pixel.
const BACKGROUND: wgpu::Color = wgpu::Color::BLACK;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    content::init(&args)?;
    if let Some(i) = args.iter().position(|a| a == "--bench") {
        let frames = args
            .get(i + 1)
            .and_then(|n| n.parse().ok())
            .ok_or("--bench needs a frame count")?;
        let view = args
            .iter()
            .position(|a| a == "--view")
            .and_then(|i| args.get(i + 1))
            .map_or("overview", String::as_str);
        let factory = !args.iter().any(|a| a == "--no-factory");
        // Stand-in players (G1.3f): `--players <glb> <count>`.
        let players = (args.iter().position(|a| a == "--players"))
            .map(|i| {
                let path = args.get(i + 1).ok_or("--players needs a model")?;
                let count = (args.get(i + 2))
                    .and_then(|n| n.parse().ok())
                    .ok_or("--players needs a count")?;
                Ok::<_, &str>((path.as_str(), count))
            })
            .transpose()?;
        // Skinned engineers (G1.3e): `--people <count>`.
        let people = (args.iter().position(|a| a == "--people"))
            .and_then(|i| args.get(i + 1))
            .map_or(Ok(0), |n| n.parse().map_err(|_| "--people needs a count"))?;
        return bench(
            frames,
            view,
            factory,
            players,
            (headless::ao_quality(&args)?, people),
        );
    }
    if args.iter().any(|a| a == "--play-bench") {
        return play_bench::run(&args);
    }
    if args.iter().any(|a| a == "--physics-bench") {
        return physics_bench::bench(&args).map_err(Into::into);
    }
    if args.iter().any(|a| a == "--planet-bench") {
        return planet_shot::descent_bench(&args);
    }
    if args.iter().any(|a| a == "--build-play") {
        return build_play::run(&args);
    }
    if args.iter().any(|a| a == "--planet") {
        return planet_shot::run(&args);
    }
    if args.iter().any(|a| a == "--style-board") {
        return style_board::run(&args);
    }
    if args.iter().any(|a| a == "--icon") {
        return icons::run(&args);
    }
    if args.iter().any(|a| a == "--shimmer") {
        return shimmer::run(&args);
    }
    if args.iter().any(|a| a == "--sound" || a == "--sound-play") {
        return sound_render::run(&args);
    }
    if args.iter().any(|a| a == "--system-bench") {
        return system_bench::run();
    }
    if args.iter().any(|a| a == "--system") {
        return system_shot::run(&args);
    }
    if let Some(options) = ScreenshotOptions::parse(&args)? {
        return screenshot(&options);
    }
    let connect = match args.iter().position(|a| a == "--connect") {
        Some(i) => {
            let server = args
                .get(i + 1)
                .and_then(|a| a.parse().ok())
                .ok_or("--connect needs an address, like 192.168.1.20:27015")?;
            let name = args
                .iter()
                .position(|a| a == "--name")
                .and_then(|i| args.get(i + 1))
                .map_or_else(|| "player".to_owned(), Clone::clone);
            Some((server, name))
        }
        None => None,
    };
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::default();
    app.start = match connect {
        Some((server, name)) => app::Start::Connect(server, name),
        None if args.iter().any(|a| a == "--bridge") => app::Start::Bridge,
        None if args.iter().any(|a| a == "--mech") => app::Start::Mech,
        None if args.iter().any(|a| a == "--board") => app::Start::Board(board_site::Lies::Board),
        None if args.iter().any(|a| a == "--drawing") => {
            app::Start::Board(board_site::Lies::Drawing)
        }
        None if args.iter().any(|a| a == "--shaft") => app::Start::Board(board_site::Lies::Cog),
        None if args.iter().any(|a| a == "--cog") => app::Start::Cog,
        None if args.iter().any(|a| a == "--forge-preview") => app::Start::Forge,
        None if args.iter().any(|a| a == "--sawmill-preview") => app::Start::Sawmill,
        None if args.iter().any(|a| a == "--woodworking-preview") => app::Start::Woodworking,
        None if args.iter().any(|a| a == "--from-nothing") => app::Start::Nothing,
        None if args.iter().any(|a| a == "--first-axe") => app::Start::WithAxe,
        None => app::Start::Demo,
    };
    event_loop.run_app(&mut app)?;
    if let Some(error) = app.error {
        return Err(error.into());
    }
    Ok(())
}
