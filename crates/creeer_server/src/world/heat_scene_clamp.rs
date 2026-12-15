//! The clamp segment of the G3.2 fire play scene (step 8): stack,
//! cover, vent, seal, cool, open (step-4 pile restated; sources in
//! `heat_scene.rs`). Split from `heat_scene.rs` for the 400-line
//! limit.

use super::{AMBIENT_K, AMBIENT_PA, ClampOutcome};
use creeer_math::glam::DVec3;
use creeer_sim::enclosure::{
    CoverPiece, EnclosureRegistry, EnclosureSpec, StackLump, VentOpening, measure_coverage,
};
use creeer_sim::fuel::{FuelLump, equiv_radius};
use creeer_sim::heat_state::SolidHeat;
use creeer_sim::items::kit::Densities;
use std::time::Instant;

// --- The clamp (step-4 pile restated; enclosure_tests values) ---

/// Pile lumps (kg dry each) and count: 18 kg of spruce, 3x3x2.
const PILE_LUMP_KG: f64 = 1.0;
const PILE_N: usize = 18;
/// Air-dry moisture (kg water / kg dry, the research 2.8.3 charge).
const AIR_DRY_MOISTURE: f64 = 0.15;
/// Lit start (K): the front's stated kindling state (step 4's sweep).
const CLAMP_T0_K: f64 = 425.0 + 273.15;
/// Vented burn then sealed cook (s of bench time, stepped at 1 s).
/// Six hours vented (the front working under draft, smoke paling)
/// before the seal: the tending the research band's realistic
/// outcome assumes (some charge pays for the heat-up as burn loss;
/// step 4's sweep arms ran six hours for the same reason).
pub(super) const VENT_STEPS: usize = 21600;
pub(super) const SEAL_STEPS: usize = 10800;
/// Sealed cooling steps (1 s each) and the open read-out window,
/// from the measured bed decay (fix round 1): seal-end bed 254 degC,
/// after 1 h sealed 209 degC, after the 10 min open window 175 degC
/// with char unchanged (4.868 kg) — at those temperatures open-air
/// oxidation over the read-out is negligible, so 1 h is the stated
/// cool (the research's 4-12 h cooling approaches ambient slowly
/// past this point; the bench reports the final bed temperature).
pub(super) const COOL_STEPS: usize = 3600;
pub(super) const OPEN_STEPS: usize = 600;
/// Uncovered share while vented (step 4's mid arm, 10 %).
const VENT_UNCOVERED: f64 = 0.10;

fn lump_radius() -> f64 {
    equiv_radius(PILE_LUMP_KG, 420.0)
}

fn pile_centres() -> Vec<DVec3> {
    let r = lump_radius();
    let mut v = Vec::new();
    for layer in 0..2 {
        for ix in -1..=1 {
            for iz in -1..=1 {
                v.push(DVec3::new(
                    ix as f64 * 2.0 * r,
                    r + layer as f64 * 2.0 * r,
                    iz as f64 * 2.0 * r,
                ));
            }
        }
    }
    v
}

/// The stacked charge: 1 kg dry lumps (water on top) at the lit
/// start, bottom layer on the ground plate (non-fuel support).
fn virgin_pile(d: &Densities) -> Vec<StackLump> {
    let material = d.material("spruce_c24").expect("spruce row");
    let heat = SolidHeat {
        surface_k: CLAMP_T0_K,
        core_k: CLAMP_T0_K,
        moisture_dry: AIR_DRY_MOISTURE,
        charred: 0.0,
    };
    let r = lump_radius();
    pile_centres()
        .into_iter()
        .enumerate()
        .map(|(i, centre)| StackLump {
            centre,
            lump: FuelLump::new(PILE_LUMP_KG * (1.0 + AIR_DRY_MOISTURE), &heat, material, r),
            radius_m: r,
            on_nonfuel_support: i < 9,
        })
        .collect()
}

/// Shell radius giving (nearest) the target uncovered share, by the
/// registry's own sample measurement (step 4's calibrated knob: one
/// earth shell banked up the pile sides, sunk 0.55 m below centre).
fn shell_for_uncovered(target: f64) -> CoverPiece {
    let centres = pile_centres();
    let radii = vec![lump_radius(); centres.len()];
    let centre = DVec3::new(0.0, -0.55, 0.0);
    if target <= 0.0 {
        return CoverPiece {
            centre,
            radius_m: 1.2,
        };
    }
    let frac = |radius: f64| {
        measure_coverage(
            &centres,
            &radii,
            &[CoverPiece {
                centre,
                radius_m: radius,
            }],
        )
        .0
        .uncovered_fraction
    };
    let (mut lo, mut hi) = (0.3f64, 1.2f64);
    let mut best = (f64::INFINITY, 0.6);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        let f = frac(mid);
        if (f - target).abs() < best.0 {
            best = ((f - target).abs(), mid);
        }
        if f > target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    CoverPiece {
        centre,
        radius_m: best.1,
    }
}

/// One rebuild spec over `lumps` (the tending events: cover banked,
/// vents stated open or sealed shut). `sealed` states no vents and a
/// full shell; otherwise the step-4 vent set (two base inlets, one
/// top outlet, Cd 0.6 sharp holes) over the calibrated partial shell.
fn pile_spec(d: &Densities, lumps: Vec<StackLump>, sealed: bool) -> EnclosureSpec {
    let material = d.material("spruce_c24").expect("spruce row");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let (inlet_vents, outlet_vents, cover) = if sealed {
        (Vec::new(), Vec::new(), vec![shell_for_uncovered(0.0)])
    } else {
        (
            vec![
                VentOpening {
                    centre: DVec3::new(-0.15, 0.03, 0.22),
                    radius_m: 0.015,
                    discharge_coeff: 0.6,
                },
                VentOpening {
                    centre: DVec3::new(0.15, 0.03, 0.22),
                    radius_m: 0.015,
                    discharge_coeff: 0.6,
                },
            ],
            vec![VentOpening {
                centre: DVec3::new(0.0, 0.42, 0.0),
                radius_m: 0.045,
                discharge_coeff: 0.6,
            }],
            vec![shell_for_uncovered(VENT_UNCOVERED)],
        )
    };
    EnclosureSpec {
        lumps,
        cover,
        inlet_vents,
        outlet_vents,
        cover_thickness_m: 0.15,
        cover_conductivity_w_per_m_k: 0.6,
        ambient_k: AMBIENT_K,
        pressure_pa: AMBIENT_PA,
        oxygen_mole_fraction: 0.21,
        reaction,
        emissivity: material.emissivity,
        walls: Vec::new(),
    }
}

/// (char, virgin, ash) kg summed over the clamp's lumps.
fn clamp_totals(reg: &EnclosureRegistry) -> (f64, f64, f64) {
    let h = &reg.enclosures()[0].hearth();
    (
        h.lumps.iter().map(|x| x.lump.char_kg()).sum(),
        h.lumps.iter().map(|x| x.lump.virgin_kg()).sum(),
        h.lumps.iter().map(|x| x.lump.ash_kg()).sum(),
    )
}

/// The clamp's lumps as stack lumps now (the seal/open rebuilds carry
/// the reacting state, as a player's patching preserves the pile).
fn current_pile(reg: &EnclosureRegistry) -> Vec<StackLump> {
    let h = &reg.enclosures()[0].hearth();
    h.lumps
        .iter()
        .enumerate()
        .map(|(i, hl)| StackLump {
            centre: pile_centres()[i],
            lump: hl.lump.clone(),
            radius_m: hl.radius_m,
            on_nonfuel_support: i < 9,
        })
        .collect()
}

/// The clamp segment: vented burn, then sealed cook (the rebuild
/// carries the reacting lump states, as patching a real clamp
/// preserves the pile), then cool sealed, then open vented as the
/// bench read-out window, and read the yield. Returns the outcomes
/// and every 1 s island step's wall time (ms).
pub(super) fn run_clamp(d: &Densities) -> (ClampOutcome, Vec<f64>) {
    let mut tick_ms: Vec<f64> = Vec::new();
    let mut reg = EnclosureRegistry::default();
    assert_eq!(reg.rebuild(pile_spec(d, virgin_pile(d), false)), 1);
    let mut clamp_peak = f64::MIN;
    for _ in 0..VENT_STEPS {
        let t0 = Instant::now();
        let out = reg.step(1.0);
        clamp_peak = clamp_peak.max(out[0].hearth.bed_temperature_k);
        tick_ms.push(t0.elapsed().as_secs_f64() * 1e3);
    }
    let seal_lumps = current_pile(&reg);
    assert_eq!(reg.rebuild(pile_spec(d, seal_lumps, true)), 1);
    for _ in 0..SEAL_STEPS {
        let t0 = Instant::now();
        let out = reg.step(1.0);
        clamp_peak = clamp_peak.max(out[0].hearth.bed_temperature_k);
        tick_ms.push(t0.elapsed().as_secs_f64() * 1e3);
    }
    // COOL: the sealed build kept, stepped while the bed decays
    // (measured decay in the fix-round note below; COOL_STEPS).
    for _ in 0..COOL_STEPS {
        let t0 = Instant::now();
        let out = reg.step(1.0);
        clamp_peak = clamp_peak.max(out[0].hearth.bed_temperature_k);
        tick_ms.push(t0.elapsed().as_secs_f64() * 1e3);
    }
    // OPEN: cover off, vents open, stepped as the read-out window
    // before totals are read (hot char meets air for OPEN_STEPS).
    let open_lumps = current_pile(&reg);
    assert_eq!(reg.rebuild(pile_spec(d, open_lumps, false)), 1);
    for _ in 0..OPEN_STEPS {
        let t0 = Instant::now();
        let out = reg.step(1.0);
        clamp_peak = clamp_peak.max(out[0].hearth.bed_temperature_k);
        tick_ms.push(t0.elapsed().as_secs_f64() * 1e3);
    }
    let final_bed_c = reg.enclosures()[0].hearth().bed_temperature_k() - 273.15;
    let (char_kg, virgin_kg, ash_kg) = clamp_totals(&reg);
    #[allow(clippy::cast_precision_loss)] // 18 lumps of 1 kg
    let dry0 = PILE_N as f64 * PILE_LUMP_KG;
    (
        ClampOutcome {
            char_kg,
            virgin_kg,
            ash_kg,
            peak_bed_c: clamp_peak - 273.15,
            dry_kg: dry0,
            wet_kg: dry0 * (1.0 + AIR_DRY_MOISTURE),
            final_bed_c,
        },
        tick_ms,
    )
}
