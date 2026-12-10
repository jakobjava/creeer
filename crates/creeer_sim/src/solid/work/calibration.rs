//! Constants for `super::plan_cut` (`docs/research/tool-work-calibration.md`,
//! ADR-0048). Every constant carries its unit. Values marked FITTED have no
//! direct measurement behind them: they were fitted to the target stated in
//! their comment (ADR-0048, "Measured and rejected"). Nothing here is
//! per-tool or per-species: species resistance enters only through the
//! workpiece's own `across` (Pa, from data), tool differences through
//! energy, angle, length and radius. No material value is hard-coded here
//! (LAWS law 2): the two specific energies are dimensionless multiples of
//! the struck material's `across`, so editing species data rescales them
//! through the material actually hit.

/// Friction of wood on a polished steel wedge face (dimensionless): smooth
/// steel on wood slides at μ = 0.1–0.3, rough steel ≈0.7 (Koubek & Dedičová
/// 2014); 0.30 is ADR-0031's value, kept at the polished-axe end.
pub const WEDGE_FRICTION: f64 = 0.30;
/// Mean pressure (Pa) a wedge must exert to crush and sever fibres ahead of
/// it, as a multiple of the workpiece's proportional-limit `across` stress
/// (dimensionless). `across` is where crushing *starts* (1.8 MPa in green
/// spruce); the mean severing pressure is bounded by green shear/tension
/// strengths (≈5–9 MPa in spruce). FITTED jointly with `BLOW_TRANSFER` (only
/// their ratio enters): fitted so a 241 J steel-axe blow penetrates
/// ≈15 mm into spruce (research §3 band 10–20 mm).
pub const SEVER_PRESSURE_RATIO: f64 = 3.2;
/// Fraction of a blow's supplied energy (dimensionless) that ends as
/// wedge-driving work; the rest is tool rebound, elastic energy in handle
/// and workpiece, sound and chip kinetic energy. FITTED jointly with
/// `SEVER_PRESSURE_RATIO` to the same ≈15 mm spruce target; the defensible
/// band 0.2–0.35 moves penetration by only ±12% (it enters under a sqrt).
pub const BLOW_TRANSFER: f64 = 0.28;
/// Honed edge radius (m) the dullness law is normalised at: the catalogue
/// axe's ground edge (`data/tools.ron`, tip 10 µm). A normalisation scale
/// for the √r law, not a material property.
pub const HONED_RADIUS: f64 = 1.0e-5;
/// Tangential bite resistance (dimensionless, added to μ) from fibres
/// splitting ahead of a honed edge across the grain (Franz Type I). FITTED
/// — no measured axe glance angle exists — to a near-tangential glance
/// threshold of ≈65° from the normal (tan65° − μ = 1.84), contiguous with
/// the bark-peel band (cosθ < 0.42): below it a honed blow bites (its
/// useful energy scaled by cos²θ), at it the blade skates. Falls as the
/// edge dulls (divided by `edge_multiplier`), so a dull edge glances
/// sooner (research §6, ADR-0048).
pub const BITE_ACROSS: f64 = 1.84;
/// With-grain bite (dimensionless): fibres split ahead of the edge more
/// readily along the grain, so a cleaving blow bites at steeper angles.
/// FITTED, same caveat, to a ≈70° threshold (tan70° − μ = 2.45).
pub const BITE_WITH_GRAIN: f64 = 2.45;
/// Fraction of a cleaving blow's energy (dimensionless) that becomes new
/// fracture surface; the rest drives the wedge and face friction. FITTED:
/// chosen so one full steel-axe blow cleaves a log-length split in spruce
/// (measured fracture work is only a few joules of a splitting blow in
/// `docs/research/tool-work-calibration.md` §5, so the share is dominated
/// by wedge/friction losses that were not separately measured).
pub const FRACTURE_SHARE: f64 = 0.45;
/// Along-grain Mode-I fracture energy per unit `across` (m):
/// G_Ic (J/m²) = `across` (Pa) × this. At green spruce's 1.8 MPa (data)
/// this gives 250 J/m², inside the measured initiation/early-R-curve
/// range 100–300 J/m² (Gordon & Jeronimidis 1974; Smith et al. 2003),
/// far below the across-grain work of fracture (≈10⁴ J/m²).
pub const CRACK_ENERGY_PER_ACROSS: f64 = 250.0 / 1.8e6;
/// Gross hand-sawing specific energy per unit `across` (dimensionless):
/// u_saw (J/m³) = this × `across` (Pa). At spruce's data `across` this is
/// 60 MJ/m³, inside the measured gross-input band 40–150 MJ/m³ for
/// hand/bow sawing cross-grain in softwood (research §5).
pub const SAW_U_PER_ACROSS: f64 = 100.0 / 3.0;
/// Ripping along the grain costs this fraction (dimensionless) of the
/// cross-grain sawing energy (measured band 0.4–0.8: teeth wedge fibres
/// apart ahead of the cut).
pub const SAW_RIP_FACTOR: f64 = 0.65;
/// Boring specific energy as a multiple (dimensionless) of `across`
/// (J/m³): 8.3 × 1.8 MPa ≈ 15 MJ/m³ in spruce, the power-drilling band
/// (15–45 MJ/m³ softwood; hand-auger gross is higher — see ADR-0048
/// Limits for why the power value was kept).
pub const BORE_U_FACTOR: f64 = 8.3;
/// Brittle chip depth factor (dimensionless): chip penetration
/// p = factor × (E/σ_c)^(1/3) (m), i.e. E ≈ 4.63·σ_c·p³ — a conchoidal
/// chip's volume scales as p³. This restores exactly the pre-0048
/// behaviour `0.6·(E/σ)^(1/3)` (reviewed inversion corrected; the
/// reciprocal form `p = (E/(0.22σ))^(1/3)` would be 2.76× deeper).
pub const CHIP_DEPTH_FACTOR: f64 = 0.6;

/// Dullness multiplier (dimensionless) on severing resistance: wood-cutting
/// force is linear in √edge-radius (McKenzie & Cowling 1971), so with the
/// honed radius as the intercept scale, m_r = (1 + √(r/r₀))/2 — 1 when
/// honed (10 µm), ≈2.1 at 100 µm, ≈5.5 at 1 mm.
pub fn edge_multiplier(radius_m: f64) -> f64 {
    0.5 * (1.0 + (radius_m.max(0.0) / HONED_RADIUS).sqrt())
}
