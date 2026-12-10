//! Calibrated constants for `super::plan_cut` (`docs/research/tool-work-calibration.md`,
//! ADR-0048). Every constant carries its unit; every value is pinned to a
//! source there. Nothing here is per-tool: species resistance enters only
//! through `across`, tool differences through energy, angle, length, radius.

/// Friction of wood on a polished steel wedge face (dimensionless): smooth
/// steel on wood slides at μ = 0.1–0.3, rough steel ≈0.7 (Koubek & Dedičová
/// 2014); 0.30 is ADR-0031's value, kept at the polished-axe end.
pub const WEDGE_FRICTION: f64 = 0.30;
/// Green spruce's across-grain strength (Pa), the reference species for the
/// specific energies below: Wood Handbook FPL-GTR-282 Table 5-3a (red
/// spruce standing in for Norway spruce; `spruce_green`, 1.8 MPa).
pub const SPRUCE_ACROSS_REF: f64 = 1.8e6;
/// Mean pressure (Pa) a wedge must exert to crush and sever fibres ahead of
/// it, as a ratio of the proportional-limit `across` stress
/// (dimensionless): `across` is where crushing *starts* (1.8 MPa in spruce);
/// the mean severing pressure is bounded by the green shear/tension-across
/// strengths, ≈5–9 MPa in spruce, hence ≈3.2× (≈5.8 MPa in spruce).
pub const SEVER_PRESSURE_RATIO: f64 = 3.2;
/// Fraction of a blow's supplied energy (dimensionless) that ends as
/// wedge-driving work; the rest is tool rebound, elastic energy in handle
/// and workpiece, sound and chip kinetic energy. Band 0.2–0.35; penetration
/// scales with its square root, so the band moves depth by only ±12%.
pub const BLOW_TRANSFER: f64 = 0.28;
/// Honed edge radius (m) the dullness law is normalised at: the catalogue
/// axe's ground edge (`data/tools.ron`, tip 10 µm).
pub const HONED_RADIUS: f64 = 1.0e-5;
/// Extra tangential resistance (dimensionless, added to μ) from fibres
/// splitting ahead of a honed edge (Franz Type I bite): with μ = 0.30 this
/// puts the glance-off threshold at ≈34° from the surface normal across
/// the grain, falling toward ≈21° as the edge dulls (research §6).
pub const BITE_ACROSS: f64 = 0.38;
/// Fraction of a cleaving blow's energy (dimensionless) that becomes new
/// fracture surface; the rest drives the wedge and face friction.
pub const FRACTURE_SHARE: f64 = 0.45;
/// Mode-I fracture energy along the grain in green spruce (J/m²) at the
/// reference `across`, scaled by species: initiation/early-R-curve values
/// are 100–300 J/m² (Gordon & Jeronimidis 1974; Smith et al. 2003), far
/// below the across-grain work of fracture (≈10⁴ J/m², pine 9,200 J/m²).
pub const CRACK_ENERGY_REF: f64 = 250.0;
/// Gross hand-sawing specific energy cross-grain in spruce (J/m³ of kerf
/// removed, return stroke included): measured cutting-stroke values are
/// 20–60 MJ/m³, gross human input 40–150 MJ/m³ (research §5).
pub const SAW_U_REF: f64 = 60.0e6;
/// Ripping along the grain costs this fraction (dimensionless) of the
/// cross-grain sawing energy (measured band 0.4–0.8: teeth wedge fibres
/// apart ahead of the cut).
pub const SAW_RIP_FACTOR: f64 = 0.65;
/// Boring specific energy as a multiple (dimensionless) of `across`
/// (J/m³): 8.3 × 1.8 MPa ≈ 15 MJ/m³ in spruce, the power-drilling band
/// (15–45 MJ/m³ softwood; hand-auger gross is higher).
pub const BORE_U_FACTOR: f64 = 8.3;
/// Brittle chip volume factor (dimensionless): a conchoidal chip's volume
/// scales as penetration³, and E ≈ factor × σ_c × p³ at the compressive
/// strength σ_c (Pa).
pub const CHIP_VOLUME_FACTOR: f64 = 0.22;

/// Dullness multiplier (dimensionless) on severing resistance: wood-cutting
/// force is linear in √edge-radius (McKenzie & Cowling 1971), so with the
/// honed radius as the intercept scale, m_r = (1 + √(r/r₀))/2 — 1 when
/// honed (10 µm), ≈2.1 at 100 µm, ≈5.5 at 1 mm.
pub fn edge_multiplier(radius_m: f64) -> f64 {
    0.5 * (1.0 + (radius_m.max(0.0) / HONED_RADIUS).sqrt())
}
