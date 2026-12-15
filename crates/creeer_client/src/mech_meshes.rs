//! Lazy GPU mesh cache for extruded and revolved 3D mechanical parts (G3.1, ADR-0045).

use creeer_net::message::{MechPartView, MechSpec};
use creeer_render::extrude;
use creeer_render::{MeshArena, MeshId};
use std::collections::BTreeMap;

/// Whether this gear part is drawn from its solid's cells (by `solid_view`
/// at the driven pose) rather than the analytic contour: a measured gear
/// whose cells this client holds. Kit gears (creative/test spawns) and
/// measured gears whose cells have not arrived draw analytically.
pub(crate) fn gear_drawn_from_cells(
    p: &MechPartView,
    solid_ids: &std::collections::BTreeSet<u32>,
) -> bool {
    matches!(p.spec, MechSpec::Gear { .. })
        && p.measured_solid.is_some_and(|e| solid_ids.contains(&e.0))
}

/// Cache key quantized to millimetres so matching standard parts share one GPU mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Gear { teeth: u16, radius_mm: u16 },
    Pulley { radius_mm: u16 },
    Saw { radius_mm: u16 },
    Cam { lift_mm: u16 },
}

/// On-demand cache of real extruded 3D meshes registered in a [`MeshArena`].
#[derive(Debug, Default)]
pub struct MechMeshes {
    cache: BTreeMap<Key, MeshId>,
}

impl MechMeshes {
    /// Solid toothed spur gear mesh (`pitch_radius` in m, `teeth` count, extruded along `±Y`).
    pub fn gear(&mut self, arena: &mut MeshArena, radius: f64, teeth: u16) -> MeshId {
        let teeth = teeth.clamp(6, 64);
        let key = Key::Gear {
            teeth,
            radius_mm: mm(radius),
        };
        *self.cache.entry(key).or_insert_with(|| {
            #[allow(clippy::cast_possible_truncation)]
            let r = radius as f32;
            let bore = (r * 0.24).clamp(0.024, 0.075);
            let contour = extrude::spur_gear_contour(r, teeth);
            arena.add(&extrude::extrude_polygon(&contour, bore, 0.026))
        })
    }

    /// Revolved solid grooved pulley mesh (`radius` in m, axis `±Y`).
    pub fn pulley(&mut self, arena: &mut MeshArena, radius: f64) -> MeshId {
        let key = Key::Pulley {
            radius_mm: mm(radius),
        };
        *self.cache.entry(key).or_insert_with(|| {
            #[allow(clippy::cast_possible_truncation)]
            let r = radius as f32;
            let bore = (r * 0.24).clamp(0.024, 0.065);
            arena.add(&extrude::grooved_pulley(r, 0.072, bore, 28))
        })
    }

    /// Solid toothed circular saw blade mesh (`radius` in m, axis `±Y`).
    pub fn saw(&mut self, arena: &mut MeshArena, radius: f64) -> MeshId {
        let key = Key::Saw {
            radius_mm: mm(radius),
        };
        *self.cache.entry(key).or_insert_with(|| {
            #[allow(clippy::cast_possible_truncation)]
            let r = radius as f32;
            let bore = (r * 0.16).clamp(0.022, 0.055);
            let contour = extrude::saw_blade_contour(r, 32);
            arena.add(&extrude::extrude_polygon(&contour, bore, 0.005))
        })
    }

    /// Solid eccentric drop-cam lobe mesh (`lift` in m, axis `±Y`).
    pub fn cam(&mut self, arena: &mut MeshArena, lift: f64) -> MeshId {
        let key = Key::Cam { lift_mm: mm(lift) };
        *self.cache.entry(key).or_insert_with(|| {
            #[allow(clippy::cast_possible_truncation)]
            let lift_r = (lift as f32 * 0.34).clamp(0.05, 0.16);
            let base_r = 0.085_f32;
            // Mirror Y so advancing +angle smoothly ramps the lobe up to the drop step.
            let mut contour = extrude::cam_lobe_contour(base_r, lift_r, 36);
            for p in &mut contour {
                p[1] = -p[1];
            }
            arena.add(&extrude::extrude_polygon(&contour, 0.042, 0.032))
        })
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn mm(m: f64) -> u16 {
    (m.clamp(0.01, 5.0) * 1000.0).round() as u16
}
