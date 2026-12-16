//! The bite and brittle-chip (flake) range check shared by engineering rows and
//! synthesised rock laws (see `law.rs`); split out to keep `law.rs` under its line cap.

/// Range check of the bite and flake fields every law states, shared by engineering
/// rows and synthesised rock laws. `bite` is `[across, with grain]`; `flake` is
/// `[thick share, aspect, plane tilt, extent cap, patch factor]`. The error names the
/// field; the caller prefixes its origin.
pub(crate) fn check_bite_flake(bite: [f64; 2], flake: [f64; 5]) -> Result<(), String> {
    let [across, with_grain] = bite;
    let [thick, aspect, tilt, cap, patch] = flake;
    if !(0.0..=10.0).contains(&across) || !(0.0..=10.0).contains(&with_grain) {
        return Err("bite resistance outside [0, 10]".into());
    }
    if !(thick > 0.0 && thick < 1.0) {
        return Err(format!("flake_thick_share {thick} outside (0, 1)"));
    }
    if !(aspect > 0.0 && aspect <= 2.0) {
        return Err(format!("flake_aspect {aspect} outside (0, 2]"));
    }
    if !(0.0..=2.0).contains(&tilt) {
        return Err(format!("flake_plane_tilt {tilt} outside [0, 2]"));
    }
    if !(cap > 0.0 && cap <= 1.0) {
        return Err(format!("flake_extent_cap {cap} outside (0, 1]"));
    }
    if !(patch > 0.0 && patch <= 2.0) {
        return Err(format!("flake_patch_factor {patch} outside (0, 2]"));
    }
    Ok(())
}
