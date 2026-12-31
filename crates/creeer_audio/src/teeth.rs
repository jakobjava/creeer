//! A toothed or edged thing working a solid (ADR-0037, addendum): one synthesis from the stroke's
//! physical quantities, never by the name of the tool. A toothed thing's teeth pass
//! `speed / spacing` times a second, each carrying the stroke's force over its period; an edge
//! severs smoothly, hissing at the roughness it reads at speed, tearing shavings away as bursts
//! of micro-fractures. Both ring the solid at its own modes (its material's resonance and
//! damping) and the tool's own body where it has one (a file rings with its own body).

use crate::acoustic::click;
use crate::events::Body;
use crate::library::{Library, Matter};
use crate::voice::{Bus, Click, Excite, VoiceSpec};
use creeer_math::glam::DVec3;

/// A stroke: what the physics knows of a toothed or edged thing working a solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// How fast it moves along the cut (m/s).
    pub speed: f64,
    /// The teeth's spacing along it (m); 0 for an edge, which severs smoothly.
    pub spacing: f64,
    /// The force it spends (N), or the energy of the stroke (J) instead.
    pub force: Option<f64>,
    pub energy: Option<f64>,
    /// The cut's width (m): how much matter each tooth or edge meets.
    pub width: f64,
}

impl Stroke {
    /// The stroke's force: given, or its energy over the reference stroke length.
    pub fn force_of(&self, len: f64) -> f64 {
        self.force
            .unwrap_or_else(|| self.energy.unwrap_or(0.0) / len.max(1e-6))
    }
}

/// The vibration share of a severance: what the physics does not know, an estimate (the material's
/// own crack's share of a break, the same kind of event).
fn vibration(m: &Matter) -> f64 {
    m.crack.vibration.clamp(0.0, 1.0)
}

/// The impulse one tooth carries: the force sustained over its period, or, by energy, what the
/// stroke's vibration share gives a tooth of the solid's effective mass (J = sqrt(2·m·E)).
fn tooth_impulse(s: &Stroke, solid: &Body<'_>, rate: f64, len: f64) -> f64 {
    if rate <= 0.0 {
        return 0.0; // no tooth passes: nothing to carry
    }
    if let Some(e) = s.energy {
        let teeth = (len / s.spacing.max(1e-6)).ceil().max(1.0);
        let per = e * vibration(solid.matter) / teeth;
        let m = solid.mass.max(1e-6);
        (2.0 * m * per).sqrt()
    } else {
        s.force_of(len) / rate
    }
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
    let tooth = tooth_impulse(s, solid, rate, lib.strokes.len);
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
    let width = (s.width.max(1e-6) / st.wref).sqrt();
    modes.scale(width);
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

/// An edge severing `solid` smoothly at `at` along `along`: it hisses at the roughness it reads at
/// speed, and shavings tear away as bursts of micro-fractures through the solid's own modes.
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
    // Its severance power is the force times the speed: at rest it severs nothing (silence).
    let force = s.force_of(st.len) * s.speed.max(0.0).sqrt();
    let corner = (s.speed / st.rough).clamp(st.corner_lo, st.corner_hi);
    let band = ((corner - st.corner_lo) / corner).clamp(0.0, 1.0);
    let tear_rate = st.tear_per * s.speed * s.width.max(1e-6);
    // The solid rung by its own severance noise, along the cut; tears carry its force between
    // them through the solid's modes.
    let tau = st.contact;
    let mut modes = solid.modes(at, along, tau);
    if let Some(t) = tool {
        let across = along.any_orthonormal_vector();
        modes.extend(&t.modes(at, across * st.tool_share, tau));
    }
    let width = (s.width.max(1e-6) / st.wref).sqrt();
    modes.scale(width);
    let m = solid.matter.crack;
    let excite = Excite::Sever {
        force: force as f32,
        corner: corner as f32,
        tear_rate: tear_rate as f32,
        tear_level: (force / tear_rate.max(1e-3)) as f32,
        exponent: m.exponent as f32,
    };
    let (gain, corner_click) = click(s.width.max(1e-3) * 0.5);
    let click = Click {
        gain: (gain * force / solid.mass.max(1e-6) * st.click_share) as f32,
        contact: tau as f32,
        corner: corner_click as f32,
        baffled: false,
    };
    VoiceSpec {
        at,
        bus: Bus::Effects,
        key,
        modes,
        click,
        excite,
        // The rub calibration (happenings): the contact's fluctuation at a hundredth of the force.
        peak: (modes.peak() * force * 0.01 * band + click.reach() as f64 * force) as f32,
        seed,
    }
}

#[cfg(test)]
#[path = "teeth_tests.rs"]
mod tests;
