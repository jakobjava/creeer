//! Fastening parts (G2.3): which fastener of the catalogue the player has chosen, and the
//! command for the parts touching where the crosshair is (or, on a standing tree's trunk, the
//! part touching it there, G2.9). Nothing is shown of the joint to come: the player sees the
//! parts as they lie (plan.md, principle 13).

use crate::planet_view::PlanetView;
use creeer_net::message::{Command, Target};
use creeer_render::camera::Camera;
use creeer_sim::reach;

/// The catalogue's fasteners by name (`data/fasteners.ron`), and the one chosen.
#[derive(Clone, Debug, Default)]
pub struct Fastening {
    pub names: Vec<String>,
    pub chosen: usize,
}

impl Fastening {
    /// The base packs' fasteners, after the one the hand reaches for (no name: the server picks
    /// the shortest nail that holds, then a peg, then a lashing, of those at hand; G2.11: the
    /// 75 mm nail chosen first was too short for a 60 mm rail, and was refused).
    pub fn from_data() -> Self {
        let names: Vec<String> =
            creeer_building::fasteners::Fastener::all(&creeer_data::Data::base())
                .map(|all| all.into_iter().map(|f| f.name).collect())
                .unwrap_or_default();
        let names = std::iter::once(String::new()).chain(names).collect();
        Self { names, chosen: 0 }
    }

    /// The chosen fastener's name, if there is any.
    pub fn name(&self) -> Option<&str> {
        self.names.get(self.chosen).map(String::as_str)
    }

    /// The next fastener.
    pub fn next(&mut self) {
        if !self.names.is_empty() {
            self.chosen = (self.chosen + 1) % self.names.len();
        }
    }
}

impl PlanetView {
    /// Fastens the parts touching where the crosshair aims, with the chosen fastener (or onto a
    /// standing tree's trunk, G2.9). While holding a part, aiming directly at the held part (or
    /// at the crossing beside it) nails there and braces the held part still while hammering.
    pub fn fasten(&mut self, camera: &Camera) {
        let Some(fastener) = self.fastening.name().map(str::to_owned) else {
            return;
        };
        let load = self.session.connection.own_load();
        // When holding a part, first check if the crosshair directly hits it within reach so the
        // nail goes right where the player is looking on the held part.
        let target = self
            .aim_held_surface(camera, true)
            .or_else(|| self.reached_or_trunk(camera))
            .or_else(|| self.aim_held_surface(camera, false));
        if let Some(target) = target {
            let pins = load.is_some();
            self.send(Command::Fasten { target, fastener });
            if pins {
                self.holding.pin();
            }
        }
    }

    /// Surface point on the held part: along the crosshair when `by_crosshair`, or else along
    /// the ray from the camera to the part's centre (always on the shape's surface so the
    /// server's reach check accepts it regardless of thickness).
    fn aim_held_surface(&self, camera: &Camera, by_crosshair: bool) -> Option<Target> {
        let c = &self.session.connection;
        let id = c.own_load()?;
        let avatar = c.avatar()?;
        let hands = reach::hands(avatar.position, avatar.position.normalize());
        let len = (camera.position - hands).length() + reach::PLACING + 1.0;
        let dir = if by_crosshair {
            camera.forward()
        } else {
            (c.poses().get(&id)?.position - camera.position).try_normalize()?
        };
        let hit = c.aim(camera.position, dir, len)?;
        ((hit.point - hands).length() <= reach::REACH && hit.body == Some(id)).then_some(Target {
            body: Some(id),
            at: hit.point,
            seen: hit.seen,
        })
    }

    /// What the crosshair is on within reach as a target: a body, a point on a standing
    /// tree's trunk (on no body: the server finds the tree there), or a loose thing lying
    /// there (on no body either: the server finds what lies at the point and binds it
    /// there by contact, GS-14).
    fn reached_or_trunk(&self, camera: &Camera) -> Option<Target> {
        let t = self.aimed_now(camera).filter(|t| t.in_reach)?;
        (t.aimed.body.is_some() || t.tree.is_some() || t.loose.is_some()).then_some(Target {
            body: t.aimed.body,
            at: t.aimed.point,
            seen: t.aimed.seen,
        })
    }
}

impl PlanetView {
    /// Takes apart the joint of the built structure nearest where the crosshair is (G2.6), or
    /// the joint to the standing tree's trunk there (G2.9).
    pub fn unfasten(&mut self, camera: &Camera) {
        if let Some(target) = self.reached_or_trunk(camera) {
            self.send(Command::Unfasten(target));
        }
    }
}

impl PlanetView {
    /// Backfills round the part the crosshair is on (or the post currently held upright in its
    /// hole) where it stands in loose ground (G2.4).
    pub fn set_post(&mut self, camera: &Camera) {
        let target = self
            .aim_held_surface(camera, true)
            .or_else(|| self.aim_held_surface(camera, false))
            .or_else(|| self.reached(camera));
        if let Some(target) = target {
            self.send(Command::SetPost(target));
        }
    }
}
