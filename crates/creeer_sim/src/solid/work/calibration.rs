//! Process constants for `super::plan_cut` (`docs/research/tool-work-calibration.md`,
//! ADR-0048). Every constant carries its unit. Values marked FITTED have no
//! direct measurement behind them: they were fitted to the target stated in
//! their comment (ADR-0048, "Measured and rejected"). Nothing here is
//! per-tool or per-species, and no material value is hard-coded here (LAWS
//! law 2): every workpiece number — across-grain strength, splitting fracture
//! energy, sawing/boring specific energies, edge-pair friction — now comes
//! from the struck material's `MatterLaw` in pack data. What remains is the
//! wedge-driving process itself: how a blow's energy transfers, how a honed
//! edge bites before it skates, and how a conchoidal chip's volume scales.

/// Mean pressure (Pa) a wedge must exert to crush and sever fibres ahead of
/// it, as a multiple of the workpiece's proportional-limit across-grain
/// strength from its law (dimensionless). `across` is where crushing *starts*
/// (1.8 MPa in green spruce); the mean severing pressure is bounded by green
/// shear/tension strengths (≈5–9 MPa in spruce). FITTED jointly with
/// `BLOW_TRANSFER` (only their ratio enters): fitted so a 241 J steel-axe
/// blow penetrates ≈15 mm into spruce (research §3 band 10–20 mm).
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
/// Tangential bite resistance (dimensionless, added to the pair friction)
/// from fibres splitting ahead of a honed edge across the grain (Franz
/// Type I). FITTED — no measured axe glance angle exists — to a
/// near-tangential glance threshold of ≈65° from the normal
/// (tan65° − μ = 1.84 at the then wedge friction 0.30), contiguous with the
/// bark-peel band (cosθ < 0.42): below it a honed blow bites (its useful
/// energy scaled by cos²θ), at it the blade skates. Falls as the edge dulls
/// (divided by `edge_multiplier`), so a dull edge glances sooner
/// (research §6, ADR-0048).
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
/// Fraction of a blow's energy (dimensionless) that goes into new crack
/// surface when brittle stone chips. Calibrated (ADR-0030, carried here
/// from the former hand-making law): a 20 J hard-hammer blow on chert
/// (G_c 32 J/m²) then plans a flake about 4 cm long, as experimental
/// hard-hammer flakes are; the rest goes into motion, heat and sound.
/// The flake's two faces are about L × 0.8 L, a fifth as thick.
pub const CRACK_SHARE: f64 = 0.005;
/// Minimum striker-to-workpiece Vickers hardness ratio (dimensionless)
/// for a brittle chip: below it the head cannot indent the stone enough
/// to start the conchoidal flake. Basalt (≈7 GPa) on chert (≈11 GPa,
/// ratio 0.64) knaps it; a spruce stick (≈0.035 GPa) only bruises it.
/// FITTED between those two measured cases (the former server-side
/// branch held the same number; it now lives only here, in the sizing).
pub const CHIP_HARDNESS_RATIO: f64 = 0.25;
/// Chip patch half-side as a multiple of half the flake length
/// (dimensionless): the plan's square patch is `factor × L` across, the
/// slab one flake-thickness deep. FITTED so the volume the plane clip
/// actually removes on chert at 20 J equals the flake ellipsoid's
/// (π/6)·L·0.8L·0.2L = 0.0838·L³ (measured in
/// `chip_sizing_from_fracture_energy`: at factor 1.0 the clip removed
/// 1.15e-5 m³ against the 7.2e-6 m³ target, and removed volume scales
/// with the patch area, i.e. factor², giving √(7.2/11.5) ≈ 0.79); the
/// tilt of the chip plane and the lump's curved face make the clipped
/// volume differ from the patch box, which is what the factor absorbs.
pub const CHIP_EXTENT_FACTOR: f64 = 0.79;

/// Dullness multiplier (dimensionless) on severing resistance: wood-cutting
/// force is linear in √edge-radius (McKenzie & Cowling 1971), so with the
/// honed radius as the intercept scale, m_r = (1 + √(r/r₀))/2 — 1 when
/// honed (10 µm), ≈2.1 at 100 µm, ≈5.5 at 1 mm.
pub fn edge_multiplier(radius_m: f64) -> f64 {
    0.5 * (1.0 + (radius_m.max(0.0) / HONED_RADIUS).sqrt())
}
