use super::*;

/// The base pack's timber is found by its colour, as items are told; each species has its
/// log; and no two materials share a colour (else one would be drawn as the other).
#[test]
fn things_find_their_meshes_by_what_they_are_made_of() {
    let data = creeer_data::Data::base();
    let palette = Palette::from_data(&data).expect("the palette");
    let species = creeer_sim::trees::species::load(&data).expect("the species");
    let mut arena = MeshArena::default();
    let meshes = PartMeshes::register(&mut arena, &palette, &species);
    let timber = palette.token("timber").and_then(|t| t.shade.fixed());
    let timber = timber.expect("timber's colour").0;
    assert!(meshes.round_of(timber).is_some() && meshes.board_of(timber).is_some());
    assert_eq!(meshes.logs.len(), species.len());
    assert!(meshes.deadwood.is_some() && meshes.stone.is_some());
    assert_eq!(meshes.built, meshes.round_of(timber));
    let granite = [0xc4, 0xa1, 0x94];
    assert!(
        meshes.round_of(granite).is_none(),
        "a rock is no material token"
    );
    let colours: std::collections::BTreeSet<[u8; 3]> =
        meshes.materials.iter().map(|m| m.0).collect();
    assert_eq!(colours.len(), meshes.materials.len());
}

/// Gravel is loose ground, granite solid rock; the kit's load crate (800 × 500 × 500 mm,
/// 18 kg empty, 25.5 kg a granite block put in) is hollow at every fill, a sleeper (1.2 m ×
/// 100 × 150 mm of spruce) solid, a box as thin as a sleeper hollow by its mass
/// (`data/kit.ron`, `data/materials/engineering.ron`).
#[test]
fn rocks_and_crates_are_told_by_what_they_weigh() {
    let data = creeer_data::Data::base();
    let palette = Palette::from_data(&data).expect("the palette");
    let rocks = creeer_terrain::geology::rocks::RockTable::from_data(&data).expect("rocks");
    let materials = creeer_materials::MaterialTable::from_data(&data).expect("materials");
    let meshes = PartMeshes::register(&mut MeshArena::default(), &palette, &[])
        .with_matter(&rocks, &materials);
    let colour = |name| rocks.rocks[usize::from(rocks.rock(name).expect(name))].color;
    let rock = |name| meshes.rock(colour(name)).expect(name);
    assert!(rock("gravel").loose && !rock("granite").loose);
    assert!(rock("granite").coarse && !rock("basalt").coarse && !rock("gravel").coarse);
    assert_eq!(meshes.rock([0xc8, 0xa1, 0x6a]), None, "timber is no rock");
    assert_eq!(meshes.block_of(colour("gravel")), meshes.sack);
    assert_ne!(
        meshes.block_of(colour("granite")),
        meshes.block_of(colour("basalt"))
    );
    assert_eq!(meshes.lump_of(colour("granite")), meshes.coarse_stone);
    let half = creeer_math::glam::DVec3::new(0.4, 0.25, 0.25);
    for blocks in 0..=16 {
        let mass = 18.0 + 25.5 * f64::from(blocks);
        assert!(meshes.hollow(half, mass), "{blocks} blocks in it");
    }
    let sleeper = creeer_math::glam::DVec3::new(0.6, 0.05, 0.075);
    let volume = 8.0 * 0.6 * 0.05 * 0.075;
    assert!(!meshes.hollow(sleeper, volume * 420.0), "solid spruce");
    assert!(!meshes.hollow(sleeper, 0.0), "unknown");
    assert!(meshes.hollow(sleeper, volume * 90.0), "a thin box");
    assert!(meshes.dressed.is_some() && meshes.sack.is_some());
}
/// Felled crowns wear the standing builder's clusters at the distance LOD: every
/// species has clump and tier clusters at all three LODs (distinct meshes), and the
/// LOD bands are the standing trees' cross-fade midpoints.
#[test]
fn felled_foliage_has_standing_clusters_at_every_lod() {
    use crate::tree_draw::{Mass, lod_for_distance};
    let data = creeer_data::Data::base();
    let palette = Palette::from_data(&data).expect("the palette");
    let species = creeer_sim::trees::species::load(&data).expect("the species");
    let meshes = PartMeshes::register(&mut MeshArena::default(), &palette, &species);
    for k in 0..species.len() {
        for mass in [Mass::Clump, Mass::Tier] {
            let ids: Vec<_> = (0..3u8)
                .map(|lod| meshes.foliage(k, mass, lod).expect("cluster"))
                .collect();
            assert_ne!(ids[0], ids[1], "species {k}: lod0/lod1 differ");
            assert_ne!(ids[1], ids[2], "species {k}: lod1/lod2 differ");
        }
    }
    assert_eq!(lod_for_distance(0.0), 0);
    assert_eq!(lod_for_distance(40.9), 0);
    assert_eq!(lod_for_distance(41.0), 1);
    assert_eq!(lod_for_distance(82.9), 1);
    assert_eq!(lod_for_distance(83.0), 2);
    assert_eq!(lod_for_distance(500.0), 2);
}

/// A felled birch's crown wears the standing tree's own material: the foliage
/// shader reads the instance word as (tone, fade, variation), so the old plain
/// white dielectric (tone 1, variation 1) decoded as a maximum warm shift —
/// red ×2.15, green ×1.75 — the "super bright leaves" of 2026-12-11.
#[test]
#[allow(clippy::cast_possible_truncation)]
fn a_felled_crown_wears_the_trees_own_tone() {
    use crate::physics_sandbox::PhysicsSnapshot;
    use crate::tree_draw::Placing;
    use creeer_math::glam::{DQuat, DVec3};
    use creeer_render::Material;
    use creeer_sim::trees::{Part, Tree};
    let data = creeer_data::Data::base();
    let palette = Palette::from_data(&data).expect("the palette");
    let species = creeer_sim::trees::species::load(&data).expect("the species");
    let (idx, sp) = species
        .iter()
        .enumerate()
        .find(|(_, s)| s.name == "birch")
        .expect("birch");
    let seed = 42u64;
    let tree = Tree::grow(sp, seed, 0.5);
    let part = Part {
        species: u16::try_from(idx).expect("few species"),
        seed,
        dbh: tree.dbh,
        from: 0.0,
        to: tree.height,
        cut: Vec::new(),
    };
    let mut snap = PhysicsSnapshot::default();
    let at = Placing {
        place: |p: DVec3| p,
        turn: DQuat::IDENTITY,
        species: u16::try_from(idx).expect("few species"),
        key: 7,
    };
    crate::tree_draw::branches(&mut snap, &tree, &part, &at, sp, true, DVec3::ZERO);
    assert!(!snap.foliage.is_empty(), "the felled crown draws foliage");
    let meshes = PartMeshes::register(&mut MeshArena::default(), &palette, &species);
    let mut scene = creeer_render::Scene::default();
    crate::tree_draw::draw(&mut scene, &meshes, DVec3::ZERO, &snap.foliage);
    let variation = sp.form.color_variation.clamp(0.0, 0.35) as f32;
    let expect = Material::tree(crate::tree_draw::standing_tone(seed), 1.0, variation);
    let mut seen = 0usize;
    for f in &snap.foliage {
        let mesh = meshes
            .foliage(usize::from(f.species), f.mass, f.lod)
            .expect("cluster mesh");
        for inst in scene.instances_of(mesh) {
            seen += 1;
            assert_eq!(
                inst.material, expect,
                "felled foliage wears the tree's own tone/variation, not white"
            );
        }
    }
    assert!(seen > 0, "foliage instances drawn");
}
