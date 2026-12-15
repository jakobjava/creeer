//! Version 10 (G1.6a): the bodies that are items, and avatars' pockets, kept exactly; an earlier
//! save has none.

use super::{items_bytes, items_from};
use crate::items::{Bulk, Form, Item, Piece, Store};
use crate::save::tests::scene;
use crate::save::{Save, SaveError, SavedItems};
use creeer_math::codec::Writer;
use creeer_math::glam::DVec3;

const V10: &[u8] = include_bytes!("fixtures/v10_g1_world.bin");

/// The fixtures' scene with its first body a crate holding a stone and some sand, and a pocket
/// with a pebble in it for its second entity.
fn items_scene() -> Save {
    let mut save = scene();
    let mut crate_ = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Block {
            size: DVec3::new(0.5, 0.4, 0.4),
        },
    );
    crate_.wall = 0.018;
    let stone = Piece::solid("granite", 2650.0, Form::Ball { radius: 0.04 });
    let sand = Bulk {
        mass: 2.5,
        composition: vec![("quartz".into(), 0.9), ("orthoclase".into(), 0.1)],
        temperature: 288.15,
        specific_heat: 830.0,
        grain: 0.0005,
        bulk_density: 1600.0,
        phase_fraction_solid: 1.0,
    };
    let held = vec![Item::Piece(stone, Vec::new()), Item::Bulk(sand)];
    let mut pocket = Store::new("jacket.chest.L", [0.095, 0.115, 0.03]);
    let pebble = Piece::solid("granite", 2650.0, Form::Ball { radius: 0.015 });
    pocket.put(Item::Piece(pebble, Vec::new())).unwrap();
    let (first, second) = (save.entities[0].0, save.entities[1].0);
    save.items = SavedItems {
        bodies: vec![(first, Item::Piece(crate_, held))],
        pockets: vec![(second, vec![pocket])],
        taken: vec![(1 << 40) | 7, 3],
        laid: vec![(
            (1 << 63) | 2,
            Item::Piece(
                Piece::solid(
                    "chert",
                    2580.0,
                    Form::Lump {
                        size: DVec3::new(0.04, 0.03, 0.008),
                    },
                ),
                Vec::new(),
            ),
            DVec3::new(1.0, 2.0, 3.0),
            creeer_math::glam::DQuat::from_rotation_z(0.3),
        )],
    };
    save
}

#[test]
#[ignore = "slow: writes the version 10 fixture; tool run by hand only on a format change — overwrites the committed fixture bytes"]
fn write_v10_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v10_g1_world.bin"
    );
    std::fs::write(path, items_scene().to_bytes()).unwrap();
}

/// The bytes of one `Item::Piece` nested `depth` levels deep (each level holds the next
/// in its `inside` list), built byte by byte from the outside in: tag, a minimal piece
/// (about 36 bytes), and a count of one -- about 38 bytes a level. The innermost piece
/// holds nothing. Built without ever building the nested `Item` value, so making the
/// bytes cannot itself recurse. Wrapped in an `ITEM` section by `nested_items_section`.
fn nested_item_bytes(depth: usize) -> Vec<u8> {
    let piece = Piece::solid("x", 1.0, Form::Ball { radius: 1.0 });
    let mut pw = Writer::new();
    pw.put(&piece);
    let piece_bytes = pw.finish();
    let mut item = Vec::with_capacity(depth * (piece_bytes.len() + 2));
    for _ in 1..depth {
        item.push(0);
        item.extend_from_slice(&piece_bytes);
        item.push(1);
    }
    item.push(0);
    item.extend_from_slice(&piece_bytes);
    item.push(0);
    item
}

fn nested_items_section(depth: usize) -> Vec<u8> {
    let item = nested_item_bytes(depth);
    let mut w = Writer::new();
    w.varint(1);
    w.u32(1);
    w.raw(&item);
    w.varint(0);
    w.varint(0);
    w.varint(0);
    w.finish()
}

#[test]
fn a_deeply_nested_item_is_damaged_not_a_crash() {
    // A nest 32 deep (far past any honest crate-in-a-crate) still round-trips exactly.
    let honest = nested_items_section(32);
    let decoded = items_from(&honest, crate::save::VERSION).expect("a depth-32 nest reads");
    assert_eq!(items_bytes(&decoded), honest);
    // 3000 deep on a 2 MiB-stack thread (the host thread's size): refused as damaged,
    // and the thread returns -- never a stack-overflow abort of the process.
    let crafted = nested_items_section(3000);
    let joined = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || items_from(&crafted, crate::save::VERSION))
        .expect("spawn the decode thread")
        .join()
        .expect("the decode thread returns");
    assert!(
        matches!(joined, Err(SaveError::Damaged(_))),
        "3000 deep must be Damaged, got {joined:?}"
    );
}

#[test]
fn a_deeply_nested_built_item_is_damaged_not_a_crash() {
    // The second entry point named in the audit (`save::built::built_from`, the `BILT`
    // section): its items reach the same `Item` decode, so the one bound covers it too.
    let mut w = Writer::new();
    w.varint(1);
    w.u32(7);
    w.varint(1);
    w.raw(&nested_item_bytes(3000));
    w.varint(0);
    let crafted = w.finish();
    let joined = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || crate::save::built::built_from(&crafted))
        .expect("spawn the decode thread")
        .join()
        .expect("the decode thread returns");
    assert!(
        matches!(joined, Err(SaveError::Damaged(_))),
        "3000 deep in BILT must be Damaged, got {joined:?}"
    );
}

#[test]
fn the_version_10_fixture_keeps_its_items_exactly() {
    let save = crate::save::decoded::reads_as_before("v10_g1_world");
    // Re-saved in today's format, it is its reference (`decoded.rs`).
    assert_eq!(save.items, items_scene().items);
    // Saves of earlier versions have no items.
    assert!(
        Save::from_bytes(&scene().to_bytes())
            .unwrap()
            .items
            .is_empty()
    );
    // Damaged in its items: refused.
    for cut in [V10.len() - 1, V10.len() - 20] {
        assert!(Save::from_bytes(&V10[..cut]).is_err(), "cut at {cut}");
    }
}
