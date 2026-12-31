//! A fire (ADR-0037 addendum): one synthesis from what it gives off — the heat, its gas flow and
//! its fuel's moisture — never by the fire's kind. Its low roar is the burning gas's rumble, its
//! hiss the air it draws, its crackle moisture popping in the fuel.

use crate::acoustic::pressure;
use crate::library::Library;
use crate::voice::{Bus, Excite, VoiceSpec};
use creeer_math::glam::DVec3;

/// A fire giving `heat` W, drawing `flow` kg/s of gas, its fuel `moisture` (a share of dry mass),
/// heard from `at`.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::cast_possible_truncation)] // Pa, s, Hz and counts as f32
pub fn fire(lib: &Library, heat: f64, flow: f64, moisture: f64, at: DVec3, key: u64) -> VoiceSpec {
    let f = lib.fire;
    let share = (heat / f.kw).sqrt().clamp(0.0, f.heat_clamp);
    let flow_share = (flow / f.flow_ref).clamp(0.0, f.flow_clamp);
    let hiss = (f.hiss * (1.0 + 3.0 * flow_share)).min(crate::modes::HIGHEST);
    let level = pressure(f.level) * share;
    VoiceSpec {
        at,
        bus: Bus::Ambience,
        key,
        modes: Default::default(),
        click: crate::voice::Click {
            gain: f.pop_gain as f32,
            contact: f.pop_contact as f32,
            corner: f.pop_corner as f32,
            baffled: false,
        },
        excite: Excite::Fire {
            heat: heat as f32,
            flow: flow_share as f32,
            moisture: moisture.clamp(0.0, f.moisture_clamp) as f32,
            hiss: hiss as f32,
            roar: f.roar as f32,
            roar_f: f.roar_f as f32,
            hiss_f: f.hiss_f as f32,
            crackle: f.crackle as f32,
        },
        peak: level as f32,
        seed: key,
    }
}

#[cfg(test)]
#[path = "fire_tests.rs"]
mod tests;
