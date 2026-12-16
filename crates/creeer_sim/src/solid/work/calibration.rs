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
/// Reference tooth pitch (m) the toothed sizing's pitch factor is
/// normalised at: the catalogue bow saw's teeth (`data/tools.ron`, pitch
/// 8 mm -- the ADR-0048-pinned hand saw, whose numbers this preserves
/// exactly at factor 1). The factor itself is √(`TOOTH_PITCH_REF_M` /
/// pitch) on the workpiece's `u_saw`: coarser teeth carry bigger chips
/// per tooth, so at the same energy a joule plans more removed volume
/// (the exponent ½ is the top of the fitted band β ∈ [0, 0.5] in
/// `docs/research/g3-hand-lumber.md` L2, and a square root is the
/// deterministic-arithmetic form of it). A normalisation scale like
/// `HONED_RADIUS`, not a material property: every tooth pitch in play
/// still comes from its tool/blade data.
pub const TOOTH_PITCH_REF_M: f64 = 0.008;
/// Tangential bite resistance (dimensionless, added to the pair friction)
/// from fibres splitting ahead of a honed edge across the grain (Franz
/// Type I). FITTED — no measured axe glance angle exists — to a
/// near-tangential glance threshold of ≈65° from the normal
/// (tan65° − μ = 1.84 at the then wedge friction 0.30), contiguous with
/// the bark-peel equal-work boundary (excess tangential work over the
/// normal share): below it a honed blow bites (its useful energy
/// scaled by cos²θ), at it the blade skates. Falls as the edge dulls
/// (divided by `edge_multiplier`), so a dull edge glances sooner
/// (research §6, ADR-0048). GS-4: this and `BITE_WITH_GRAIN` are the two
/// endpoints of the continuous bite law in `super::sizing::plan` --
/// bite lerps between them by (edge·grain)², so neither value moves.
pub const BITE_ACROSS: f64 = 1.84;
/// With-grain bite (dimensionless): fibres split ahead of the edge more
/// readily along the grain, so a cleaving blow bites at steeper angles.
/// FITTED, same caveat, to a ≈70° threshold (tan70° − μ = 2.45). GS-4
/// endpoint, see `BITE_ACROSS`.
pub const BITE_WITH_GRAIN: f64 = 2.45;
/// Fraction of a cleaving blow's energy (dimensionless) that becomes new
/// fracture surface; the rest drives the wedge and face friction. FITTED:
/// chosen so one full steel-axe blow cleaves a log-length split in spruce
/// (measured fracture work is only a few joules of a splitting blow in
/// `docs/research/tool-work-calibration.md` §5, so the share is dominated
/// by wedge/friction losses that were not separately measured).
pub const FRACTURE_SHARE: f64 = 0.45;
/// Fraction of a blow's energy into new crack surface when stone chips
/// (dimensionless; ADR-0030: 20 J on chert, G_c 32 J/m², then plans a
/// ~4 cm flake, L × 0.8 L × 0.2 L, as experimental flakes are).
pub const CRACK_SHARE: f64 = 0.005;
/// Minimum striker/workpiece hardness ratio (dimensionless) for a chip:
/// below it the head cannot indent enough to start the flake. Basalt
/// (≈7 GPa) on chert (≈11 GPa) chips; a spruce stick (≈0.035 GPa) bruises.
pub const CHIP_HARDNESS_RATIO: f64 = 0.25;
/// Chip patch across, as a multiple of flake length L (dimensionless),
/// slab one flake-thickness deep. FITTED (volume scales with patch
/// area): at 1.0 the clip removed 1.15e-5 m³ on chert at 20 J against
/// the ellipsoid's 7.2e-6; √(7.2/11.5) ≈ 0.79.
pub const CHIP_EXTENT_FACTOR: f64 = 0.79;
/// Archard wear coefficient K (dimensionless) of the one head-wear law
/// (`super::head_wear`): wear volume = K · multiplier · energy / hardness
/// (m³, with energy in J and hardness in Pa). Stated once here (GS-2,
/// audit row 44; K = 1e-3 ratified by the trees lead 2026-12-15):
/// clean severing passes multiplier 1.0, digging passes its abrasive
/// multiplier (minerals against the head, scaled by the ground's
/// specific energy — where ground abrasion genuinely differs,
/// ADR-0071 D2d). The value is the former wood-path formula's own
/// coefficient (energy × 1e-12 / hardness in GPa ≡ K = 1e-3 here;
/// Archard 1953, Rabinowicz 1995: K ≈ 10⁻³–10⁻² for three-body
/// abrasion), chosen so every pinned number survives unification:
/// both paths' wear is unchanged within floating-point reassociation
/// (≤ a few ulp; the tests pin it to 1e-12 relative), digging's former
/// coefficient (3e-3, calibrated so a steel pick's point loses about
/// 0.2 mm³ a blow on granite — the band pinned in `dig_tests`) being
/// carried as the leading factor of dig's abrasive multiplier
/// (ADR-0071 addendum, GS-2).
pub const HEAD_WEAR_K: f64 = 1e-3;
/// Softest head hardness (Pa) the *severing* path charges wear at:
/// 0.1 GPa, the floor the former wood formula stated, applied at the
/// `apply_contact` call site only (round-1 blocker fix). It is not
/// part of the wear law: digging passes its raw head hardness, so a
/// soft digging head (60 MPa maul, 24 MPa wood law) keeps its former
/// rate instead of being floored to 0.1 GPa. On the severing path a
/// softer head (a wooden striker at ≈0.035 GPa) wears at this floor's
/// rate rather than diverging as hardness tends to zero; every metal
/// or stone head (≥0.66 GPa in the shipped packs) is above it.
pub const SEVERING_MIN_HARDNESS_PA: f64 = 1.0e8;

/// Dullness multiplier (dimensionless) on severing resistance: wood-cutting
/// force is linear in √edge-radius (McKenzie & Cowling 1971), so with the
/// honed radius as the intercept scale, m_r = (1 + √(r/r₀))/2 — 1 when
/// honed (10 µm), ≈2.1 at 100 µm, ≈5.5 at 1 mm.
pub fn edge_multiplier(radius_m: f64) -> f64 {
    0.5 * (1.0 + (radius_m.max(0.0) / HONED_RADIUS).sqrt())
}
