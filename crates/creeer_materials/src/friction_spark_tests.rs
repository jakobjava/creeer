//! Percussion spark yield rows (G3.2 percussion sparks, LAWS law 2): the pack
//! rows parse, validate in [0, 0.5], default to none, and look up symmetrically
//! with no fallback; a manifest remove takes a pair's spark row out with its mu.

use crate::FrictionTable;
use creeer_data::Data;
use std::path::{Path, PathBuf};

const SHIPPED: &str = include_str!("../../../data/friction.ron");

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A throwaway pack `sparkmod` with `friction.ron`, in a fresh parent dir `name`.
fn pack_dir(name: &str, friction: &str, remove: &str) -> PathBuf {
    let parent = std::env::temp_dir().join(format!("creeer_spark_{name}"));
    let _ = std::fs::remove_dir_all(&parent);
    let root = parent.join("sparkmod");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("pack.ron"),
        format!("Pack(name: \"sparkmod\", version: \"1\", requires: [\"base\"]{remove})"),
    )
    .unwrap();
    std::fs::write(root.join("friction.ron"), friction).unwrap();
    parent
}

#[test]
fn shipped_spark_rows_read_symmetrically() {
    let table = FrictionTable::parse(SHIPPED).expect("the shipped pairs parse");
    assert_eq!(table.spark_yield("steel_hardened", "chert"), 0.04);
    assert_eq!(table.spark_yield("chert", "steel_hardened"), 0.04);
    assert_eq!(table.spark_yield("steel_s235", "chert"), 0.015);
    assert_eq!(table.spark_yield("iron_bloom", "chert"), 0.025);
    // The merged pack path carries the same rows.
    let merged = FrictionTable::from_data(&Data::base()).expect("the base pack merges");
    assert_eq!(merged.spark_yield("steel_hardened", "chert"), 0.04);
    assert_eq!(merged.spark_yield("chert", "iron_bloom"), 0.025);
}

#[test]
fn unstated_pairs_spark_nothing_and_omitted_rows_default_to_zero() {
    let table = FrictionTable::parse(SHIPPED).expect("the shipped pairs parse");
    // No row at all: no geometric-mean fallback, no self-pair fallback.
    assert_eq!(table.spark_yield("spruce_green", "chert"), 0.0);
    assert_eq!(table.spark_yield("chert", "spruce_green"), 0.0);
    assert_eq!(table.spark_yield("steel_hardened", "steel_hardened"), 0.0);
    // Rows that omit the field default to none.
    assert_eq!(table.spark_yield("chert", "chert"), 0.0);
    assert_eq!(table.spark_yield("no_such_material", "chert"), 0.0);
    let text = r#"[
        (a: "a", b: "a", mu: 0.5),
        (a: "a", b: "b", mu: 0.5, spark_yield: 0.0),
    ]"#;
    let small = FrictionTable::parse(text).expect("rows parse");
    assert_eq!(small.spark_yield("a", "a"), 0.0);
    assert_eq!(small.spark_yield("a", "b"), 0.0);
    assert_eq!(small.spark_yield("b", "a"), 0.0);
}

#[test]
fn spark_out_of_range_is_refused_on_the_parse_path() {
    for bad in ["-0.1", "0.6", "NaN", "inf", "-inf"] {
        let text = format!("[(a: \"a\", b: \"b\", mu: 0.5, spark_yield: {bad})]");
        let err = FrictionTable::parse(&text).expect_err("{bad} must be refused");
        assert!(err.contains("outside [0, 0.5]"), "{bad} refused with {err}");
    }
    // A bad row next to a good one still refuses the whole file.
    let text = "[(a: \"a\", b: \"a\", mu: 0.5), (a: \"a\", b: \"b\", mu: 0.5, spark_yield: 0.9)]";
    assert!(FrictionTable::parse(text).is_err());
}

#[test]
fn spark_out_of_range_is_refused_on_the_pack_path() {
    let root = repo_root();
    for (name, bad) in [("neg", "-0.1"), ("high", "0.6"), ("nan", "NaN")] {
        let friction = format!("[(a: \"a\", b: \"b\", mu: 0.5, spark_yield: {bad})]");
        let dir = pack_dir(name, &friction, "");
        let data = Data::open(&root.join("data"), std::slice::from_ref(&dir)).unwrap();
        let err = FrictionTable::from_data(&data).expect_err("{bad} must be refused");
        assert!(err.contains("outside [0, 0.5]"), "{bad}: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_removed_pair_loses_its_spark_row_with_its_mu() {
    let root = repo_root();
    let dir = pack_dir(
        "remover",
        "[]",
        ", remove: { \"friction\": [\"steel_hardened+chert\"] }",
    );
    let data = Data::open(&root.join("data"), std::slice::from_ref(&dir)).unwrap();
    let table = FrictionTable::from_data(&data).expect("merges");
    assert_eq!(table.spark_yield("steel_hardened", "chert"), 0.0);
    assert_eq!(table.spark_yield("chert", "steel_hardened"), 0.0);
    assert_eq!(table.pair("steel_hardened", "chert"), None);
    // The untouched pair keeps its rows.
    assert_eq!(table.spark_yield("iron_bloom", "chert"), 0.025);
    assert_eq!(table.pair("iron_bloom", "chert"), Some(0.6140032573203501));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stating_the_spark_pairs_changes_no_pair_friction() {
    let table = FrictionTable::parse(SHIPPED).expect("the shipped pairs parse");
    for (a, b) in [
        ("steel_hardened", "chert"),
        ("steel_s235", "chert"),
        ("iron_bloom", "chert"),
    ] {
        let mu = table
            .friction(a, b)
            .unwrap_or_else(|| panic!("{a}/{b} friction"));
        assert_eq!(mu, (0.58f64 * 0.65f64).sqrt(), "{a}/{b} {mu}");
    }
}
