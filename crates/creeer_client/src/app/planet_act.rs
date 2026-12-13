//! Planet game key/button action dispatch (`PlanetView::act`, `bindings.rs`).

use crate::bindings::Action;
use crate::planet_view::PlanetView;
use creeer_render::Camera;

impl PlanetView {
    /// An action of the planet game (`bindings.rs`). Returns whether handled.
    pub(crate) fn act(&mut self, action: Action, camera: &Camera) -> bool {
        use creeer_net::message::Command;
        let tool = match action {
            Action::WalkOrFly => {
                let was_walking = self.walking;
                self.walking = !self.walking;
                if was_walking {
                    // Leaving walk mode leaves the bench at once (m9) and
                    // ends any hand crank before the first fly frame (m11).
                    if self.bench.is_active() {
                        let cam = *camera;
                        self.leave_bench_now(&cam);
                    }
                    self.mech.stop_crank();
                }
                return true;
            }
            Action::Take => {
                // At a qualifying bench top, Take raises the dedicated bench
                // view instead of grabbing the top (grabbing a nailed bench
                // top is no player outcome; ADR 00XX). Again, it leaves.
                if self.bench.is_active() {
                    self.leave_bench(camera);
                } else if !self.try_enter_bench(camera) {
                    self.grab_or_drop(camera);
                }
                return true;
            }
            Action::Pocket => {
                self.stow(camera);
                return true;
            }
            Action::PutIn => {
                self.put_in_or_open(camera);
                return true;
            }
            Action::Inventory => {
                self.inventory = !self.inventory;
                if self.inventory {
                    // M4/m13: like the other overlays, opening it lets the
                    // turn keys go so the free mouse cannot turn the held part.
                    self.holding.release_turn_keys();
                }
                return true;
            }
            Action::Throw => {
                self.send(Command::Throw(camera.forward()));
                return true;
            }
            Action::Camera => {
                self.first_person = !self.first_person;
                return true;
            }
            Action::Fasten => {
                self.fasten(camera);
                return true;
            }
            Action::SetPost => {
                self.set_post(camera);
                return true;
            }
            Action::Unfasten => {
                if !self.mech.remove_aimed(camera, &self.session.connection) {
                    self.unfasten(camera);
                }
                return true;
            }
            Action::NextFastener => {
                self.fastening.next();
                return true;
            }
            Action::Bind => {
                self.bind(camera);
                return true;
            }
            Action::StressOverlay => {
                self.stress.on = !self.stress.on;
                return true;
            }
            Action::Strip => {
                self.send(Command::Strip);
                return true;
            }
            Action::TurnBlade => {
                self.solids.blade_turned = !self.solids.blade_turned;
                self.send(Command::TurnBlade(self.solids.blade_turned));
                return true;
            }
            Action::Tool1 => Some(0),
            Action::Tool2 => Some(1),
            Action::Tool3 => Some(2),
            Action::Tool4 => Some(3),
            Action::ToolAway => None,
            other if self.draft.act(other) => return true,
            _ => return false,
        };
        // Spawn-and-take (W3-4): a tool key makes that recipe's item into the hands
        // (the server refuses in survival or with hands full, and says so); the same
        // key again, or away, puts what is held down — it lies in the world, never
        // vanishes. What is held is the server's word (the inventory's hands).
        let holding = self.session.connection.inventory.hands.is_some();
        match tool {
            Some(tool) if !holding => self.send(Command::HandTool { tool }),
            _ if holding => self.send(Command::Drop),
            _ => {}
        }
        true
    }
}
