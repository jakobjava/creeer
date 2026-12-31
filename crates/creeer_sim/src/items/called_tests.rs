use super::*;
use crate::items::Piece;
use creeer_math::glam::DVec3;

fn packs() -> Densities {
    Densities::from_data(&Data::base()).expect("the packs")
}

/// Every material and every rock has its word, and no ore is named by its metal.
#[test]
fn every_material_has_a_word() {
    let data = Data::base();
    let words = words(&data).expect("the words");
    let materials = creeer_materials::MaterialTable::from_data(&data).expect("materials");
    let rocks = creeer_terrain::geology::rocks::RockTable::from_data(&data).expect("rocks");
    for m in materials.all() {
        assert!(words.contains_key(&m.id), "{} has no word", m.id);
    }
    for r in &rocks.rocks {
        let word = words
            .get(&r.name)
            .unwrap_or_else(|| panic!("{} has no word", r.name));
        for told in ["ore", "copper", "tin ", "iron", "nickel", "uranium", "gold"] {
            assert!(
                !word.contains(told),
                "{}: {word} tells what is in it",
                r.name
            );
        }
    }
}

/// The forge's things are called as anyone would call them.
#[test]
fn the_forges_things_have_their_names() {
    let d = packs();
    let block = |material: &str, size: [f64; 3], wall: f64| {
        let form = Form::Block {
            size: DVec3::from_array(size),
        };
        let mut p = Piece::solid(material, d.of(material).expect("known"), form);
        p.wall = wall;
        item(&d, &Item::Piece(p, Vec::new())).expect("a name")
    };
    assert_eq!(block("fired_clay", [0.09, 0.09, 0.09], 0.008), "clay pot");
    assert_eq!(block("fired_clay", [0.16, 0.05, 0.06], 0.008), "clay mould");
    assert_eq!(
        block("fireclay", [0.14, 0.06, 0.11], 0.01),
        "pale clay mould"
    );
    assert_eq!(
        block("fired_clay", [0.36, 0.045, 0.045], 0.006),
        "clay pipe"
    );
    assert_eq!(block("tin_white", [0.07, 0.03, 0.03], 0.0), "tin bar");
    assert_eq!(block("leather", [0.3, 0.002, 0.3], 0.0), "piece of leather");
    let charcoal = d.material("charcoal_light").expect("charcoal");
    let mut heap = Bulk::of(charcoal, 0.5, 290.0);
    heap.grain = 0.03;
    let called = item(&d, &Item::Bulk(heap));
    assert_eq!(called.as_deref(), Some("heap of charcoal"));
    let tin = Bulk::of(d.material("tin_white").expect("tin"), 0.5, 600.0);
    assert_eq!(item(&d, &Item::Bulk(tin)).as_deref(), Some("molten tin"));
    assert_eq!(solid(&d, "chert", [0.06, 0.02, 0.05]), "piece of flint");
}
