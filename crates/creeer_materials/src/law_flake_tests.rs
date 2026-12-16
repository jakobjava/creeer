//! The bite and brittle-chip fields are required on every engineering law and
//! range-checked on load (law.rs). Rows are the shipped pack with one field
//! changed, so every other field stays a shipped, valid value.

use crate::MaterialTable;

fn shipped() -> String {
    include_str!("../../../data/materials/engineering.ron").to_owned()
}

#[test]
fn the_shipped_pack_loads_with_the_bite_and_flake_fields() {
    MaterialTable::parse(&shipped()).expect("shipped pack loads");
}

#[test]
fn a_law_missing_a_bite_or_flake_field_is_refused_by_name() {
    let good = shipped();
    for field in [
        "bite_across",
        "bite_with_grain",
        "flake_thick_share",
        "flake_aspect",
        "flake_plane_tilt",
        "flake_extent_cap",
        "flake_patch_factor",
    ] {
        // The first law block (steel_s235) states every field; the header comment
        // above it also names them, so search from the first `law: (`.
        let from = good.find("law: (").expect("shipped law block");
        let at = from
            + good[from..]
                .find(&format!("{field}: "))
                .expect("row states the field");
        let end = at + good[at..].find(',').expect("field ends with a comma") + 1;
        let text = format!("{}{}", &good[..at], good[end..].trim_start());
        let err = MaterialTable::parse(&text).unwrap_err();
        assert!(err.contains(field), "missing {field}: {err}");
    }
}

#[test]
fn an_out_of_range_flake_share_is_refused_by_name() {
    let good = shipped();
    let text = good.replacen("flake_thick_share: 0.2,", "flake_thick_share: 1.5,", 1);
    let err = MaterialTable::parse(&text).unwrap_err();
    assert!(err.contains("flake_thick_share"), "{err}");
}
