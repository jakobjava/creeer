//! The planet game's screen, drawn over the world each frame: one function the game and the
//! headless frames (`hud_shot.rs`) both call, so a frame shows what the player sees (G2.11 A3,
//! ADR-0038). By default only what play needs: the crosshair and what it tells, what came of
//! what was done, the hands, the vitals. The debug view (F3) adds the performance and the
//! planet's numbers; the menu (Esc) dims it all.

use crate::bindings::Action;
use crate::menu::Screen;
use crate::planet_ui::{self, Request};
use crate::planet_view::PlanetView;
use crate::profiler_ui::ProfilerWindow;
use crate::settings::GameSettings;
use creeer_render::Camera;
use creeer_ui::paint::{self, Row};
use creeer_ui::theme::{BODY, TEXT};
use creeer_ui::{PerfInfo, egui, perf_window};

/// Everything the planet game draws over the world in a frame, in the game's order: the HUD,
/// the menu, the stress overlay's legend and what failed (a creative server's). The game
/// (`app/planet.rs`) and its played frames (`build_play_shot.rs`) both call this, so a frame
/// shows what the player's screen shows. Returns what the app should do.
pub(crate) fn game_screen(
    ctx: &egui::Context,
    planet: &mut PlanetView,
    camera: &Camera,
    shown: (&PerfInfo<'_>, &mut ProfilerWindow),
    (game, screen): (&mut GameSettings, &mut Screen),
    (seen, tick): (&creeer_server::world::site::Inspection, u64),
) -> (Request, crate::menu::Asked) {
    let stress_scale = planet
        .stress
        .heatmap_when(planet.session.inspection_available());
    screen.failed = if stress_scale.is_some() {
        (crate::stress_view::told(seen, tick).iter())
            .map(|(f, _)| f.words.clone())
            .collect()
    } else {
        Vec::new()
    };
    let request = draw(ctx, planet, camera, shown, (&*game, &mut *screen));
    let asked = crate::menu::draw(ctx, screen, game, Some(&mut *planet));
    // (Not over the menu, as the rest of the HUD: the legend's window was drawn over the dimmed
    // world and beside the menu, G2.11 Q.)
    if screen.menu.is_none()
        && let Some(scale) = stress_scale
    {
        legend(ctx, &scale);
        crate::stress_view::hud(ctx, camera, seen, tick);
    }
    (request, asked)
}

/// The stress overlay's legend (O), at the bottom left above the vitals: the bottom right is the
/// hands' panel's (G2.11 Q: drawn there, the two were drawn over each other).
pub(crate) fn legend(ctx: &egui::Context, scale: &creeer_render::Heatmap) {
    let title = ("Share of what breaks it", "%");
    let at = (egui::Align2::LEFT_BOTTOM, [16.0, -60.0]);
    creeer_ui::heatmap_legend_at(ctx, scale, title, at);
}

/// Draws the planet game's screen; returns what the app should do.
pub(crate) fn draw(
    ctx: &egui::Context,
    planet: &mut PlanetView,
    camera: &Camera,
    (perf, profiler): (&PerfInfo<'_>, &mut ProfilerWindow),
    (game, screen): (&GameSettings, &mut Screen),
) -> Request {
    let mut request = Request::None;
    if screen.debug {
        perf_window(ctx, perf);
        request = planet_ui::window(ctx, planet, camera);
    }
    crate::inventory_ui::window(ctx, planet, camera, &game.bindings);
    planet.draft.pad.window(ctx);
    // A sheet taken from the pad comes into the hands (ADR-0148); with those full it lies at
    // their feet.
    if planet.draft.pad.request_print.is_some() {
        let at = planet.session.connection.avatar().map(|a| a.position);
        if let Some(print) = planet.draft.pad.print_at(at) {
            planet.send(creeer_net::message::Command::PrintPattern(print));
        }
    }
    if let Some(choice) = planet.mech.wheel.draw(ctx) {
        apply_wheel(choice, planet, screen);
    }
    planet.mech.window(ctx);
    if screen.kit {
        let take = game.bindings.name(Action::Take);
        crate::kit_ui::window(ctx, &mut screen.kit, (planet, camera), &take);
    }
    if screen.menu.is_none() && planet.work.is_active() {
        work_hints(ctx, planet, game);
        crate::hud_feedback::refusal(ctx, &planet.session.connection);
    } else if screen.menu.is_none() && !planet.draft.pad.open {
        // (Not over the drawing pad: the paper is all there is to see.)
        let target = planet.aimed_now(camera);
        crate::hud_feedback::draw(ctx, &planet.session.connection, &screen.failed);
        let (seen, name) = crate::hud_seen::seen(planet, target.as_ref());
        let prompts = crate::prompts::prompts(&seen);
        let keys = (&game.bindings, game.prompts_beside);
        crate::hud_crosshair::draw(ctx, name.as_deref(), &prompts, keys);
        let held = crate::hud_seen::held_name(planet);
        let inventory = &planet.session.connection.inventory;
        let hands = (inventory, held.as_deref());
        let keys = (&game.bindings, screen.creative, planet.walking);
        // No separate catalogue-tool row (W3-4): a held tool is the held item
        // named above, like any made thing.
        crate::hud_hands::draw(ctx, hands, None, keys);
        planet
            .draft
            .draw_hud(ctx, &game.bindings, !game.controls_seen);
        let mech_y = if !game.controls_seen { 138.0 } else { 86.0 };
        planet
            .mech
            .draw_hud(ctx, camera, &planet.session.connection, mech_y);
    }
    let free = screen.menu.is_none() && !planet.draft.pad.open && !planet.work.is_active();
    if let Some(sheet) = planet.sheet.filter(|_| free) {
        crate::work_sheet::draw(ctx, sheet, &game.bindings);
    }
    // M1: a gone server is told standing, never a silent ghost world.
    if let Some(why) = planet.session.disconnected() {
        disconnected_note(ctx, why);
    }
    if !planet.draft.pad.open {
        crate::inventory_ui::vitals(ctx, &planet.session.connection);
    }
    if !game.controls_seen && screen.menu.is_none() && !planet.draft.pad.open {
        first_hint(ctx, game);
    }
    profiler.window(ctx, Some(&mut planet.session.connection));
    request
}

/// At work (`work_view.rs`): what the hand can do, low on the screen, out of the work's way.
fn work_hints(ctx: &egui::Context, planet: &PlanetView, game: &GameSettings) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("work"),
    ));
    let keys = [Action::Use, Action::Back].map(|a| game.bindings.name(a));
    let look = game.bindings.name(Action::Look);
    let over = game.bindings.name(Action::StandOrLay);
    let row = |key, text| Row {
        key,
        text,
        colour: TEXT,
        size: BODY,
    };
    let hold = if planet.work.rubs() {
        "Hold, and rub the drawing down"
    } else if planet.work.bores() {
        "Hold, and circle the mouse clockwise to turn it"
    } else if planet.work.pushed() {
        "Hold, and push it over the wood"
    } else {
        "Hold, and draw with the mouse"
    };
    let mut rows = vec![row(Some(keys[0].as_str()), hold)];
    rows.push(row(Some("Mouse"), "Where"));
    if planet.work.may_knock() {
        rows.push(row(Some(look.as_str()), "Hold, and push it aside"));
    }
    if planet.work.files() {
        rows.push(row(Some(over.as_str()), "Turn it a quarter over"));
    }
    if !planet.work.cutting() && !planet.work.draws() && !planet.work.bores() {
        let turns = if planet.work.tilts() {
            "Thicker or thinner"
        } else {
            "Turn it"
        };
        rows.push(row(Some("Wheel"), turns));
    }
    rows.push(row(Some(keys[1].as_str()), "Step back"));
    let low = ctx.content_rect().center_bottom() - egui::vec2(0.0, 52.0);
    paint::strips(&painter, low, &rows, 900.0);
}

/// Until the player has opened the controls once: how to, at the top of the screen.
fn first_hint(ctx: &egui::Context, game: &GameSettings) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("first hint"),
    ));
    let key = game.bindings.name(Action::Menu);
    let row = Row {
        key: Some(&key),
        text: "Menu: the controls and settings",
        colour: TEXT,
        size: BODY,
    };
    let top = ctx.content_rect().center_top() + egui::vec2(0.0, 56.0);
    paint::strip(&painter, top, &[row]);
}

/// M1: the connection is gone (why), told standing until the player leaves.
fn disconnected_note(ctx: &egui::Context, why: &str) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("disconnected"),
    ));
    let text = format!("Connection lost ({why}). The world stays where it was.");
    let row = Row {
        key: None,
        text: &text,
        colour: TEXT,
        size: BODY,
    };
    let top = ctx.content_rect().center_top() + egui::vec2(0.0, 96.0);
    paint::strip(&painter, top, &[row]);
}

/// Applies a selection from the `Tab` Radial Action Wheel.
pub(crate) fn apply_wheel(
    choice: crate::action_wheel::WheelChoice,
    planet: &mut PlanetView,
    screen: &mut Screen,
) {
    use crate::action_wheel::WheelChoice;
    // m13: overlay choices release held keys/buttons as the key paths do;
    // the fly keys follow via `screen.wheel_release_keys` in the app frame.
    let release = |planet: &mut PlanetView, screen: &mut Screen| {
        // Round 1/item 6: the one shared planet-side release path.
        crate::app::menu::release_planet_keys(planet);
        screen.wheel_release_keys = true;
    };
    match choice {
        WheelChoice::DraftPaper => {
            planet.mech.open = false;
            planet.draft.pad.open = true;
            release(planet, screen);
        }
        WheelChoice::Mechanical => {
            planet.draft.pad.open = false;
            planet.mech.open = true;
            release(planet, screen);
        }
        WheelChoice::BuildKit => {
            screen.kit = !screen.kit;
            release(planet, screen);
        }
        WheelChoice::MeasureTape => {
            planet.draft.measure.toggle();
        }
        WheelChoice::StakeDrawing => {
            planet.draft.toggle_stake();
        }
        WheelChoice::Inventory => {
            planet.inventory = !planet.inventory;
            if planet.inventory {
                release(planet, screen);
            }
        }
        WheelChoice::StressView => {
            planet.stress.on = !planet.stress.on;
        }
    }
}
