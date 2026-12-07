//! Keys, mouse buttons and the wheel, through the controls' table (`bindings.rs`, G2.11 A3):
//! an input names actions, and the first that applies now is done. Nothing here names a key.

use super::*;
use crate::bindings::{Action, Context, Input, entry};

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
            planet.builder.shift = pressed;
        }
        if action == Action::Fine
            && let Some(planet) = &mut self.planet
        {
            planet.builder.fine = pressed;
        }
        if e.context == Context::Holding {
            if let Some(planet) = &mut self.planet
                && planet.builder.active()
            {
                match action {
                    Action::StandOrLay if pressed => {
                        planet.builder.toggle_stand();
                        return true;
                    }
                    Action::Roll if pressed => {
                        planet.builder.toggle_edge();
                        return true;
                    }
                    Action::StandOrLay | Action::Roll | Action::Fine => return true,
                    _ => {}
                }
            }
            return self.holding().is_some_and(|h| h.key(action, pressed));
        }
        if action == Action::Look {
            // In first-person with mouse captured, Right Click cancels staking/tape or pins Span A.
            if self.captured {
                if pressed
                    && let Some(planet) = &mut self.planet
                    && (planet.mech.cancel()
                        || planet.draft.cancel()
                        || planet
                            .builder
                            .toggle_span_pin(&self.camera, &planet.session.connection))
                {
                    return true;
                }
                return true;
            }
            self.set_looking(pressed);
            return true;
        }
        if e.held {
            // Moving: the free camera's, or the avatar's walk.
            return self.fly.key(action, pressed);
        }
        if action == Action::Use
            && let Some(planet) = &mut self.planet
        {
            planet.mech.left_held = pressed;
        }
        if !pressed {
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
            if planet.draft.click(&self.camera, &planet.session.connection)
                || planet.mech.click(&self.camera, &planet.session.connection)
            {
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
        if let Some(p) = &mut self.planet
            && (p.mech.wheel(notches)
                || p.draft.wheel(notches, p.builder.fine, p.builder.shift)
                || p.builder.wheel(notches))
        {
            return;
        }
        let held = self.holding().is_some_and(|h| h.wheel(notches));
        if !held && !self.system_scroll(notches) {
            self.fly.scroll(notches);
        }
    }

    /// The mouse moved by `delta` pixels: turns what the hands hold (Q held), else the view, at
    /// the player's sensitivity (G2.11: the settings).
    pub(super) fn mouse_moved(&mut self, delta: (f64, f64)) {
        let (turned, gain) = self.holding().map_or((false, 1.0), |h| h.mouse(delta));
        if !turned && self.looking && !self.system_mouse(delta.0, delta.1) {
            let gain = gain * self.game.mouse_sensitivity;
            let y = if self.game.invert_y { -1.0 } else { 1.0 };
            self.fly.mouse_motion(delta.0 * gain, delta.1 * gain * y);
        }
    }
}
