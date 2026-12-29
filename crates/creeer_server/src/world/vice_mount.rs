//! A vice put together on a bench (`vice.rs`): its jaw and its screws, bodies as any others.

use super::*;
use creeer_math::glam::DMat3;
use creeer_sim::items::{Assembly, Form, Item, Part, Piece};

impl ServerWorld {
    /// Puts a vice of `measures` on `host`, its mouth at `at` (the middle of an edge's top), with
    /// `out` the way from the edge to the jaw.
    pub(crate) fn mount_vice(
        &mut self,
        host: EntityId,
        measures: &Measures,
        (at, out): (DVec3, DVec3),
    ) -> Result<EntityId, String> {
        let up = at.normalize();
        let out = out.reject_from(up).try_normalize().ok_or("no way out")?;
        let turn = DQuat::from_mat3(&DMat3::from_cols(up.cross(out), up, out)).normalize();
        let host = (host, self.part_near(host, at).ok_or("no such bench")?);
        let bench = self.node_pose(host).ok_or("no such bench")?;
        let densities = self.items.densities.clone().ok_or("no materials")?;
        let piece = |material: &str, form: Form| {
            let rho = densities.of(material).ok_or("no such material")?;
            Ok::<_, String>(Piece::solid(material, rho, form))
        };
        let m = measures;
        let jaw = Item::Piece(
            piece(&m.jaw_material, Form::Block { size: m.jaw })?,
            Vec::new(),
        );
        let (radius, length) = (m.screws.radius, m.screw_length());
        let screw = piece(&m.screw_material, Form::Rod { radius, length })?;
        let bar = piece(
            &m.jaw_material,
            Form::Rod {
                radius: m.handles.0,
                length: m.handles.1,
            },
        )?;
        let part = |piece: &Piece, at: DVec3, turn: DQuat| Part {
            piece: piece.clone(),
            at,
            turn,
        };
        // (The rod along its own x; the bar across its outer end, hanging down.)
        let screw = Item::Made(Box::new(Assembly {
            parts: vec![
                part(&screw, DVec3::ZERO, DQuat::IDENTITY),
                part(
                    &bar,
                    DVec3::X * (0.5 * length - radius),
                    DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2),
                ),
            ],
            bindings: Vec::new(),
            hold: f64::MAX,
        }));
        let parts: Vec<EntityId> = [jaw, screw.clone(), screw]
            .into_iter()
            .map(|item| self.add_item(item, at, false))
            .collect();
        let jaw = parts[0];
        let vice = Vice {
            host,
            mouth: bench.inverse() * (Frame64::new(at, turn)),
            measures: m.clone(),
            parts,
            open: m.opens,
            holds: Vec::new(),
            grips: 0.0,
            seen: None,
        };
        for id in &vice.parts {
            self.grips(&vice, *id);
        }
        self.vices.push(vice);
        self.vices_before();
        Ok(jaw)
    }

    /// The node of body `id` nearest to `at`.
    fn part_near(&self, id: EntityId, at: DVec3) -> Option<usize> {
        let s = &self.world.bodies[self.index(id)?].structure;
        let off = |k: &usize| (s.position[*k] - at).length_squared();
        (0..s.position.len()).min_by(|a, b| off(a).total_cmp(&off(b)))
    }
}
