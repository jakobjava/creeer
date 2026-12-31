//! Keys, mouse buttons and the wheel, through the controls' table (`bindings.rs`, G2.11 A3):
//! an input names actions, and the first that applies now is done. Nothing here names a key.

use super::*;
use crate::bindings::{Action, Context, Input, entry};

/// B1: while the Tab wheel is open, Use/Look clicks only choose from it.
pub(crate) fn wheel_blocks(action: Action, wheel_open: bool) -> bool {
    wheel_open && matches!(action, Action::Use | Action::Look)
}

/// m2: the wheel does nothing for the game while the menu is open.
pub(crate) fn wheel_allowed(menu_open: bool) -> bool {
    !menu_open
}

/// m2 round 1: the wheel's fly fallback itself — menu open, nothing; else the
/// flying speed scrolls (`Running::wheel` calls this last, its early menu
/// return above covers the planet branches).
pub(crate) fn wheel_scroll(fly: &mut crate::fly_camera::FlyCamera, menu_open: bool, notches: f64) {
    if wheel_allowed(menu_open) {
        fly.scroll(notches);
    }
}

impl Running {
    /// A key or button went down (`pressed`) or up: done by the first action bound to it that
    /// applies now (those of every context first, then holding a part's, then the rest).
    pub(super) fn input(&mut self, input: Input, pressed: bool) {
        // A key being rebound in the menu takes the next key or button pressed.
        if let Some(action) = self.screen.rebinding {
            if pressed {
                self.rebind(action, input);
            }
            return;
        }
        let menu = self.screen.menu.is_some();
        for action in self.game.bindings.in_order(input) {
            // In the menu only the keys of every context act; keys going up always do.
            if pressed && menu && entry(action).context != Context::Always {
                continue;
            }
            if self.act(action, pressed) {
                return;
            }
        }
    }

    /// Does `action` (`pressed`: its key went down, else up); whether it applied.
    fn act(&mut self, action: Action, pressed: bool) -> bool {
        let e = entry(action);
        if action == Action::Run
            && let Some(planet) = &mut self.planet
        {
            planet.shift = pressed;
        }
        // B1: an open wheel swallows Use/Look in walk and fly alike (the
        // fly-mode sandbox dig included); the button never even goes held.
        if wheel_blocks(
            action,
            self.planet.as_ref().is_some_and(|p| p.mech.wheel.open),
        ) {
            if !pressed && let Some(planet) = &mut self.planet {
                planet.mech.left_held = false;
                planet.swing_held = false;
            }
            return true;
        }
        // At work it turns a file over in the hand.
        if action == Action::StandOrLay
            && let Some(p) = self.planet.as_mut().filter(|p| p.work.files())
        {
            return !pressed || p.work.turns_over();
        }
        if e.context == Context::Holding {
            return self.holding().is_some_and(|h| h.key(action, pressed));
        }
        if action == Action::Look {
            // At work the tool is free in the hand while it is held, to knock with.
            if let Some(planet) = self.planet.as_mut().filter(|p| p.work.hand()) {
                planet.work.knock(pressed);
                return true;
            }
            // In first-person with mouse captured, Right Click cancels staking/tape.
            if self.captured {
                if pressed
                    && let Some(planet) = &mut self.planet
                    && (planet.mech.cancel() || planet.draft.cancel())
                {
                    return true;
                }
                return true;
            }
            self.set_looking(pressed);
            return true;
        }
        // At work the button is the hand's (`work_view.rs`), and a step leaves it.
        if let Some(planet) = self.planet.as_mut().filter(|p| p.work.hand()) {
            if action == Action::Use {
                planet.work.press(pressed, &planet.session.connection);
                return true;
            }
            if pressed && (e.group == entry(Action::Forward).group || action == Action::Take) {
                planet.work.leave();
                return action == Action::Take;
            }
        }
        // A movement key leaves the bench view (ADR 00XX) — and is then
        // processed normally below: delivered, never swallowed.
        if pressed
            && matches!(
                action,
                Action::Forward | Action::Back | Action::Left | Action::Right | Action::Jump
            )
            && self
                .planet
                .as_ref()
                .is_some_and(|p| p.bench.is_active() && !p.bench.exiting())
        {
            let cam = self.camera;
            if let Some(planet) = &mut self.planet {
                planet.leave_bench(&cam);
            }
        }
        if e.held {
            // Moving: the free camera's, or the avatar's walk.
            return self.fly.key(action, pressed);
        }
        if action == Action::Use
            && let Some(planet) = &mut self.planet
        {
            planet.mech.left_held = pressed;
            if !pressed {
                planet.swing_held = false;
                self.drag_pacer.reset();
                // The stroke ends on release (ADR-00XX): tell the server
                // now rather than letting the session go stale.
                planet.send(creeer_net::message::Command::DragAim {
                    target: creeer_net::message::Target {
                        body: None,
                        at: creeer_math::glam::DVec3::ZERO,
                        seen: planet.session.connection.drawn_at(),
                    },
                    held: false,
                });
            }
        }
        if action == Action::Pour
            && !pressed
            && let Some(planet) = &mut self.planet
        {
            planet.holding.tips(false);
        }
        if !pressed {
            if action == Action::Take
                && let Some(holding) = self.holding()
            {
                holding.release_placing();
            }
            return false;
        }
        match action {
            Action::Menu => {
                self.escape();
                true
            }
            Action::Debug => {
                self.screen.debug = !self.screen.debug;
                true
            }
            Action::Kit if self.planet.is_some() => {
                self.screen.kit = !self.screen.kit;
                self.release_keys();
                true
            }
            Action::DraftPad if self.planet.is_some() => {
                if let Some(p) = &mut self.planet {
                    p.draft.toggle_pad();
                    // m13: one path to the pad closes the mech palette too,
                    // as the wheel path does.
                    if p.draft.pad.open {
                        p.mech.open = false;
                    }
                }
                self.release_keys();
                true
            }
            Action::MechPalette if self.planet.is_some() => {
                if let Some(p) = &mut self.planet
                    && let Some(choice) = p.mech.wheel.toggle_or_confirm()
                {
                    crate::hud::apply_wheel(choice, p, &mut self.screen);
                }
                self.release_keys();
                true
            }
            Action::Profiler => {
                self.profiler.toggle();
                true
            }
            Action::Use => self.use_at_crosshair(),
            _ => self.system_act(action) || self.planet_act(action),
        }
    }

    /// A click where the crosshair is: the planet's tool or hands, or digging into a body of the
    /// solar system.
    fn use_at_crosshair(&mut self) -> bool {
        if let Some(planet) = &mut self.planet {
            if planet.mech.wheel.open {
                return true;
            }
            if planet.draft.click(&self.camera, &planet.session.connection)
                || planet.mech.click(&self.camera, &planet.session.connection)
            {
                return true;
            }
            if planet.begin_work(&self.camera) {
                planet.work.press(true, &planet.session.connection);
                return true;
            }
            if drag_stream::begin_use(planet, &self.camera, &mut self.drag_pacer) {
                return true;
            }
            planet.use_tool(&self.camera);
            return true;
        }
        if let Some(system) = &self.system
            && !system.map
        {
            system.dig(&self.camera, system.snapshot().current.anchor);
            return true;
        }
        false
    }

    /// The wheel turned `notches`: slides what the hands hold, zooms the map, or sets the
    /// flying speed.
    pub(super) fn wheel(&mut self, notches: f64) {
        // m2: no game wheel behind the open menu (egui scroll still works).
        if !wheel_allowed(self.screen.menu.is_some()) {
            return;
        }
        if let Some(p) = &mut self.planet
            && (p.mech.wheel(notches) || p.draft.wheel(notches, p.holding.fine, p.shift))
        {
            return;
        }
        if let Some(p) = self.planet.as_mut().filter(|p| p.work.hand()) {
            return p.work.wheel(notches);
        }
        // At the bench the wheel slides the camera anchor along the top.
        if let Some(p) = &mut self.planet
            && p.bench_wheel(notches)
        {
            return;
        }
        let held = self.holding().is_some_and(|h| h.wheel(notches));
        if !held && !self.system_scroll(notches) {
            wheel_scroll(&mut self.fly, self.screen.menu.is_some(), notches);
        }
    }

    /// The mouse moved by `delta` pixels: turns what the hands hold (Q held), else the view, at
    /// the player's sensitivity (G2.11: the settings).
    pub(super) fn mouse_moved(&mut self, delta: (f64, f64)) {
        // M4/B1: over the open inventory (or wheel) the mouse is a UI mouse;
        // it never turns the held part or the view.
        if self
            .planet
            .as_ref()
            .is_some_and(|p| p.inventory || p.mech.wheel.open)
        {
            return;
        }
        let (turned, gain) = self.holding().map_or((false, 1.0), |h| h.mouse(delta));
        if turned || !self.looking {
            return;
        }
        if self.system_mouse(delta.0, delta.1) {
            return;
        }
        let gain = gain * self.game.mouse_sensitivity;
        let y = if self.game.invert_y { -1.0 } else { 1.0 };
        if let Some(p) = self.planet.as_mut().filter(|p| p.work.is_active()) {
            let by = (delta.0 * gain, delta.1 * gain * y);
            return p.work.mouse(by, &p.session.connection);
        }
        // At the bench the mouse looks about the anchor, slowly (ADR 00XX),
        // instead of turning the walking camera the bench pose replaces.
        if let Some(planet) = &mut self.planet
            && planet.bench.is_active()
            && !planet.bench.exiting()
        {
            planet.bench.look(delta.0 * gain, delta.1 * gain * y);
            return;
        }
        self.fly.mouse_motion(delta.0 * gain, delta.1 * gain * y);
    }
}
