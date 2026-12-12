//! A player building as the client builds (ADR-0036 redesign: direct spatial hold):
//! parts taken in their exact pose, carried along the view ray at player-controlled distance,
//! rotated with Q/R/Z, braced with H or nailed with J, and set in holes with P.

use super::Game;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::link::Conditions;
use creeer_net::message::{Command, Target};
use creeer_sim::items::{Form, Item, Piece};
use creeer_sim::reach;
use creeer_terrain::edits::{Brush, Edit};

/// A view looking along `forward` (a camera's turn: −z ahead, y up), level with `up`.
pub(super) fn looking(forward: DVec3, up: DVec3) -> DQuat {
    let right = forward.cross(up).normalize();
    DQuat::from_mat3(&DMat3::from_cols(right, right.cross(forward), -forward)).normalize()
}

/// A green spruce pole `length` m long and `radius` m round.
pub(super) fn pole(length: f64, radius: f64) -> Item {
    Item::Piece(
        Piece::solid("spruce_green", 800.0, Form::Rod { radius, length }),
        Vec::new(),
    )
}

/// A squared spruce sill, 2.4 m long and 15 cm square.
pub(super) fn sill() -> Item {
    let size = DVec3::new(2.4, 0.15, 0.15);
    Item::Piece(
        Piece::solid("spruce_green", 800.0, Form::Block { size }),
        Vec::new(),
    )
}

/// Ada building in a creative world (nails at hand), and the way east and north.
pub(super) struct Builder {
    pub(super) game: Game,
    pub(super) ada: EntityId,
    pub(super) up: DVec3,
    pub(super) east: DVec3,
    pub(super) north: DVec3,
    /// Target world orientation, hold distance, and braced/pinned flag (mirroring `holding.rs`).
    pub(super) orient: DQuat,
    pub(super) dist: f64,
    pub(super) pinned: bool,
}

impl Builder {
    pub(super) fn new() -> Self {
        Self::over(None)
    }

    /// Ada over `link` (none: lossless).
    pub(super) fn over(link: Option<Conditions>) -> Self {
        Self::in_world(crate::world::tests::world(), link)
    }

    /// Ada at the bridge site (ADR-0039), over `link`, and where its things are.
    pub(super) fn at_site(link: Option<Conditions>) -> (Self, crate::world::site::BridgeSite) {
        let mut w = crate::world::tests::world();
        let site = w.prepare_bridge_site();
        (Self::in_world(w, link), site)
    }

    fn in_world(mut w: crate::ServerWorld, link: Option<Conditions>) -> Self {
        w.creative = true;
        let mut game = Game::new(w);
        game.join("ada", link);
        game.run(120, super::still);
        let ada = game.clients[0].0.welcome.as_ref().expect("joined").avatar;
        let up = game.avatar(0).normalize();
        let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
        Self {
            game,
            ada,
            up,
            east,
            north,
            orient: DQuat::IDENTITY,
            dist: 1.2,
            pinned: false,
        }
    }

    /// The ground under `at` m east and north of Ada.
    pub(super) fn ground(&self, east: f64, north: f64) -> DVec3 {
        let me = self.game.avatar(0);
        (self.game.server.world).ground_under(me + self.east * east + self.north * north)
    }

    /// A part laid on the ground there, along `axis`.
    pub(super) fn lay(&mut self, item: Item, at: DVec3, axis: DVec3) -> EntityId {
        let w = &mut self.game.server.world;
        let id = w.add_item(item, at + self.up * 0.1, true);
        let i = w.index(id).expect("there");
        let b = &mut w.world.bodies[i];
        let side = self.up.reject_from(axis).normalize();
        b.structure.orientation[0] =
            DQuat::from_mat3(&DMat3::from_cols(axis, side, axis.cross(side)));
        b.solver.reset_history(&b.structure);
        id
    }

    /// A hole dug at `mouth`, `depth` m deep.
    pub(super) fn dig(&mut self, mouth: DVec3, depth: f64) {
        let down = -mouth.normalize();
        (self.game.server.world.terrain).edit(Edit::Dig(Brush::Capsule {
            a: mouth,
            b: mouth + down * depth,
            radius: 0.15,
        }));
    }

    /// Ada's eyes, as her client draws her.
    pub(super) fn eye(&self) -> DVec3 {
        let me = self.game.clients[0].0.avatar().expect("drawn").position;
        reach::eye(me, self.up)
    }

    /// Ada takes `id` in her hands, aiming at it as drawn, and syncs `(orient, dist)` exactly.
    ///
    /// Aimed from her eyes at its drawn centre first, as a player aims, then at its nearer
    /// end (a pole slid under another exposes an end, not its middle); only if both miss it,
    /// from above its centre, as before. The from-above ray alone now lands on a pole lying
    /// across this one where they cross, the settled pair having shifted under each other
    /// (two_poles, 2026-12-10).
    pub(super) fn take(&mut self, id: EntityId) {
        let drawn = self.game.clients[0].0.poses()[&id].position;
        let eye = self.eye();
        let east = self.east;
        let client = &mut self.game.clients[0].0;
        // Aimed from her eyes: its nearer end first (a pole slid under another exposes an
        // end, not its middle), then its centre; only if both miss it, from above its centre.
        let along = client.poses()[&id].orientation * DVec3::X;
        let reach = match client.kinds.get(&id) {
            Some(creeer_net::entity::Kind::Body(creeer_net::entity::Shape::Hull(c), _)) => {
                c.iter().map(|p| p.x.abs()).fold(0.0, f64::max)
            }
            Some(creeer_net::entity::Kind::Body(creeer_net::entity::Shape::Box(h), _)) => h.x,
            _ => 0.0,
        };
        let near_end =
            if (drawn + along * reach - eye).length() < (drawn - along * reach - eye).length() {
                drawn + along * reach
            } else {
                drawn - along * reach
            };
        let from_eye = [drawn, near_end].into_iter().find_map(|at| {
            client
                .aim(eye, (at - eye).normalize_or(east), 5.0)
                .filter(|a| a.body == Some(id))
        });
        let aimed = match from_eye {
            Some(a) => a,
            _ => client
                .aim(drawn + self.up * 3.0, -self.up, 5.0)
                .expect("it"),
        };
        client.command(Command::Grab(Target {
            body: aimed.body,
            at: aimed.point,
            seen: aimed.seen,
        }));
        self.game.run(30, super::still);
        let told = self.told();
        assert_eq!(
            self.game.server.world.carried(self.ada),
            Some(id),
            "taken: {told:?}"
        );
        let (orient, dist) = self.game.clients[0].0.initial_hold().expect("initial hold");
        (self.orient, self.dist, self.pinned) = (orient, dist, false);
    }

    /// Presses R: toggles the held part between standing upright and lying level.
    pub(super) fn stand_or_lay(&mut self, view: DQuat) {
        let client = &self.game.clients[0].0;
        if let Some(q) = client.hold_stand_or_lay(view, self.orient) {
            self.orient = q;
        }
    }

    /// Presses Z: rolls the held part a quarter turn about its own length.
    pub(super) fn roll_quarter(&mut self) {
        let client = &self.game.clients[0].0;
        if let Some(q) = client.hold_roll(self.orient, std::f64::consts::FRAC_PI_2) {
            self.orient = q;
        }
    }

    /// Rotates the held part horizontally (Q + mouse) so its long axis aligns with `axis`.
    pub(super) fn align_long_to(&mut self, axis: DVec3) {
        let client = &self.game.clients[0].0;
        let Some(cur) = client.hold_long_axis(self.orient) else {
            return;
        };
        let cur_h = cur.reject_from(self.up).normalize_or_zero();
        let want_h = axis.reject_from(self.up).normalize_or_zero();
        if cur_h == DVec3::ZERO || want_h == DVec3::ZERO {
            return;
        }
        let cur_h = if cur_h.dot(want_h) < 0.0 {
            -cur_h
        } else {
            cur_h
        };
        let angle = cur_h.angle_between(want_h) * self.up.dot(cur_h.cross(want_h)).signum();
        self.orient = (DQuat::from_axis_angle(self.up, angle) * self.orient).normalize();
    }

    /// Steers what is held directly so its centre sits at `world_centre`, walking `walk`.
    ///
    /// The view and distance are solved from the client's real hold-ray origin for that view
    /// (`hold_ray_origin`: the chest origin looking level, blending to the eyes looking down,
    /// 6d1f3e6), iterated to a fixpoint — not from the fixed chest `hold_origin`. A player
    /// aims the part where they look, from the eye when pitching down; aiming from the chest
    /// origin instead overshoots the centre by the blend (`aim_share × HOLD_ORIGIN_DROP`, up
    /// to 0.40 m since 1071518 lowered the level carry), which left held boards hovering
    /// above their stringers and post feet short of their holes by just that much.
    pub(super) fn hold_centre(&mut self, world_centre: DVec3, walk: DVec3, ticks: u32) {
        for _ in 0..ticks {
            self.hold_tick(world_centre, walk);
        }
    }

    /// Holds at `world_centre` for at most `ticks`, stopping early once `done` has held for
    /// three consecutive ticks: the fixed counts were margins over the tick the held part (or
    /// the work it is held for, like a backfill) actually arrives, and the ticks past arrival
    /// only re-step a settled state. The cap stays the old count, so a part that never arrives
    /// fails its assertion exactly as before.
    pub(super) fn hold_centre_until(
        &mut self,
        world_centre: DVec3,
        walk: DVec3,
        ticks: u32,
        done: impl Fn(&Self) -> bool,
    ) {
        let mut still = 0u32;
        for _ in 0..ticks {
            self.hold_tick(world_centre, walk);
            if done(self) {
                still += 1;
                if still >= 3 {
                    break;
                }
            } else {
                still = 0;
            }
        }
    }

    /// `id`'s centre sits within `tol` of `at` and it is (nearly) still there: the arrival a
    /// [`Self::hold_centre_until`] waits for, so a part merely passing through `at` with speed
    /// does not count as arrived.
    pub(super) fn settled_at(&self, id: EntityId, at: DVec3, tol: f64) -> bool {
        let w = &self.game.server.world;
        let s = &w.world.bodies[w.index(id).expect("there")].structure;
        (s.position[0] - at).length() < tol
            && s.velocity[0].length() < 0.05
            && s.angular_velocity[0].length() < 0.1
    }

    /// One tick of [`Self::hold_centre`]: aim the held part's centre at `world_centre`.
    fn hold_tick(&mut self, world_centre: DVec3, walk: DVec3) {
        let eye = self.eye();
        let mut dir = (world_centre - eye).normalize_or(self.east);
        let mut origin = eye;
        for _ in 0..3 {
            origin = self.game.clients[0]
                .0
                .hold_ray_origin(dir)
                .map_or(eye, |(o, _)| o);
            dir = (world_centre - origin).normalize_or(self.east);
        }
        let off = world_centre - origin;
        let dist = off
            .length()
            .clamp(crate::client::MIN_HOLD_DIST, reach::PLACING);
        let view = looking(dir, self.up);
        self.dist = dist;
        let client = &mut self.game.clients[0].0;
        let hold = client.direct_hold(view, self.orient, self.dist, self.pinned);
        client.set_hold(hold);
        self.game.tick(|_| (walk, false));
    }

    /// Steers what is held along `view` at `self.dist`, walking `walk`.
    pub(super) fn hold_in_view(&mut self, view: DQuat, walk: DVec3, ticks: u32) {
        for _ in 0..ticks {
            let client = &mut self.game.clients[0].0;
            let hold = client.direct_hold(view, self.orient, self.dist, self.pinned);
            client.set_hold(hold);
            self.game.tick(|_| (walk, false));
        }
    }

    /// Ada walks towards `point` until she is within `within` m of it (level), then stands.
    pub(super) fn step_towards(&mut self, point: DVec3, within: f64) {
        for _ in 0..600 {
            let way = (point - self.game.avatar(0)).reject_from(self.up);
            if way.length() < within {
                break;
            }
            let walk = way.normalize();
            self.game.tick(|_| (walk, false));
        }
        self.game.run(60, super::still);
    }

    /// J at the held part where it lies across `top` (nailed through it into what is under it).
    pub(super) fn nail_at(&mut self, top: DVec3, parts: &[EntityId]) {
        let eye = self.eye();
        let toward = (eye - top).reject_from(self.up).normalize();
        let client = &mut self.game.clients[0].0;
        let hits: Vec<_> = (0..30)
            .filter_map(|k| {
                let p = top + toward * (0.01 * f64::from(k));
                client.aim(eye, (p - eye).normalize(), 4.0)
            })
            .collect();
        let Some(aimed) = (hits.iter())
            .find(|a| a.body.is_some_and(|id| parts.contains(&id)))
            .copied()
        else {
            let drawn: Vec<_> = (parts.iter())
                .map(|id| (id, client.poses().get(id).map(|p| p.position - top)))
                .collect();
            let met: Vec<_> = hits.iter().map(|a| (a.body, a.point - top)).collect();
            panic!("the held part not met: drawn {drawn:?}; met {met:?}");
        };
        let held = self.game.server.world.carried(self.ada);
        self.pinned |= held.is_some() && held == aimed.body;
        let client = &mut self.game.clients[0].0;
        client.command(Command::Fasten {
            target: Target {
                body: aimed.body,
                at: aimed.point,
                seen: aimed.seen,
            },
            fastener: String::new(),
        });
    }

    /// A command about `body` at `at`, as the crosshair names it.
    pub(super) fn command(&mut self, body: EntityId, at: DVec3, make: impl Fn(Target) -> Command) {
        #[allow(clippy::cast_precision_loss)]
        let seen = self.game.server.world.tick as f64;
        let target = Target {
            body: Some(body),
            at,
            seen,
        };
        self.game.clients[0].0.command(make(target));
    }

    pub(super) fn centre(&self, id: EntityId) -> DVec3 {
        let w = &self.game.server.world;
        w.world.bodies[w.index(id).expect("there")]
            .structure
            .position[0]
    }

    /// How many of `parts` are still bodies of their own (fastened, all but one are merged).
    pub(super) fn bodies_left(&self, parts: &[EntityId]) -> usize {
        let w = &self.game.server.world;
        parts.iter().filter(|p| w.index(**p).is_some()).count()
    }

    /// What Ada was last told and refused.
    pub(super) fn told(&self) -> (Option<String>, Option<String>) {
        let c = &self.game.clients[0].0;
        (
            c.noted.as_ref().map(|n| n.0.clone()),
            c.refused.as_ref().map(|n| n.0.clone()),
        )
    }
}
