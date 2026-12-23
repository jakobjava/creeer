//! Holding matter against a powered disc (ADR-0126): the struts of one step between each blade
//! and what it touches, and, after the step, what they pressed with.

use super::*;
use creeer_physics::world::strut::Walk;

/// The held contact's frequency (rad/s): as stiff as two ticks a radian allow; a body rests
/// g/ω² = 0.3 mm in.
const FIRM: f64 = 2.0 * std::f64::consts::PI * 30.0;
/// How fast matter first met deep in the disc is pressed out of it (m/s).
const EASE: f64 = 0.05;
/// More than any body presses with (N): a strut holds whatever is put on it.
const HOLDS: f64 = 1e9;

impl ServerWorld {
    /// Sets this step's struts between every blade and the matter it touches.
    pub(in crate::world) fn hold_against_blades(&mut self) {
        self.mech.blades.struts.clear();
        let blades: Vec<Blade> = (self.mech.world.parts())
            .filter(|p| matches!(p.kind, MechKind::Saw { .. }))
            .filter_map(|p| self.blade(p.id))
            .collect();
        let mut kept = std::collections::BTreeMap::new();
        for blade in &blades {
            for i in 0..self.ids.len() {
                let id = self.ids[i];
                let host = matches!(blade.host, MountHost::Entity(e, _) if e == id.0);
                if host || self.players[i].is_some() || !self.near_blade(blade, i) {
                    continue;
                }
                if !self.is_workable_solid(id) {
                    continue;
                }
                if !self.solids.bodies.contains_key(&id)
                    && !self.building.part_solids.contains_key(&id)
                {
                    // (Staged only: nothing of the body changes until something is cut.)
                    let _ = self.ensure_solid(id);
                }
                if let Some(press) = self.hold_against(blade, i, id) {
                    kept.insert((blade.id, id), press);
                }
            }
        }
        self.mech.blades.press = kept;
        for k in 0..self.mech.blades.struts.len() {
            let strut = self.mech.blades.struts[k].2;
            self.world.add_strut(strut);
        }
    }

    /// Whether body `i` can reach the blade at all (free bodies only: a fixed one neither
    /// presses nor gives way).
    fn near_blade(&self, blade: &Blade, i: usize) -> bool {
        let body = &self.world.bodies[i];
        let s = &body.structure;
        !s.is_anchored()
            && (body.shapes.iter()).any(|(node, shape)| {
                let reach = blade.disc.radius
                    + shape.bounding_radius()
                    + MARGIN
                    + s.velocity[*node].length() * DT;
                (s.position[*node] - blade.disc.centre).length_squared() < reach * reach
            })
    }

    /// Holds body `i` off `blade` where they touch; what they have between them, if they do.
    fn hold_against(&mut self, blade: &Blade, i: usize, id: EntityId) -> Option<Press> {
        let key = (blade.id, id);
        let before = self.mech.blades.press.get(&key).copied();
        let s = &self.world.bodies[i].structure;
        let margin = MARGIN + s.velocity[0].length() * DT;
        let (mut rim, mut faces) = (None::<(f64, DVec3, DVec3)>, Vec::new());
        let mut friction = 0.0;
        for (solid, frame) in self.matter_frames(id, blade.disc.centre) {
            let touch = local(&blade.disc, &frame).touch(solid, margin);
            if touch.rim.is_none() && touch.faces.is_empty() {
                continue;
            }
            friction = self.tool_friction_solid(&blade.head, solid).max(friction);
            if let Some(r) = touch.rim
                && rim.is_none_or(|(d, ..)| r.distance < d)
            {
                rim = Some((
                    r.distance,
                    frame.world_dir(r.into),
                    frame.world_point(r.point),
                ));
            }
            faces.extend(
                (touch.faces.iter()).map(|f| (frame.world_point(f.point), frame.world_dir(f.away))),
            );
        }
        if rim.is_none() && faces.is_empty() {
            return None;
        }
        let radius = blade.disc.radius;
        let mut now = before.unwrap_or_default();
        now.friction = friction;
        let deep = rim.map_or(0.0, |(d, ..)| (radius - d - SLACK).max(0.0));
        now.met = match before {
            Some(p) => (p.met - EASE * DT).clamp(0.0, deep),
            None => deep,
        };
        now.sunk = 0.0;
        if now.saved > 0.0
            && let Some((solid, frame, disc)) = self.nearest_matter(blade, id)
            && let Some((_, into, _)) = rim
            && let Some(each) = self.work_per_depth(blade, solid, &disc, frame.local_dir(into))
        {
            now.sunk = (now.saved / each).min(BITE);
        }
        let turning = blade.speed.abs() * radius > 1e-3;
        let pressed = rim.is_some_and(|(d, ..)| d < radius + SLACK);
        if self.world.bodies[i].sleep.asleep {
            if !(turning && pressed) {
                return Some(now);
            }
            self.world.bodies[i].wake();
        }
        let rim_strut = rim
            .filter(|(_, into, _)| *into != DVec3::ZERO)
            .map(|(_, into, point)| (None, point, into, radius - now.sunk - now.met, now.rim));
        let held = 0.5 * blade.disc.thickness;
        #[allow(clippy::cast_precision_loss)] // a few points
        let each = 1.0 / faces.len().max(1) as f64;
        let face_struts = faces.into_iter().map(|(point, away)| {
            let arm = (point - blade.disc.centre).reject_from_normalized(blade.disc.axis);
            let arm = arm.length();
            let last = now.faces * each / arm.max(1e-3);
            (Some(arm), point, away, held, last)
        });
        for (arm, point, direction, rest, last) in rim_strut.into_iter().chain(face_struts) {
            let grip = friction * last;
            let strut = self.blade_strut(blade, i, (point, direction, rest), grip);
            self.mech.blades.struts.push((key, arm, strut));
        }
        Some(now)
    }

    /// One strut from `blade`'s centre to body `i`'s `point`, holding it `rest` off along
    /// `direction`, with a friction of at most `grip` (N) the way the disc slides past it.
    fn blade_strut(
        &self,
        blade: &Blade,
        i: usize,
        (point, direction, rest): (DVec3, DVec3, f64),
        grip: f64,
    ) -> Strut {
        let s = &self.world.bodies[i].structure;
        let node = super::mech_step::nearest_joint(&s.position, point);
        let arm = point - s.position[node];
        let centre = blade.disc.centre;
        let (b, at_b) = match blade.host {
            MountHost::Entity(e, n) => match self.index(EntityId(e)) {
                Some(j) if !self.world.bodies[j].structure.is_anchored() => {
                    let h = &self.world.bodies[j].structure;
                    let n = (n as usize).min(h.position.len() - 1);
                    let at = h.orientation[n].conjugate() * (centre - h.position[n]);
                    (Some((j, n)), at)
                }
                _ => (None, centre),
            },
            MountHost::World => (None, centre),
        };
        let mass = s.total_mass();
        let damping = 2.0 * mass * FIRM;
        let first = direction.any_orthonormal_vector();
        let axes = [first, direction.cross(first)];
        // (The disc slides past the point at the rim's speed less the point's own.)
        let past = blade.disc.axis.cross(point - centre) * blade.speed;
        let slip = past - (s.velocity[node] + s.angular_velocity[node].cross(arm));
        let slip = slip.reject_from_normalized(direction);
        let way = slip.normalize_or_zero();
        let most = axes.map(|axis| {
            let part = if way == DVec3::ZERO {
                1.0
            } else {
                axis.dot(way).abs()
            };
            [-grip * part, grip * part]
        });
        Strut {
            a: (i, node),
            at_a: s.orientation[node].conjugate() * arm,
            b,
            at_b,
            direction,
            rest,
            stiffness: mass * FIRM * FIRM,
            damping,
            most: HOLDS,
            fastest: f64::INFINITY,
            walk: (grip > 0.0).then_some(Walk {
                axes,
                speed: axes.map(|axis| axis.dot(past)),
                damping,
                most,
            }),
        }
    }

    /// After the step: what the blades were pressed with in it.
    pub(in crate::world) fn measure_blades(&mut self) {
        let struts = std::mem::take(&mut self.mech.blades.struts);
        let mut fresh = std::collections::BTreeMap::<(u32, EntityId), (f64, f64, f64)>::new();
        for (key, arm, strut) in &struts {
            if strut.a.0 >= self.world.bodies.len() {
                continue;
            }
            let over = strut.over(&self.world);
            let push = strut.force(strut.length(&self.world), -over.dot(strut.direction));
            let sum = fresh.entry(*key).or_default();
            match arm {
                Some(arm) => sum.1 += push * arm,
                None => {
                    sum.0 += push;
                    // Matter carried along with the rim is moved, not cut.
                    sum.2 = strut.walk.map_or(0.0, |w| {
                        let past = w.axes[0] * w.speed[0] + w.axes[1] * w.speed[1];
                        (over.dot(past) / past.length_squared().max(1e-12)).clamp(0.0, 1.0)
                    });
                }
            }
        }
        for (key, (rim, faces, carried)) in fresh {
            let Some(blade) = self.blade(key.0) else {
                continue;
            };
            if let Some(p) = self.mech.blades.press.get_mut(&key) {
                (p.rim, p.faces) = (rim, faces);
                let moment = rim * blade.disc.radius;
                p.share = if moment > 0.0 {
                    moment / (moment + faces) * (1.0 - carried)
                } else {
                    0.0
                };
            }
        }
    }
}
