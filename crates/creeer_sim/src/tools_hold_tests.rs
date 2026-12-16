//! Row 40 load/build refusals the shipped catalogue tests cannot pin:
//! a recipe row that omits `hold_n` or `head_dims` is a named load error
//! (both fields are required, no `#[serde(default)]`), and a non-positive
//! hold or head side is refused by [`Recipe::item`] on the two-legged
//! build path too, not only the single-head one. This module sits apart
//! from `tools_tests.rs` because that file is at the 400-line gate.

use super::*;

/// One complete recipe row as RON, plus variants with a field removed.
const ROW: &str = "(name: \"t\", model: \"axe\", haft_material: \"birch_green\", \
    head_material: \"steel_hardened\", mass: 2.1, head: 1.6, length: 0.8, \
    grip: 0.06, radius: 0.016, carry: 0.685, carry_radius: 0.014, \
    gyration: 0.711, strike: 0.812, tip: 0.00001, \
    hold_n: 50000.0, head_dims: (0.09, 0.06, 0.037))";

#[test]
fn a_recipe_row_missing_hold_or_head_dims_is_a_named_load_error() {
    let whole: Recipe = ron::from_str(ROW).expect("the complete row parses");
    assert!((whole.hold_n - 50_000.0).abs() < 1e-9);
    assert_eq!(whole.head_dims, (0.09, 0.06, 0.037));
    for (row, field) in [
        (ROW.replace("hold_n: 50000.0, ", ""), "hold_n"),
        (
            ROW.replace("head_dims: (0.09, 0.06, 0.037)", ""),
            "head_dims",
        ),
    ] {
        let err = ron::from_str::<Recipe>(&row).expect_err("a row missing a field");
        assert!(
            err.to_string().contains(field),
            "expected a load error naming {field}, got {err}"
        );
    }
}

#[test]
fn a_two_legged_row_with_no_hold_or_no_head_block_is_refused() {
    let data = Data::base();
    let densities = crate::items::kit::Densities::from_data(&data).expect("densities");
    let dividers = Recipe::all(&data)
        .expect("tools")
        .into_iter()
        .find(|t| t.name == "dividers")
        .expect("dividers");
    assert!(dividers.item(&densities).is_ok(), "the shipped row builds");
    let mut no_hold = dividers.clone();
    no_hold.hold_n = 0.0;
    let err = no_hold
        .item(&densities)
        .expect_err("a joint holding nothing");
    assert!(
        err.contains("hold_n"),
        "expected a hold_n refusal, got {err}"
    );
    let mut no_head = dividers.clone();
    no_head.head_dims.2 = 0.0;
    let err = no_head
        .item(&densities)
        .expect_err("a head block of no thickness");
    assert!(
        err.contains("head_dims"),
        "expected a head_dims refusal, got {err}"
    );
}
