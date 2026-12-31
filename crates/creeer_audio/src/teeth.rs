//! A toothed or edged thing working a solid (ADR-0037, addendum): one synthesis from the stroke's
//! physical quantities, never by the name of the tool. A toothed thing's teeth pass
//! `speed / spacing` times a second, each with the work the hand does over its spacing; an edge
//! severs smoothly: little tears of power-law energies, close together, and a hiss at the roughness
//! it reads at speed. Both ring the solid at its own modes (its material's resonance and damping) and
//! the tool's own body where it has one. All that sounds is a share of the work done: how wide the cut
//! is changes nothing, the hand's force being the same.

use crate::acoustic::click;
use crate::events::Body;
use crate::library::{Library, Matter};
use crate::voice::{Bus, Click, Excite, VoiceSpec};
use creeer_math::det;
use creeer_math::glam::DVec3;

/// How many times the least a tear's energy is at most (`voice_drive.rs`).
pub(crate) const TEARS_UP_TO: f32 = 1000.0;

/// A stroke: what the physics knows of a toothed or edged thing working a solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// How fast it moves along the cut (m/s).
    pub speed: f64,
    /// The teeth's spacing along it (m); 0 for an edge, which severs smoothly.
    pub spacing: f64,
    /// The force spent on it (N).
    pub force: f64,
    /// The cut's width (m): as large a patch of the solid is what its hiss comes from.
    pub width: f64,
}

/// The vibration share of a severance: what the physics does not know, an estimate (the material's
/// own crack's share of a break, the same kind of event).
fn vibration(m: &Matter) -> f64 {
    m.crack.vibration.clamp(0.0, 1.0)
}

/// The impulse one tooth carries (N·s): of the work the hand does from one tooth to the next, the
/// share that shakes the solid (E = J²/2m). The same however fast they pass, so a faster stroke is
/// louder by its more teeth.
fn tooth_impulse(s: &Stroke, solid: &Body<'_>) -> f64 {
    let work = s.force.max(0.0) * s.spacing.max(0.0);
    (2.0 * solid.mass.max(1e-6) * work * vibration(solid.matter)).sqrt()
}

/// A toothed thing working `solid` at `at` along `along`: its teeth pass `rate` times a second,
/// each carrying `tooth` N·s, ringing the solid and, where it has one, the tool's own body.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::cast_possible_truncation)] // Pa, s, Hz and counts as f32
pub fn toothed(
    lib: &Library,
    solid: &Body<'_>,
    tool: Option<&Body<'_>>,
    s: &Stroke,
    (at, along): (DVec3, DVec3),
    key: u64,
    seed: u64,
) -> VoiceSpec {
    let st = &lib.strokes;
    let rate = (s.speed / s.spacing.max(1e-9)).max(0.0);
    let tooth = tooth_impulse(s, solid);
    let tau = st.contact;
    // The solid rung by one tooth's impulse along the cut, at its own modes.
    let mut modes = solid.modes(at, along * tooth, tau);
    if let Some(t) = tool {
        // The tool's own body rings with a share of every tooth's impulse, across its teeth.
        let across = along.any_orthonormal_vector();
        modes.extend(&t.modes(at, across * tooth * st.tool_share, tau));
    }
    let (gain, corner) = click(solid.curvature().max(1e-3));
    let click = Click {
        gain: (gain * tooth / solid.mass.max(1e-6) * st.click_share) as f32,
        contact: tau as f32,
        corner: corner as f32,
        baffled: false,
    };
    let excite = Excite::Teeth {
        rate: rate as f32,
        jitter: st.jitter as f32,
        tooth: tooth as f32,
        first_tooth: st.first_tooth as f32,
    };
    VoiceSpec {
        at,
        bus: Bus::Effects,
        key,
        modes,
        click,
        excite,
        peak: modes.peak() as f32 + click.reach(),
        seed,
    }
}

/// The mean of [`crate::rng::Rng::power_law`] up to `most`, which its energies are shared out by.
fn mean_of_law(exponent: f64, most: f64) -> f64 {
    let left = 2.0 - exponent;
    let tail = det::exp(left * det::ln(most));
    if left.abs() < 1e-6 {
        return 1.0 + det::ln(most);
    }
    (exponent - 1.0) / left * (tail - 1.0) + tail
}

/// An edge severing `solid` smoothly at `at` along `along`: tears `tear` apart, which have the share
/// `smooth` of what so much work torn by teeth would shake the solid with, and the hiss of the edge.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::cast_possible_truncation)] // Pa, s, Hz and counts as f32
pub fn edged(
    lib: &Library,
    solid: &Body<'_>,
    tool: Option<&Body<'_>>,
    s: &Stroke,
    (at, along): (DVec3, DVec3),
    key: u64,
    seed: u64,
) -> VoiceSpec {
    let st = &lib.strokes;
    let speed = s.speed.max(0.0);
    // The force's fluctuation; its power goes with the speed, at rest it severs nothing (silence).
    let force = st.smooth * s.force.max(0.0) * speed.sqrt();
    let corner = (speed / st.rough).clamp(st.corner_lo, st.corner_hi);
    let crack = solid.matter.crack;
    let torn = Stroke {
        spacing: st.tear,
        force: s.force * st.smooth,
        ..*s
    };
    let mean = mean_of_law(crack.exponent, f64::from(TEARS_UP_TO));
    let tear = tooth_impulse(&torn, solid) / mean.sqrt();
    let tau = st.contact;
    let mut modes = solid.modes(at, along, tau);
    // (Pushes as slow as the roughness goes by ring it as a contact that long does.)
    let rings = solid.modes(at, along, 1.0 / (std::f64::consts::PI * corner));
    if let Some(t) = tool {
        let across = along.any_orthonormal_vector();
        modes.extend(&t.modes(at, across * st.tool_share, tau));
    }
    let excite = Excite::Sever {
        force: force as f32,
        corner: corner as f32,
        tear_rate: (speed / st.tear) as f32,
        tear_level: tear as f32,
        exponent: crack.exponent as f32,
    };
    let (gain, corner_click) = click(s.width.clamp(1e-3, 0.02) * 0.5);
    let click = Click {
        gain: (gain / solid.mass.max(1e-6) * st.click_share) as f32,
        contact: tau as f32,
        corner: corner_click as f32,
        baffled: false,
    };
    let loud = if force > 0.0 { mean.sqrt() * tear } else { 0.0 };
    VoiceSpec {
        at,
        bus: Bus::Effects,
        key,
        modes,
        click,
        excite,
        // The rub calibration (happenings): the contact's fluctuation at a hundredth of the force.
        peak: (rings.peak() * (force * 0.01 + 3.0 * loud)) as f32 + click.reach() * force as f32,
        seed,
    }
}

#[cfg(test)]
#[path = "teeth_tests.rs"]
mod tests;
