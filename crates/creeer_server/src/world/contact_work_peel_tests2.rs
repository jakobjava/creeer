//! Round-1 peel tests (split from `contact_work_peel_tests` at the line limit):
//! outcome-radius sizing, bast-by-law recognition, layability refusal.

use super::contact_work_peel_tests::bark_stem;
use super::trees_tests::{put, wait};
use super::*;

/// Round-1 B2: laid size follows the outcome patch radius (the standing
/// handler now passes it through, as the loose path always did): at the
/// 0.28 m sizing cap the ribbon is 2.8× the floor patch's, and strip
/// lengths stay bounded by that patch's diameter.
#[test]
fn laid_strip_size_follows_the_outcome_patch_radius() {
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let at = feet + east * 0.5 + up * 0.2;
    let mut widths = Vec::new();
    for radius in [0.10, 0.28] {
        let before: std::collections::HashSet<u64> = w.items.laid.keys().copied().collect();
        w.lay_bark_strips("spruce_green", 0.20, at, radius, Some(0.008), Some(800.0))
            .expect("the peel lays");
        let strips: Vec<&creeer_sim::items::Piece> = w
            .items
            .laid
            .iter()
            .filter(|(id, _)| !before.contains(*id))
            .filter_map(|(_, (item, _, _))| match item {
                creeer_sim::items::Item::Piece(p, _) if p.material == "spruce_bast" => Some(p),
                _ => None,
            })
            .collect();
        assert!(!strips.is_empty(), "radius {radius}: strips laid");
        for strip in &strips {
            let creeer_sim::items::Form::Block { size } = strip.form else {
                panic!("a strip is a block, got {:?}", strip.form);
            };
            assert!(
                (size.y - radius / 4.0).abs() <= 1e-12,
                "radius {radius}: width {} m, ribbon radius/4 {} m",
                size.y,
                radius / 4.0
            );
            assert!(
                size.x <= 2.0 * radius + 1e-9,
                "radius {radius}: length {} m exceeds patch diameter",
                size.x
            );
        }
        widths.push(strips[0].form.extents()[1]);
    }
    assert!(
        (widths[1] / widths[0] - 2.8).abs() < 1e-9,
        "width scales with outcome radius: {} vs {}",
        widths[0],
        widths[1]
    );
}

/// Round-1 minor 5: bast is recognised by pack law, not name suffix —
/// an invented bast id ("sallow", no `_bast` ending) stated as some
/// row's `bark_material` counts as bast.
#[test]
fn bast_is_recognised_by_pack_law_not_by_name_suffix() {
    let good = include_str!("../../../../data/materials/engineering.ron");
    let invented = good
        .replacen("id: \"spruce_bast\"", "id: \"sallow\"", 1)
        .replacen(
            "bark_material: Some(\"spruce_bast\")",
            "bark_material: Some(\"sallow\")",
            1,
        );
    let table = creeer_materials::MaterialTable::parse(&invented).expect("fixture parses");
    let set = crate::play::toolmaking::bast_materials(&table);
    assert!(
        set.contains("sallow"),
        "sallow stated as bark_material: {set:?}"
    );
    let laid = creeer_net::message::Laid {
        id: 7,
        centre: DVec3::Z,
        turn: creeer_math::glam::DQuat::IDENTITY,
        half: DVec3::splat(0.01),
        colour: [0; 3],
        word: "block".to_string(),
        parts: Vec::new(),
        mass: 0.1,
        material: "sallow".to_string(),
        grip: None,
    };
    assert!(
        crate::play::toolmaking::is_bast_in(&laid, &set),
        "invented bast id recognised by law, not suffix"
    );
    assert!(
        !crate::play::toolmaking::is_bast_in(
            &laid,
            &crate::play::toolmaking::bast_materials(&creeer_materials::MaterialTable::reference())
        ),
        "sallow is no bast in the shipped packs"
    );
}

/// Round-1 minor 6: a peel that cannot be laid refuses BEFORE removal —
/// check names the missing thickness/density, and a refused strike
/// (no densities, or a law stating no bark) leaves the solid's mass put.
#[test]
fn a_peel_that_cannot_be_laid_refuses_and_keeps_the_mass() {
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    // The shared pre-check names each missing piece.
    assert!(
        ServerWorld::check_peel_layable(
            w.items.densities.as_ref(),
            "spruce_green",
            Some(0.008),
            800.0
        )
        .is_ok()
    );
    let err =
        ServerWorld::check_peel_layable(w.items.densities.as_ref(), "spruce_green", None, 800.0)
            .unwrap_err();
    assert!(
        err.contains("spruce_green") && err.contains("bark thickness"),
        "{err}"
    );
    let err =
        ServerWorld::check_peel_layable(w.items.densities.as_ref(), "ghost_wood", Some(0.008), 0.0)
            .unwrap_err();
    assert!(
        err.contains("ghost_wood") && err.contains("no density"),
        "{err}"
    );
    assert!(
        ServerWorld::check_peel_layable(
            w.items.densities.as_ref(),
            "ghost_wood",
            Some(0.008),
            800.0
        )
        .is_ok()
    );
    // A tangential strike with no densities loaded removes nothing.
    let at = feet + east * 0.5 + up * 1.0;
    let id = bark_stem(&mut w, "spruce_green", 800.0, at);
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let before = w.solids.bodies[&id].volume();
    w.items.densities = None;
    let spud = super::locked_head::LockedHead {
        entity: None,
        profile: creeer_sim::items::ContactProfile::Blunt { tip_radius: 0.02 },
        hardness_pa: 6.0e9,
        material: "steel_s235".into(),
        edge_axis_piece: DVec3::ZERO,
        mark_style: None,
    };
    let way = DVec3::new(-0.2, 0.0, -0.98).normalize();
    let done = w.work_entity(
        Some(ada),
        id,
        (pos + DVec3::X * 0.15, way),
        (50.0, 0.0, &spud),
    );
    assert!(
        done.is_none_or(|d| d.removed_m3 == 0.0),
        "density-less peel refuses: {done:?}"
    );
    assert_eq!(
        w.solids.bodies[&id].volume(),
        before,
        "the stem keeps its mass when the peel cannot be laid"
    );
}
