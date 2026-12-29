//! The old saves' fixtures pin the format, not the motion (the user's choice, 2026-10-26): each
//! is read and re-saved in today's format, and that is compared with a reference written from
//! it (`fixtures/*.decoded.bin`). They had been compared with their scenes stepped by today's
//! physics, so every physics fix broke them, and fixes were bent round them (G2.0: a standing
//! character's books changed a fixture ball's motion, and seven fixtures with it).
//!
//! The references were written when the save code read every fixture as its scene stepped
//! (95e1f2b, all of them passing); the save code is what changes them, never the physics. A
//! change to the format renews them (`write_decoded_references`), after checking that what the
//! fixtures read is unchanged but for the format's own additions.

use super::Save;

/// Every old fixture whose reading is pinned: its name and its bytes.
const FIXTURES: [(&str, &[u8]); 21] = [
    ("v5_f6_world", include_bytes!("fixtures/v5_f6_world.bin")),
    ("v6_f7_world", include_bytes!("fixtures/v6_f7_world.bin")),
    ("v7_f7_world", include_bytes!("fixtures/v7_f7_world.bin")),
    ("v8_g1_world", include_bytes!("fixtures/v8_g1_world.bin")),
    ("v9_g1_world", include_bytes!("fixtures/v9_g1_world.bin")),
    ("v10_g1_world", include_bytes!("fixtures/v10_g1_world.bin")),
    ("v11_g1_world", include_bytes!("fixtures/v11_g1_world.bin")),
    ("v16_g3_world", include_bytes!("fixtures/v16_g3_world.bin")),
    ("v17_g3_world", include_bytes!("fixtures/v17_g3_world.bin")),
    ("v18_g3_world", include_bytes!("fixtures/v18_g3_world.bin")),
    ("v19_g3_world", include_bytes!("fixtures/v19_g3_world.bin")),
    ("v20_g3_world", include_bytes!("fixtures/v20_g3_world.bin")),
    ("v21_g3_world", include_bytes!("fixtures/v21_g3_world.bin")),
    ("v23_g3_world", include_bytes!("fixtures/v23_g3_world.bin")),
    ("v24_g3_world", include_bytes!("fixtures/v24_g3_world.bin")),
    ("v26_g3_world", include_bytes!("fixtures/v26_g3_world.bin")),
    ("v29_g3_world", include_bytes!("fixtures/v29_g3_world.bin")),
    ("v30_g3_world", include_bytes!("fixtures/v30_g3_world.bin")),
    ("v32_g3_world", include_bytes!("fixtures/v32_g3_world.bin")),
    ("v34_g3_world", include_bytes!("fixtures/v34_g3_world.bin")),
    ("v36_g3_world", include_bytes!("fixtures/v36_g3_world.bin")),
];

fn reference(name: &str) -> String {
    format!(
        "{}/src/save/fixtures/{name}.decoded.bin",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// Fixture `name` read, and re-saved in today's format as it was before: the save.
///
/// # Panics
/// If it cannot be read, or reads otherwise than its reference.
pub(super) fn reads_as_before(name: &str) -> Save {
    let (_, bytes) = FIXTURES
        .iter()
        .find(|f| f.0 == name)
        .expect("a pinned fixture");
    let save = Save::from_bytes(bytes).expect("it reads");
    let expected = std::fs::read(reference(name)).expect("its reference");
    assert!(
        save.to_bytes() == expected,
        "{name} reads otherwise than its reference"
    );
    save
}

#[test]
#[ignore = "slow: writes the fixtures' references (on a change of the format); tool run by hand only on a format change — overwrites the committed fixture bytes"]
fn write_decoded_references() {
    for (name, bytes) in FIXTURES {
        // v7's F7 machines are refused at decode (amounts 3 vs kept 10), so
        // it has no today's-format reference to renew; skip refused fixtures.
        if let Ok(save) = Save::from_bytes(bytes) {
            // The reference as it was, read by today's code, is the same save: only what the
            // format adds is new, or it is not written over.
            let before = std::fs::read(reference(name)).unwrap();
            let was = Save::from_bytes(&before).expect("the reference reads");
            let now = save.to_bytes();
            assert!(was.to_bytes() == now, "{name} reads otherwise than it did");
            println!("{name}: {} bytes, {} now", before.len(), now.len());
            std::fs::write(reference(name), now).unwrap();
        }
    }
}
