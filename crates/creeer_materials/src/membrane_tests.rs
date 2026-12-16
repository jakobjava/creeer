//! The membrane (leather seam) row: pinned values and validator refusals
//! through the real load path (split from material_tests for the limit).

use crate::{Kind, MaterialTable};

/// The G3.2 step-5 leather row (research section 6.1): a hide skin whose
/// seams leak at the row's stated conductance; the validator refuses a
/// mis-scaled conductance through the real load path.
#[test]
fn the_leather_row_carries_its_seam_conductance() {
    let table = MaterialTable::reference();
    let leather = table.get("leather").expect("leather row");
    assert_eq!(leather.kind, Kind::Hide);
    let membrane = leather.membrane.expect("leather is a membrane skin");
    assert!(
        (membrane.seam_conductance_per_m / 1.25e-7 - 1.0).abs() < 1e-9,
        "seam conductance {}",
        membrane.seam_conductance_per_m
    );
    assert!(!leather.sources.is_empty(), "leather cites no source");
    // Only membrane rows carry one.
    assert!(table.get("spruce_c24").unwrap().membrane.is_none());
    // A mis-scaled conductance (1000x: a unit slip) is refused at load
    // (1.25e-4 > the 1e-4 ceiling).
    let bad = MaterialTable::parse(
        r#"[(
            id: "bad_hide", name: "Bad hide", kind: Hide,
            density: "900 kg/m^3", youngs_modulus: "0.25 GPa",
            shear_modulus: "0.08 GPa", yield_strength: "18 MPa",
            ultimate_strength: "18 MPa", elongation: 0.35,
            hardening_start: 0.05, uniform_elongation: 0.25, damping: 0.03,
            conductivity: "0.16 W/(m·K)", specific_heat: "1600 J/(kg·K)",
            expansion: "1.5e-4 K^-1", resistivity: "1e10 Ω·m",
            emissivity: 0.92, absorptivity: 0.7,
            membrane: Some((seam_conductance_per_m: "1.25e-4 m^3/(s·Pa·m)")),
            law: (
                e_perp: Some("0.25 GPa"),
                f_t_par: "18 MPa", f_t_perp: "12 MPa", f_c_par: "10 MPa",
                f_c_perp: "8 MPa", f_m_par: "15 MPa", f_v: "8 MPa",
                hankinson_n: (2.0, 2.0, 2.0, 2.0),
                g_split: "800 J/m^2", g_cross: "600 J/m^2",
                g_shear: "600 J/m^2", r_par: "800 J/m^2", r_perp: "600 J/m^2",
                tau_par: "8 MPa", tau_perp: "8 MPa", hardness: "25 MPa",
                u_saw: "8 MJ/m^3", u_bore: "8 MJ/m^3",
                saw_rip_factor: 1.0, restitution: 0.08,
                bite_across: 1.84, bite_with_grain: 2.45,
                flake_thick_share: 0.2, flake_aspect: 0.8, flake_plane_tilt: 0.55,
                flake_extent_cap: 0.6, flake_patch_factor: 0.79,
            ),
            sources: "test",
        )]"#,
    );
    let err = bad.expect_err("a 100x conductance must be refused");
    assert!(err.contains("membrane"), "{err}");
}
