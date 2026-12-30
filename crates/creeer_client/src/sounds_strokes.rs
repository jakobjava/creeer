//! A stroke's sound, mapped from what the bench knows to the synthesis (`creeer_audio::teeth`):
//! a toothed thing rasps in time with its teeth, an edge severs smoothly hissing and tearing.
//! The lead calls [`stroke`] where a stroke's quantities are known (the bench's stroke tick), and
//! stops the returned voice with its key when the stroke ends.

use creeer_audio::events::Body;
use creeer_audio::library::Library;
use creeer_audio::teeth::{Stroke, edged, toothed};
use creeer_audio::voice::VoiceSpec;
use creeer_math::glam::{DQuat, DVec3};

/// The lead calls [`stroke`] where a stroke's quantities are known; no caller yet (dead until then).
#[allow(dead_code)]
/// The stroke's sound: `speed` m/s along `along` at `at`, teeth `pitch` m apart (0 an edge) taking
/// a kerf `kerf` m wide, spending `force` N or `energy` J; the solid `material` rings as a box of
/// `half` about `centre` turned `turn` of `mass` kg (None its material's), and the tool's own body
/// `tool` (None if it does not ring) rings with a share of every tooth.
#[allow(clippy::too_many_arguments)]
pub fn stroke(
    lib: &Library,
    speed: f64,
    pitch: f64,
    kerf: f64,
    force: Option<f64>,
    energy: Option<f64>,
    material: &str,
    half: DVec3,
    (centre, turn): (DVec3, DQuat),
    mass: Option<f64>,
    tool: Option<Body<'_>>,
    (at, along): (DVec3, DVec3),
    key: u64,
    seed: u64,
) -> Option<VoiceSpec> {
    let Some(matter) = lib.matter(material) else {
        return None; // an unknown material is data error, never a silent default (law 2)
    };
    let solid = Body::boxed(matter, half, (centre, turn), mass);
    let s = Stroke {
        speed,
        spacing: pitch,
        force,
        energy,
        width: kerf.max(1e-6),
    };
    if pitch > 0.0 {
        Some(toothed(
            lib,
            &solid,
            tool.as_ref(),
            &s,
            (at, along),
            key,
            seed,
        ))
    } else {
        Some(edged(
            lib,
            &solid,
            tool.as_ref(),
            &s,
            (at, along),
            key,
            seed,
        ))
    }
}

/// The lead calls this where a fire's quantities are known; no caller yet (dead until then).
#[allow(dead_code)]
/// A fire's sound from what it gives off: `heat` W, its gas `flow` kg/s, its fuel `moisture`
/// (share of dry mass), heard from `at` under `key` (to stop or retune it); `flow` in kg/s derives
/// from bellows m3/s or the draught's m/s by the gas's density.
pub fn fire_sound(
    lib: &Library,
    heat: f64,
    flow: f64,
    moisture: f64,
    at: DVec3,
    key: u64,
) -> creeer_audio::voice::VoiceSpec {
    creeer_audio::fire::fire(lib, heat, flow, moisture, at, key)
}
