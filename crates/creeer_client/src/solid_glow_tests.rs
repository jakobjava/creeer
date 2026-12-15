//! Fire step 9 presentation (research 5.6/5.7): a solid's replicated
//! heat state (it rides the spec since protocol 51) drives its glow —
//! cold solids are pixel-identical (LAWS 4: no pop at the Draper
//! point), hot ones emit by the Planck ramp. No wire change: the
//! temperature was already replicated; the paint now reads it.

use super::tests::{species, standing, stem};
use super::{entity_paint, standing_paint};
use creeer_net::entity::EntityId;
use creeer_sim::heat_state::SolidHeat;

fn heated(solid: &mut creeer_sim::solid::SolidBody, kelvin: f64) {
    solid.heat = SolidHeat {
        surface_k: kelvin,
        core_k: kelvin,
        moisture_dry: 0.0,
        charred: 0.0,
    };
}

#[test]
fn a_hot_solid_paints_emissive_and_a_cold_one_does_not() {
    let cold = stem("spruce");
    let mut glowing = cold.clone();
    heated(&mut glowing, 1200.0);
    let paint_cold = entity_paint(EntityId(7), &cold, Some([0x8a, 0x6a, 0x4a]));
    let paint_hot = entity_paint(EntityId(7), &glowing, Some([0x8a, 0x6a, 0x4a]));
    assert!(
        paint_hot.bark_material.emission > 0.0,
        "a 1200 K solid glows (bark emission {})",
        paint_hot.bark_material.emission
    );
    assert!(paint_hot.cut_material.emission > 0.0, "its cut faces glow too");
    assert_eq!(paint_cold.bark_material.emission, 0.0);
    assert_eq!(paint_cold.cut_material.emission, 0.0);
}

#[test]
fn standing_stems_glow_from_the_same_state() {
    let all = species();
    let sp = all.iter().find(|s| s.wood == "spruce").expect("spruce");
    let cold = stem("spruce");
    let mut hot_solid = cold.clone();
    heated(&mut hot_solid, 1300.0);
    let s = standing(0, 99);
    let paint_cold = standing_paint(sp, &s, &cold);
    let paint_hot = standing_paint(sp, &s, &hot_solid);
    assert!(paint_hot.bark_material.emission > paint_cold.bark_material.emission);
    // Below the Draper point the paint is the cold paint exactly.
    let mut warm = cold.clone();
    heated(&mut warm, 700.0);
    let paint_warm = standing_paint(sp, &s, &warm);
    assert_eq!(paint_warm.bark_material, paint_cold.bark_material);
    assert_eq!(paint_warm.cut_material, paint_cold.cut_material);
}
