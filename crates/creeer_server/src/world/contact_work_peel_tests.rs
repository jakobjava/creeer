//! Species peel laying (g3-peel-species, ADR-0046 addendum): what a peel
//! removes from a stem is laid whole as that species' own bast — an oak
//! stem lays `oak_bast`, mass-exact to 1e-9 kg — and any smaller removal
//! from a loose solid likewise lays its matter (no tiny-removal gap).
//! Beside `contact_work_tests` in its own file (that one is at the limit).

use super::trees_tests::{put, wait};
use super::*;

fn bark_stem(w: &mut ServerWorld, material: &str, density: f64, at: DVec3) -> EntityId {
    let solid = creeer_sim::solid::SolidBody::from_base(
        creeer_sim::solid::SolidBase::CurvedStem {
            rings: vec![
                creeer_sim::solid::StemRing {
                    center: DVec3::new(0.0, 0.0, -0.6),
                    radius: 0.15,
                },
                creeer_sim::solid::StemRing {
                    center: DVec3::new(0.0, 0.0, 0.6),
                    radius: 0.15,
                },
            ],
            sides: 12,
            bark: true,
            r#gen: creeer_sim::solid::STEM_GEN,
        },
        material,
        density,
        Some(DVec3::Z),
    );
    let body = super::solids::body_for_solid(
        &solid,
        at,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
    .expect("stem body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);
    id
}

#[test]
fn peeled_strip_material_matches_the_stem_species() {
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let at = feet + east * 0.5 + up * 1.0;
    let id = bark_stem(&mut w, "oak_green", 1000.0, at);
    // `add_body` may lift the stem clear of the ground: strike from where
    // the body actually lies.
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    // A steel spud face (20 mm tip radius, as the pack row) pushed along
    // tangentially along the stem: mostly along the grain, banking into
    // the bark side it meets.
    let spud = super::locked_head::LockedHead {
        entity: None,
        profile: creeer_sim::items::ContactProfile::Blunt { tip_radius: 0.02 },
        hardness_pa: 6.0e9,
        material: "steel_s235".into(),
        edge_axis_piece: DVec3::ZERO,
        mark_style: None,
    };
    let way = DVec3::new(-0.2, 0.0, -0.98).normalize();
    let removed_vol = w
        .work_entity(
            Some(ada),
            id,
            (pos + DVec3::X * 0.15, way),
            (50.0, 0.0, &spud),
        )
        .map(|d| d.removed_m3);
    let removed_vol = removed_vol.expect("the tangential pass peels");
    assert!(removed_vol > 0.0, "the pass removed {removed_vol} m³");
    let removed_mass = removed_vol * 1000.0;
    println!("oak peel removed {removed_vol:.3e} m³ = {removed_mass:.6} kg");
    // The laid strip is the stem species' own bast, whole.
    let strips: Vec<&creeer_sim::items::Piece> = w
        .items
        .laid
        .values()
        .filter_map(|(item, _, _)| match item {
            creeer_sim::items::Item::Piece(p, _) if p.material.ends_with("bast") => Some(p),
            _ => None,
        })
        .collect();
    // Round 1: bounded strips, no longer than the patch diameter
    // (2 x 0.10 m patch radius here), summing to the removed mass whole.
    assert!(strips.len() > 1, "bounded strips, got {strips:?}");
    for strip in &strips {
        assert_eq!(
            strip.material, strips[0].material,
            "every laid strip is the stem species' bast"
        );
        let creeer_sim::items::Form::Block { size } = strip.form else {
            panic!("a strip is a block, got {:?}", strip.form);
        };
        assert!(
            size.x <= 0.20 + 1e-9,
            "strip length {} m exceeds patch diameter 0.20 m",
            size.x
        );
    }
    assert_eq!(
        strips[0].material, "oak_bast",
        "an oak stem's peel lays oak bast, not spruce"
    );
    let laid: f64 = strips.iter().map(|p| p.mass()).sum();
    let drift = (laid - removed_mass).abs();
    assert!(
        drift <= 1e-9,
        "strips total {laid} kg vs removed {removed_mass} kg (drift {drift:.3e})"
    );
}

#[test]
fn a_tiny_removal_from_a_loose_solid_still_lays_its_matter() {
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let at = feet + east * 0.5 + up * 1.0;
    let id = bark_stem(&mut w, "spruce_green", 800.0, at);
    let pos = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    let before: std::collections::HashSet<u64> = w.items.laid.keys().copied().collect();
    // A 1 J square wedge tap: a whisker of a notch, far under the old
    // 1e-4 kg laying threshold — its chips must still be laid whole.
    let tap = super::locked_head::LockedHead {
        entity: None,
        profile: creeer_sim::items::ContactProfile::Wedge(creeer_sim::items::Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1.0e-5,
        }),
        hardness_pa: 6.0e9,
        material: "steel_s235".into(),
        edge_axis_piece: DVec3::ZERO,
        mark_style: None,
    };
    let removed_vol = w
        .work_entity(
            Some(ada),
            id,
            (pos + DVec3::X * 0.15, DVec3::NEG_X),
            (1.0, 0.0, &tap),
        )
        .map(|d| d.removed_m3);
    let removed_vol = removed_vol.expect("the tap lands");
    let removed_mass = removed_vol * 800.0;
    println!("1 J tap removed {removed_vol:.3e} m³ = {removed_mass:.3e} kg");
    assert!(
        removed_mass > 0.0 && removed_mass < 1e-4,
        "precondition: a sub-threshold removal, got {removed_mass} kg"
    );
    let laid_mass: f64 = w
        .items
        .laid
        .iter()
        .filter(|(laid_id, _)| !before.contains(*laid_id))
        .map(|(_, (item, _, _))| item.mass())
        .sum();
    let drift = (laid_mass - removed_mass).abs();
    assert!(
        drift <= 1e-9,
        "laid {laid_mass} kg vs removed {removed_mass} kg (drift {drift:.3e})"
    );
}

#[test]
fn a_peel_with_no_bast_row_still_lays_its_mass() {
    // Round 1: bast resolution failing (a wood the packs do not know)
    // must never drop the peel's mass — mirror `lay_bulk`: lay it as
    // bulk of the wood itself, same mass whole.
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let at = feet + east * 0.5 + up * 0.2;
    let before: std::collections::HashSet<u64> = w.items.laid.keys().copied().collect();
    w.lay_bark_strip("ghost_wood", 0.25, at);
    let laid_mass: f64 = w
        .items
        .laid
        .iter()
        .filter(|(laid_id, _)| !before.contains(*laid_id))
        .map(|(_, (item, _, _))| item.mass())
        .sum();
    let drift = (laid_mass - 0.25).abs();
    assert!(
        drift <= 1e-9,
        "laid {laid_mass} kg vs removed 0.25 kg (drift {drift:.3e})"
    );
}
