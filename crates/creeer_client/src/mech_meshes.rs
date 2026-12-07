//! Lazy GPU mesh cache for extruded and revolved 3D mechanical parts (G3.1, ADR-0045),
//! including custom player-carved wooden silhouettes from the close-up carving jig.

use crate::carve_ui::CarvedPart;
use creeer_render::extrude;
use creeer_render::{MeshArena, MeshId};
use std::collections::BTreeMap;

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
    /// Custom hand-carved meshes bound to `(axle_id, along_mm)` slots on shafts.
    carved_slots: BTreeMap<(u32, i32), MeshId>,
    /// Pending carved parts waiting to be uploaded into `MeshArena` on the next render frame.
    pending_uploads: Vec<((u32, i32), CarvedPart)>,
}

impl MechMeshes {
    /// Queues a player-carved part's exact 2D silhouette to be extruded and bound to `(axle, along)`.
    pub fn bind_carved(&mut self, axle: u32, along: f64, part: CarvedPart) {
        self.pending_uploads.push(((axle, signed_mm(along)), part));
    }

    /// Uploads any freshly mounted carved parts into `arena` before drawing the frame.
    pub fn flush_carved(&mut self, arena: &mut MeshArena) {
        for (slot, part) in self.pending_uploads.drain(..) {
            #[allow(clippy::cast_possible_truncation)]
            let bore = part.bore_radius as f32;
            #[allow(clippy::cast_possible_truncation)]
            let half_t = (0.5 * part.thickness) as f32;
            let mesh = extrude::extrude_polygon(&part.contour, bore, half_t);
            let id = arena.add(&mesh);
            self.carved_slots.insert(slot, id);
        }
    }

    /// Looks up a player-carved custom 3D mesh bound near `(axle, along)` (within 35 mm).
    pub fn carved_at(&self, axle: u32, along: f64) -> Option<MeshId> {
        let target = signed_mm(along);
        self.carved_slots
            .iter()
            .filter(|&(&(a, off), _)| a == axle && (off - target).abs() <= 35)
            .min_by_key(|&(&(_, off), _)| (off - target).abs())
            .map(|(_, &id)| id)
    }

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

#[allow(clippy::cast_possible_truncation)]
fn signed_mm(m: f64) -> i32 {
    (m.clamp(-20.0, 20.0) * 1000.0).round() as i32
}
