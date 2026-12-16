//! Trees grown and placed (ADR-0031): every species at every size stands under its own weight and
//! below its buckling height, its crown's mass is its biomass, its branches share the stem's
//! section (Leonardo), the same seed grows the same tree, trees stand where their ranges allow and
//! are found by their ids, and a species added as data only grows.

use super::*;
use crate::scatter::cells::on_ground;
use creeer_terrain::Planet;

pub(super) fn repository(path: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

pub(super) fn data() -> Data {
    Data::open(&repository("data"), &[]).unwrap()
}

pub(super) fn terrain(data: &Data) -> Terrain {
    Terrain::new(Planet::load(data, "planets/home.ron").unwrap())
}

pub(super) fn forest() -> (Forest, Terrain) {
    let data = data();
    let terrain = terrain(&data);
    (Forest::from_data(&data, &terrain).unwrap(), terrain)
}

/// Every species at sizes across its range, with seeds.
fn every_tree(forest: &Forest) -> Vec<(usize, Tree)> {
    let mut out = Vec::new();
    for (s, species) in forest.species.iter().enumerate() {
        for k in 0..=8 {
            let d = species.dbh.0 + (species.dbh.1 - species.dbh.0) * f64::from(k) / 8.0;
            for seed in 0..6 {
                out.push((s, Tree::grow(species, seed * 7919 + 13, d)));
            }
        }
    }
    out
}

#[test]
fn every_species_at_every_size_stands_under_its_own_weight() {
    let (forest, _) = forest();
    let mut most: f64 = 0.0;
    for (s, tree) in every_tree(&forest) {
        let used = tree.self_weight(&forest.species[s], DVec3::ZERO);
        assert!(
            used < 1.0,
            "{} {:.2} m: used {used:.2}",
            forest.species[s].name,
            tree.dbh
        );
        most = most.max(used);
    }
    // And a fresh breeze (10 m/s) breaks none; trees break near 42 m/s (Virot et al. 2016).
    for (s, tree) in every_tree(&forest) {
        let used = tree.self_weight(&forest.species[s], DVec3::new(10.0, 0.0, 0.0));
        assert!(
            used < 1.0,
            "{} {:.2} m in wind: {used:.2}",
            forest.species[s].name,
            tree.dbh
        );
    }
    println!("most used under own weight: {most:.2}");
}

#[test]
fn none_stands_taller_than_its_buckling_height() {
    // Greenhill's height for a column under its own weight, as McMahon (1973) compared trees
    // with it: 0.79·(E/ρg)^⅓·D^⅔; trees stand at about a quarter to a half of it.
    let (forest, _) = forest();
    let (mut least, mut most) = (f64::MAX, 0.0f64);
    for (s, tree) in every_tree(&forest) {
        let sp = &forest.species[s];
        let critical = 0.79
            * creeer_math::det::cbrt(sp.youngs_modulus / (sp.density * G))
            * creeer_math::det::pow(tree.dbh, 2.0 / 3.0);
        let ratio = tree.height / critical;
        assert!(ratio < 1.0, "{} {:.2} m: {ratio:.2}", sp.name, tree.dbh);
        least = least.min(ratio);
        most = most.max(ratio);
    }
    println!("heights over buckling heights: {least:.2}–{most:.2}");
}

#[test]
fn a_crowns_mass_is_its_biomass_and_its_branches_share_the_stems_section() {
    let (forest, _) = forest();
    let spruce = &forest.species[0];
    let tree = Tree::grow(spruce, 1, 0.3);
    // Repola 2009 at 30 cm and this height, fresh.
    let h = tree.height;
    let wood = spruce.branch_mass.of(30.0, h) * spruce.fresh;
    let foliage = spruce.foliage_mass.of(30.0, h) * spruce.fresh;
    let all = tree.nodes.iter().flat_map(|n| n.branches.iter());
    let (w, f) = all.fold((0.0, 0.0), |(w, f), b| (w + b.wood, f + b.foliage));
    assert!((w - wood).abs() < 1e-9 * wood && (f - foliage).abs() < 1e-9 * foliage);
    // Needles of a 30 cm, 25 m spruce: about 33 kg dry (Repola 2009, eq. for needles).
    let dry = spruce.foliage_mass.of(30.0, 25.0);
    assert!((dry - 33.0).abs() < 1.5, "{dry}");
    // Leonardo, where it is constructed: in the archetype skeleton's own frame (band
    // diameter, jittered height) the branches at a node have the section the stem loses
    // across it. Scaling that archetype to this tree (clamped instance scale) preserves the
    // crown's biomass totals above, not this identity to 1e-12.
    let skel = tree.skeleton.as_ref().expect("grown from a skeleton");
    let spacing = spruce.branching.spacing;
    let node_z = skel.records[0].node_z;
    let group: Vec<f64> = skel
        .records
        .iter()
        .take_while(|b| (b.node_z - node_z).abs() < 1e-12)
        .map(|b| b.radius * b.radius)
        .collect();
    let (r_below, r_above) = (
        super::skeleton::radius_at(spruce, skel.dbh, skel.height, node_z - 0.5 * spacing),
        super::skeleton::radius_at(spruce, skel.dbh, skel.height, node_z + 0.5 * spacing),
    );
    let lost = r_below * r_below - r_above * r_above;
    let branches: f64 = group.iter().sum();
    assert!((branches - lost).abs() < 1e-12, "{branches} {lost}");
    println!(
        "spruce 30 cm: {h:.1} m, {} branches, crown {:.0} kg fresh, stem {:.0} kg",
        tree.branch_count(),
        w + f,
        tree.stem(0.0, h).0
    );
}

#[test]
fn the_same_seed_grows_the_same_tree() {
    let (forest, _) = forest();
    for species in &forest.species {
        assert_eq!(Tree::grow(species, 42, 0.2), Tree::grow(species, 42, 0.2));
        assert_ne!(Tree::grow(species, 42, 0.2), Tree::grow(species, 43, 0.2));
    }
}

/// Land at a temperate latitude, as the spawn is.
pub(super) fn land(terrain: &Terrain) -> DVec3 {
    let up = creeer_terrain::elevation::fibonacci_sphere(5000)
        .filter(|d| (0.5..0.7).contains(&d.y.abs()))
        .find(|&d| (300.0..1500.0).contains(&terrain.surface_height(d)))
        .unwrap();
    on_ground(terrain, up)
}

#[test]
fn trees_stand_where_they_grow_each_found_by_its_id() {
    let (forest, terrain) = forest();
    let p = land(&terrain);
    let (mut count, mut area, mut hash) = (0usize, 0.0, 0u64);
    for cell in forest.cells_near(p, 60.0) {
        area += forest.cells.area(cell, terrain.planet().radius);
        let trees = forest.in_cell(&terrain, cell);
        assert_eq!(trees, forest.in_cell(&terrain, cell), "the same twice");
        for t in &trees {
            assert_eq!(forest.find(&terrain, t.id), Some(*t));
            let up = t.base.normalize();
            assert!((t.turn * DVec3::Z - up).length() < 1e-9, "upright");
            // On the ground.
            assert!(
                terrain.density(t.base).abs() < 0.05,
                "{}",
                terrain.density(t.base)
            );
            let sp = &forest.species[usize::from(t.species)];
            assert!((sp.dbh.0..=sp.dbh.1).contains(&t.dbh));
            hash = hash.rotate_left(7) ^ t.id ^ t.dbh.to_bits();
            count += 1;
        }
        for (a, b) in trees.iter().zip(trees.iter().skip(1)) {
            assert_ne!(a.id, b.id);
        }
    }
    println!(
        "{count} trees on {area:.0} m² ({:.3}/m²), hash {hash:#x}",
        count as f64 / area
    );
    assert!(count > 0, "a temperate forest");
}

#[test]
fn a_species_added_as_data_only_grows_and_stands() {
    let data = Data::open(&repository("data"), &[repository("tests/packs")]).unwrap();
    let terrain = terrain(&data);
    let forest = Forest::from_data(&data, &terrain).unwrap();
    let oak = (forest.species.iter())
        .find(|s| s.name == "oak")
        .expect("the mod's oak");
    assert_eq!(oak.wood, "oak_green");
    for d in [0.1, 0.4, 0.8] {
        let tree = Tree::grow(oak, 5, d);
        assert!(tree.branch_count() > 3);
        assert!(tree.self_weight(oak, DVec3::ZERO) < 1.0);
    }
    assert_eq!(forest.species.len(), 4);
}

/// The base pack with its `flora/trees.ron` rewritten by `mutate`, loaded through the real
/// species loader (the in-memory-pack pattern of the server's trees tests).
fn load_with_trees(mutate: &dyn Fn(&str) -> String) -> Result<Vec<Species>, String> {
    let mut pack = Data::base().packs()[0].clone();
    let text = pack
        .files
        .get("flora/trees.ron")
        .expect("the base's trees")
        .clone();
    let mutated = mutate(&text);
    assert_ne!(mutated, text, "the mutation must bite");
    pack.files.insert("flora/trees.ron".to_string(), mutated);
    let data = Data::from_packs(pack, Vec::new()).expect("the packs");
    species::load(&data)
}

#[test]
fn species_load_rejects_a_missing_or_out_of_range_crown_drag() {
    // A missing `drag` fails the parse: the field is required, with no default.
    let missing = load_with_trees(&|t| t.replace(", drag: 0.59", ""));
    let err = missing.expect_err("no drag, no load");
    assert!(err.contains("drag"), "{err}");
    // Zero, negative and over-2 drags are out of range; the error names the species.
    for bad in ["0.0", "-0.1", "2.01"] {
        let err = load_with_trees(&|t| t.replace("drag: 0.59", &format!("drag: {bad}")))
            .expect_err("out-of-range drag");
        assert!(
            err.contains("spruce") && err.contains("drag"),
            "drag {bad}: {err}"
        );
    }
    // The inclusive upper edge (2.0] loads, at the row's stated value.
    let edge = load_with_trees(&|t| t.replace("drag: 0.59", "drag: 2.0")).expect("2.0 loads");
    let spruce = edge.iter().find(|s| s.name == "spruce").expect("spruce");
    assert_eq!(spruce.crown.drag, 2.0);
}

#[test]
fn wind_on_crown_obeys_the_species_drag() {
    let (forest, _) = forest();
    // The shipped rows state the cited values (ADR 00XX): Norway spruce in-situ,
    // a measured pine, and the hardwood band's low end and mid-band.
    for (name, want) in [
        ("spruce", 0.59),
        ("pine", 0.47),
        ("birch", 0.15),
        ("oak", 0.19),
    ] {
        let sp = forest.species.iter().find(|s| s.name == name).expect(name);
        assert_eq!(sp.crown.drag, want, "{name}");
    }
    let spruce = forest
        .species
        .iter()
        .find(|s| s.name == "spruce")
        .expect("spruce");
    let tree = Tree::grow(spruce, 7, 0.3);
    let wind = DVec3::new(12.0, 5.0, 4.0);
    let (force, at) = tree.wind_on_crown(spruce, wind);
    // First principles: F = ½·ρ·C_d·A·|v|·v across the stem, A the outline's still-air
    // frontal area (cone: length × widest radius), ρ = 1.2 kg/m³ (air).
    let flat = DVec3::new(wind.x, wind.y, 0.0);
    let length = tree.height - tree.crown_base;
    let widest = spruce.crown.radius.0 + spruce.crown.radius.1 * tree.dbh;
    let want = flat * (0.5 * 1.2 * spruce.crown.drag * length * widest * flat.length());
    assert!(
        (force - want).length() < 1e-12 * want.length(),
        "{force} vs {want}"
    );
    assert_eq!(at, tree.crown_base + 0.5 * length);
    // Identical outline and radius, only the drag halved: the force halves exactly.
    let mut half = spruce.clone();
    half.crown.drag *= 0.5;
    let (force2, at2) = tree.wind_on_crown(&half, wind);
    assert_eq!(at2, at);
    assert!(
        (force2 - force * 0.5).length() < 1e-12 * force.length(),
        "{force2} vs {}",
        force * 0.5
    );
}

#[test]
fn an_invented_species_takes_wind_at_its_own_drag() {
    // LAWS 2: the law-2 pack's invented species states its own drag in its flora row
    // and takes wind at that rate, with no code change.
    let data = Data::open(&repository("data"), &[repository("tests/packs/law2")]).unwrap();
    let species = species::load(&data).unwrap();
    let testpine = species
        .iter()
        .find(|s| s.name == "testpine")
        .expect("the invented species");
    assert_eq!(testpine.crown.drag, 1.3, "the invented row's drag");
    let tree = Tree::grow(testpine, 3, 0.3);
    let wind = DVec3::new(9.0, -4.0, 2.0);
    let (force, _) = tree.wind_on_crown(testpine, wind);
    // Paraboloid outline area over the widest radius: (4/3)·length·widest.
    let flat = DVec3::new(wind.x, wind.y, 0.0);
    let length = tree.height - tree.crown_base;
    let widest = testpine.crown.radius.0 + testpine.crown.radius.1 * tree.dbh;
    let want = flat * (0.5 * 1.2 * 1.3 * (4.0 / 3.0) * length * widest * flat.length());
    assert!(
        (force - want).length() < 1e-12 * want.length(),
        "{force} vs {want}"
    );
}

#[test]
fn species_load_rejects_missing_growth_form_or_leader_count() {
    // Every field is pack data (LAWS 2): omitting `growth` fails the parse, naming it.
    let err = load_with_trees(&|t| {
        t.replace(
            "        growth: (ring_width: 0.0018, sapwood: 0.09, bark: 0.008),\n",
            "",
        )
    })
    .expect_err("no growth, no load");
    assert!(err.contains("growth"), "{err}");
    // Omitting the whole `form` block fails the parse, naming it.
    let err = load_with_trees(&|t| {
        let start = t.find("        form: (").expect("spruce form");
        let end = start
            + t[start..]
                .find("        ),\n        branch_mass")
                .expect("spruce form end");
        let after = end + "        ),\n".len();
        format!("{}{}", &t[..start], &t[after..])
    })
    .expect_err("no form, no load");
    assert!(err.contains("form"), "{err}");
    // Omitting `leader_count` from `form` fails the parse, naming it.
    let err = load_with_trees(&|t| t.replace("            leader_count: (0, 0),\n", ""))
        .expect_err("no leader_count, no load");
    assert!(err.contains("leader_count"), "{err}");
}

#[test]
fn species_load_rejects_leader_counts_that_break_the_split_rule() {
    // (0, 0) is the single-leader species' mark: only at crown_split >= 0.94, where
    // the generator takes its early return and the counts are never read.
    let err = load_with_trees(&|t| t.replace("crown_split: 1.0", "crown_split: 0.8"))
        .expect_err("(0, 0) below the split threshold");
    assert!(
        err.contains("spruce") && err.contains("leader_count"),
        "{err}"
    );
    // No count above 4 in either band.
    let err = load_with_trees(&|t| t.replace("leader_count: (3, 3)", "leader_count: (5, 3)"))
        .expect_err("a count of 5");
    assert!(err.contains("leader_count"), "{err}");
    // A mixed zero/non-zero pair is refused: zero on the split path would end the
    // trunk with no leader to carry the crown.
    let err = load_with_trees(&|t| t.replace("leader_count: (2, 3)", "leader_count: (0, 3)"))
        .expect_err("mixed zero/non-zero");
    assert!(err.contains("leader_count"), "{err}");
}

#[test]
fn species_load_rejects_missing_trunk_top_fields_and_bad_ranges() {
    // The trunk-top clamp and jitter are pack data (LAWS 2): omitting any one fails the
    // parse, naming it.
    for field in ["trunk_top_min", "trunk_top_max", "trunk_top_jitter"] {
        let err = load_with_trees(&|t| {
            t.lines()
                .filter(|l| !l.trim_start().starts_with(&format!("{field}:")))
                .collect::<Vec<_>>()
                .join("\n")
                + "\n"
        })
        .expect_err("a missing trunk-top field, no load");
        assert!(err.contains(field), "{err}");
    }
    // A reversed clamp would panic in `clamp`: refused by name, not at generation.
    let err = load_with_trees(&|t| t.replace("trunk_top_min: 0.45", "trunk_top_min: 0.9"))
        .expect_err("min above max");
    assert!(err.contains("trunk_top"), "{err}");
    let err = load_with_trees(&|t| t.replace("trunk_top_jitter: 0.05", "trunk_top_jitter: 0.6"))
        .expect_err("jitter above 0.5");
    assert!(err.contains("trunk_top_jitter"), "{err}");
}
