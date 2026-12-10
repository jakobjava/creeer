//! The planet game's debug window (F3, off by default; G2.11 A3): the sandbox's tools for
//! flying, walking or flying, time of day, a geology probe at the crosshair, saving and loading
//! the world (when this process hosts it), and live numbers. The player's look is chosen in
//! the menu's settings (`menu.rs`), the keys are listed in its controls.

use crate::planet_view::{PlanetView, TOOL_REACH, Tool};
use creeer_net::message::Command;
use creeer_render::Camera;
use creeer_ui::egui;
use std::path::Path;

/// Where the sandbox saves its world.
const WORLD_FILE: &str = "planet_world.creeer";
/// Where the F3 sandbox saved its terrain edits (a version 1 save: loaded if there is no
/// world file).
const EDITS_FILE: &str = "planet_edits.bin";

/// What the window asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// Nothing.
    None,
    /// Leave the planet sandbox.
    Leave,
    /// Jump to the orbit view.
    Orbit,
}

/// Draws the window; returns what the app should do.
pub fn window(ctx: &egui::Context, view: &mut PlanetView, camera: &Camera) -> Request {
    let mut request = Request::None;
    let snapshot = view.snapshot();
    egui::Window::new("Planet (F3)")
        .default_pos([12.0, 330.0])
        .resizable(false)
        .show(ctx, |ui| {
            let planet = view.terrain.planet();
            ui.label(format!(
                "{}: radius {:.0} km, g {:.2} m/s², day {:.1} h",
                planet.name,
                planet.radius / 1e3,
                planet.mu / (planet.radius * planet.radius),
                planet.sidereal_day / 3600.0
            ));
            ui.horizontal(|ui| {
                if ui.button("◂ tech demo").clicked() {
                    request = Request::Leave;
                }
                if ui.button("orbit view").clicked() {
                    request = Request::Orbit;
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Left click:");
                for (tool, name) in Tool::ALL {
                    ui.radio_value(&mut view.tool, tool, name);
                }
            });
            if view.tool == Tool::Fill {
                let rocks = &view.terrain.planet().geology.rocks.rocks;
                let current = rocks
                    .get(usize::from(view.fill_rock))
                    .map_or("?", |r| r.name.as_str());
                egui::ComboBox::from_label("fill with")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for (i, rock) in rocks.iter().enumerate() {
                            let id = u16::try_from(i).unwrap_or(0);
                            ui.selectable_value(&mut view.fill_rock, id, &rock.name);
                        }
                    });
            }
            ui.horizontal(|ui| {
                ui.checkbox(&mut view.walking, "walk (V)");
                if view.session.hosted() {
                    if ui.button("save world").clicked()
                        && let Err(e) = view.session.save(Path::new(WORLD_FILE))
                    {
                        eprintln!("{e}");
                    }
                    if ui.button("load world").clicked() {
                        let file = if Path::new(WORLD_FILE).exists() {
                            WORLD_FILE
                        } else {
                            EDITS_FILE
                        };
                        if let Err(e) = view.session.load(Path::new(file)) {
                            eprintln!("{e}");
                        }
                    }
                }
                if ui.button("remove bodies").clicked() {
                    view.send(Command::Clear);
                }
            });
            machines(ui, view, camera);
            let edits = view.session.connection.edits.len();
            if view.session.hosted() && Path::new(WORLD_FILE).exists() {
                ui.small(format!("{edits} edits · saved world: {WORLD_FILE}"));
            } else {
                ui.small(format!("{edits} edits"));
            }
            ui.separator();
            let hours = view.day_fraction * view.terrain.planet().sidereal_day / 3600.0;
            ui.add(
                egui::Slider::new(&mut view.day_fraction, 0.0..=1.0)
                    .text(format!("time of day ({hours:.1} h)")),
            );
            ui.horizontal(|ui| {
                ui.label("sun speed:");
                for speed in [0.0, 1.0, 60.0, 600.0] {
                    ui.radio_value(&mut view.day_speed, speed, format!("{speed}×"));
                }
            });
            let cur_wind = view.session.connection.mech.wind;
            let mut wind_speed = cur_wind.length();
            let dir = cur_wind.try_normalize().unwrap_or_else(|| {
                let up = camera.position.normalize();
                camera
                    .forward()
                    .reject_from(up)
                    .normalize_or(creeer_math::glam::DVec3::X)
            });
            if ui
                .add(egui::Slider::new(&mut wind_speed, 0.0..=20.0).text("wind (m/s)"))
                .changed()
            {
                view.send(Command::Mech(creeer_net::message::MechCommand::SetWind(
                    dir * wind_speed,
                )));
            }
            ui.separator();
            probe(ui, view, camera);
            ui.separator();
            let altitude = view.altitude(camera.position);
            let up = camera.position.normalize();
            let latitude = creeer_math::det::asin(up.y.clamp(-1.0, 1.0)).to_degrees();
            let longitude = creeer_math::det::atan2(up.z, up.x).to_degrees();
            ui.label(format!(
                "altitude {altitude:.1} m · {latitude:.2}° lat, {longitude:.2}° lon"
            ));
            let c = &view.session.connection;
            ui.label(format!(
                "health {:.0} %{}{}",
                c.health * 100.0,
                if c.gas > 0.0 {
                    format!(" · jetpack gas {:.2} kg", c.gas)
                } else {
                    String::new()
                },
                if c.fallen { " · down" } else { "" }
            ));
            let (bodies, asleep, _) = snapshot.counts;
            let net = view.session.connection.network();
            ui.label(format!(
                "{bodies} in view ({asleep} asleep) · {} · {:.0} ms · ↓{:.0} ↑{:.0} kbit/s",
                if view.session.hosted() {
                    "hosted"
                } else {
                    "online"
                },
                net.rtt * 1e3,
                net.bytes_received_per_second * 8e-3,
                net.bytes_sent_per_second * 8e-3,
            ));
            let (cached, outstanding) = view.streaming();
            ui.label(format!(
                "terrain: {} chunks drawn · {cached} cached · {outstanding} to build",
                view.draw.len()
            ));
        });
    request
}

/// Saves the world this process hosts; says where, or why not.
///
/// # Errors
/// If it is not hosted here, or the file cannot be written.
pub(crate) fn save_world(view: &PlanetView) -> Result<String, String> {
    if !view.session.hosted() {
        return Err("the world is the server's: only it saves".into());
    }
    view.session.save(Path::new(WORLD_FILE))?;
    Ok(format!("Saved to {WORLD_FILE}"))
}

/// What lies under the crosshair: rock, its density, province and any ore deposit.
fn probe(ui: &mut egui::Ui, view: &PlanetView, camera: &Camera) {
    let Some(hit) = view.raycast(camera.position, camera.forward(), TOOL_REACH) else {
        ui.label("probe: nothing within reach");
        return;
    };
    // Half a metre into the ground: the rock that would be dug.
    let below = hit - hit.normalize() * 0.5;
    let terrain = &view.terrain;
    let geology = &terrain.planet().geology;
    let distance = (hit - camera.position).length();
    let Some(rock) = terrain.rock_at(below) else {
        ui.label(format!("probe ({distance:.0} m): air"));
        return;
    };
    let Some(r) = geology.rocks.rocks.get(usize::from(rock)) else {
        ui.label(format!("probe ({distance:.0} m): an unknown rock"));
        return;
    };
    let sample = geology.sample_at(below, terrain.surface_height(below));
    let province = &geology.provinces[sample.province].name;
    ui.label(format!(
        "probe ({distance:.0} m): {} · {:.0} kg/m³ · {province}",
        r.name, r.density
    ));
    if let Some(hit) = sample.deposit {
        let kind = &geology.deposits[usize::from(hit.kind)].name;
        ui.label(format!(
            "  in a {kind} deposit, grade {:.2}× average",
            hit.grade
        ));
    }
}

/// The world's machines (F7.4): each one's mode (active near a player, abstract beyond
/// 3 km of every player, caught up when one comes near), distance, water and hydrogen.
fn machines(ui: &mut egui::Ui, view: &PlanetView, camera: &Camera) {
    let list = &view.session.connection.machines;
    if list.is_empty() {
        return;
    }
    ui.separator();
    for m in list {
        let mode = match m.mode {
            0 => "active",
            1 => "abstract",
            _ => "catching up",
        };
        let distance = (m.at - camera.position).length();
        ui.small(format!(
            "powerhouse {} · {mode} · {:.1} km · tank {:.1} m³ · H₂ {:.1} mol · {:.0} min",
            m.id,
            distance / 1e3,
            m.water,
            m.hydrogen,
            m.time / 60.0
        ));
    }
}

/// The player's skin tone and hair colour (G1.3e): chosen here, kept by the server
/// (`Command::Look`), which gives their colour and outfit.
pub(crate) fn look(ui: &mut egui::Ui, view: &mut PlanetView) {
    static CHOICES: std::sync::OnceLock<(Vec<String>, Vec<String>)> = std::sync::OnceLock::new();
    let (skins, hairs) = CHOICES.get_or_init(|| {
        crate::models::palette().map_or_else(Default::default, |p| {
            let names = |list: &[(String, creeer_art::colour::Srgb)]| {
                list.iter().map(|(name, _)| name.clone()).collect()
            };
            (names(&p.skin), names(&p.hair))
        })
    });
    let c = &view.session.connection;
    let mine = c.welcome.as_ref().and_then(|w| c.kinds.get(&w.avatar));
    let Some(creeer_net::entity::Kind::Character { look, .. }) = mine else {
        return;
    };
    let (mut skin, mut hair) = (look.skin, look.hair);
    ui.horizontal(|ui| {
        let choose = |ui: &mut egui::Ui, label: &str, list: &[String], value: &mut u8| {
            let shown = list.get(usize::from(*value)).map_or("?", String::as_str);
            egui::ComboBox::from_label(label)
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (k, name) in list.iter().enumerate() {
                        ui.selectable_value(value, u8::try_from(k).unwrap_or(0), name);
                    }
                });
        };
        choose(ui, "skin", skins, &mut skin);
        choose(ui, "hair", hairs, &mut hair);
    });
    if (skin, hair) != (look.skin, look.hair) {
        view.send(Command::Look { skin, hair });
    }
}
