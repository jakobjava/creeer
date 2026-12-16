//! Making by hand (ADR-0030): a worked face leaves a stone its edge (chert flakes
//! keen, granite crumbles edgeless); bark peels as the branch's loss; a head bound
//! to a haft swings as the parts say; a steel axe made of its parts swings as the
//! catalogue's measured one.

use super::*;
use crate::strike;
use crate::tools::Recipe;

fn stone(material: &str, density: f64) -> Piece {
    Piece::solid(
        material,
        density,
        Form::Lump {
            size: DVec3::new(0.12, 0.08, 0.05),
        },
    )
}

/// A tangential graze on a barked stem peels the law's bark layer (GS-14: the
/// graze contact is the only peel path; the removed mass is the branch's loss,
/// exactly), and a second graze at the same patch peels nothing — the bark
/// cells there are gone (the repeated-peel farming guard, free from geometry).
#[test]
fn a_graze_peels_only_the_bark_layer_and_a_second_graze_at_the_same_patch_peels_nothing() {
    use crate::items::{ContactProfile, kit::Densities};
    use crate::solid::{SolidBase, SolidBody, SolidCut, StemRing, work::Contact};
    let densities = Densities::from_data(&creeer_data::Data::base()).unwrap();
    let law = densities.law("spruce_green").unwrap();
    let thick = law.bark_thickness.expect("spruce law states bark");
    let rho = densities.of("spruce_green").unwrap();
    let mut stem = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -0.6),
                    radius: 0.1,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.6),
                    radius: 0.1,
                },
            ],
            sides: 12,
            bark: true,
            r#gen: crate::solid::STEM_GEN,
        },
        "spruce_green",
        rho,
        Some(DVec3::Z),
    );
    let graze = |stem: &mut SolidBody| {
        let hit = stem
            .raycast(
                DVec3::new(0.3, 0.0, 1.0),
                DVec3::new(-0.2, 0.0, -0.98).normalize(),
                3.0,
            )
            .expect("the graze meets the bark");
        crate::solid::work::apply_contact(
            stem,
            &law,
            hit,
            &Contact {
                profile: ContactProfile::Blunt { tip_radius: 0.02 },
                hardness_pa: 6.0e9,
                friction: 0.5,
                aim_dir: DVec3::new(-0.2, 0.0, -0.98).normalize(),
                edge_dir: DVec3::Y,
                energy_j: 50.0,
                impulse_n_s: 0.0,
            },
        )
    };
    let before = stem.mass();
    let out = graze(&mut stem).expect("the graze peels");
    let SolidCut::Peel { depth, .. } = out.cut else {
        panic!("a tangential graze on bark peels, got {:?}", out.cut);
    };
    assert!(
        (depth - thick).abs() < 1e-12,
        "peel depth {depth} m is the law's bark thickness {thick} m at full tangential work"
    );
    let removed = out.removed_m3 * rho;
    assert!(removed > 0.0, "the peel removed {removed} kg");
    assert!(
        (before - stem.mass() - removed).abs() < 1e-9 * before,
        "stem loss {} vs removed {removed}",
        before - stem.mass()
    );
    // The guard: the same graze again at the same patch finds no bark there.
    let before2 = stem.mass();
    if let Ok(out2) = graze(&mut stem) {
        assert!(
            !matches!(out2.cut, SolidCut::Peel { .. }) && out2.removed_m3 <= 1e-12,
            "a second graze at the peeled patch removed {:?} m3",
            out2.removed_m3
        );
    }
    assert!(
        (stem.mass() - before2).abs() < 1e-12,
        "the peeled patch gives no second strip"
    );
}

/// The catalogue's axe (`data/tools.ron`): Gränsfors Bruk's American felling axe.
fn catalogue_axe() -> Recipe {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let data = creeer_data::Data::open(&root, &[]).unwrap();
    (Recipe::all(&data).unwrap().into_iter())
        .find(|t| t.name == "axe")
        .unwrap()
}

#[test]
fn a_steel_axe_made_of_its_parts_swings_as_the_measured_one() {
    let axe = catalogue_axe();
    // A hickory haft (its 0.5 kg over the listing's 80 cm) and a forged steel head of 1.6 kg.
    let haft_volume = PI * 0.016 * 0.016 * axe.length;
    let haft = Piece::solid(
        "hickory",
        (axe.mass - axe.head) / haft_volume,
        Form::Rod {
            radius: 0.016,
            length: axe.length,
        },
    );
    let head = Piece::solid(
        "steel_s235",
        7850.0,
        Form::Block {
            size: DVec3::new(0.04, axe.head / (7850.0 * 0.04 * 0.03), 0.03),
        },
    );
    let binding = Piece::solid(
        "spruce_bast",
        600.0,
        Form::Block {
            size: DVec3::new(1.0, 0.03, 0.0015),
        },
    );
    let made = bind(haft, head, binding, 20e6, 0.4).unwrap();
    let s = made.swinging();
    assert!((s.mass - axe.mass).abs() < 0.03 * axe.mass, "{} kg", s.mass);
    assert!((s.carry - axe.carry).abs() < 0.02, "balance {}", s.carry);
    assert!(
        (s.gyration - axe.gyration).abs() < 0.02,
        "gyration {}",
        s.gyration
    );
    assert!((s.strike - axe.strike).abs() < 0.02, "reach {}", s.strike);
    let (ours, theirs) = (
        strike::swing_of(s.mass, s.gyration, s.carry, s.strike),
        strike::swing_of(axe.mass, axe.gyration, axe.carry, axe.strike),
    );
    assert!((ours.energy - theirs.energy).abs() < 0.05 * theirs.energy);
}

#[test]
fn a_stone_axe_holds_what_its_binding_holds_and_comes_apart_whole() {
    let haft = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Rod {
            radius: 0.015,
            length: 0.6,
        },
    );
    let head = stone("chert", 2600.0);
    // A bast strip as a peel lays it (0.9 m of spruce-law bast, 8 mm, 63 mm wide).
    let binding = Piece::solid(
        "spruce_bast",
        600.0,
        Form::Block {
            size: DVec3::new(0.9, 0.0628, 0.008), // spruce law bark_thickness (8 mm, packs)
        },
    );
    let made = bind(haft.clone(), head.clone(), binding.clone(), 20e6, 0.4).unwrap();
    // Wraps of the strip's strength (20 MPa over its section), each gripping twice by friction.
    let Form::Block { size } = binding.form else {
        unreachable!()
    };
    let wraps = made.hold / (2.0 * 0.4 * 20e6 * size.y * size.z);
    assert!(
        wraps >= 2.0 && (wraps - wraps.round()).abs() < 1e-9,
        "{wraps}"
    );
    let total = made.mass();
    assert!((total - haft.mass() - head.mass() - binding.mass()).abs() < 1e-12);
    let pieces = apart(made);
    let back: f64 = pieces.iter().map(Item::mass).sum();
    assert!((back - total).abs() < 1e-12);
    // A strip too short to wrap twice binds nothing.
    let short = Piece::solid(
        "spruce_bast",
        600.0,
        Form::Block {
            size: DVec3::new(0.2, 0.03, 0.0015),
        },
    );
    assert!(bind(haft, head, short, 20e6, 0.4).is_err());
}

#[test]
fn a_stone_in_the_fist_swings_harder_than_a_pebble_and_softer_than_an_axe() {
    let swing = |item: &Item| {
        let s = item.swinging().unwrap();
        strike::swing_of(s.mass, s.gyration, s.carry, s.strike).energy
    };
    let hammer = Item::Piece(stone("granite", 2650.0), Vec::new());
    let pebble = Item::Piece(
        Piece::solid(
            "granite",
            2650.0,
            Form::Lump {
                size: DVec3::new(0.03, 0.02, 0.015),
            },
        ),
        Vec::new(),
    );
    let axe_recipe = catalogue_axe();
    let axe = strike::swing_of(
        axe_recipe.mass,
        axe_recipe.gyration,
        axe_recipe.carry,
        axe_recipe.strike,
    )
    .energy;
    let (h, p) = (swing(&hammer), swing(&pebble));
    assert!(
        p < h && h < axe,
        "pebble {p} J, hammerstone {h} J, axe {axe} J"
    );
    assert!((5.0..60.0).contains(&h), "a hammerstone's blow {h} J");
}

#[test]
fn what_a_blow_leaves_is_named_by_its_shape() {
    use crate::items::kit::word;
    let core = stone("chert", 2600.0);
    assert_eq!(word(&Item::Piece(core.clone(), Vec::new())), "stone");
    // A flake as a chip gives it (keen edge), its core after (steep edge):
    // the word follows the edge's angle, as edge_of derives it.
    let mut flake = Piece::solid(
        "chert",
        2580.0,
        Form::Lump {
            size: DVec3::new(0.044, 0.035, 0.009),
        },
    );
    flake.edge = Some(Edge {
        angle: FLAKE_ANGLE,
        length: 0.044,
        radius: 5e-6,
    });
    let mut core = core;
    core.edge = Some(Edge {
        angle: CORE_ANGLE,
        length: 0.035,
        radius: 5e-6,
    });
    assert_eq!(word(&Item::Piece(flake.clone(), Vec::new())), "flake");
    assert_eq!(word(&Item::Piece(core, Vec::new())), "worked stone");
    let haft = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Rod {
            radius: 0.015,
            length: 0.6,
        },
    );
    let strip = Piece::solid(
        "spruce_bast",
        600.0,
        Form::Block {
            size: DVec3::new(0.9, 0.03, 0.0015),
        },
    );
    assert_eq!(word(&Item::Piece(haft.clone(), Vec::new())), "stick");
    assert_eq!(word(&Item::Piece(strip.clone(), Vec::new())), "strip");
    let made = bind(haft, flake, strip, 20e6, 0.4).unwrap();
    assert_eq!(word(&Item::Made(Box::new(made))), "tool");
}

/// A split-hafted flake as knapping gives it (L × 0.8 L × L/5), 6–15 cm on hafts of 0.4–1.2 m,
/// holds its own blows into hard green wood (5 MPa across): a bigger head holds more, as it is
/// swung harder (over the diameter squared, a 15 cm one on a 1 m haft did not, G2.8).
#[test]
fn a_split_hafted_flake_holds_its_own_blows_into_a_tree() {
    for (length, radius) in [
        (0.4, 0.012),
        (0.5, 0.015),
        (0.6, 0.018),
        (1.0, 0.02),
        (1.2, 0.03),
    ] {
        for long in [0.06, 0.10, 0.15] {
            let haft = Piece::solid("spruce_green", 800.0, Form::Rod { radius, length });
            let mut flake = Piece::solid(
                "chert",
                2580.0,
                Form::Lump {
                    size: DVec3::new(long, 0.8 * long, 0.2 * long),
                },
            );
            if 0.2 * long >= 2.0 * radius {
                continue;
            }
            flake.edge = Some(Edge {
                angle: FLAKE_ANGLE,
                length: long,
                radius: 2e-5,
            });
            let bast = Piece::solid(
                "spruce_bast",
                600.0,
                Form::Block {
                    size: DVec3::new(0.9, 0.02, 0.008), // spruce law bark_thickness (8 mm, packs)
                },
            );
            let edge = flake.edge;
            let made = bind_split(haft, flake, bast, 20e6, Some(1.8e6), 0.4).expect("binds");
            let s = made.swinging();
            let swing = strike::swing_of(s.mass, s.gyration, s.carry, s.strike);
            let energy = 0.5 * swing.mass * swing.speed * swing.speed;
            let cut = crate::trees::chop::chopped(energy, edge, 5e6);
            let force = crate::dig::peak_force(energy, cut, (swing.mass * swing.speed, 0.002))
                * binding_share(&made);
            assert!(
                force < made.hold,
                "{long} m on {length} m: {force:.0} N on {:.0}",
                made.hold
            );
        }
    }
}

/// The user's tool (G2.8): a 14 × 10 × 5 cm chert core, its 70° edge outward, lashed across the
/// end of a 1.19 m, 44 mm C24 spruce stick (too thick for its split), holds its blows into a
/// tree: the tree stops the 0.8 kg head, the binding only the stick behind it.
#[test]
fn a_heavy_core_lashed_on_a_long_stick_holds_its_blows_into_a_tree() {
    let haft = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Rod {
            radius: 0.022,
            length: 1.19,
        },
    );
    let mut core = Piece::solid(
        "chert",
        2580.0,
        Form::Lump {
            size: DVec3::new(0.14, 0.10, 0.05),
        },
    );
    core.edge = Some(Edge {
        angle: CORE_ANGLE,
        length: 0.1,
        radius: 2e-5,
    });
    let bast = Piece::solid(
        "spruce_bast",
        600.0,
        Form::Block {
            size: DVec3::new(0.9, 0.02, 0.008), // spruce law bark_thickness (8 mm, packs)
        },
    );
    let edge = core.edge;
    let made = bind_split(haft, core, bast, 20e6, Some(1.8e6), 0.4).expect("binds");
    let s = made.swinging();
    let swing = strike::swing_of(s.mass, s.gyration, s.carry, s.strike);
    let energy = 0.5 * swing.mass * swing.speed * swing.speed;
    let cut = crate::trees::chop::chopped(energy, edge, 5e6);
    let whole = crate::dig::peak_force(energy, cut, (swing.mass * swing.speed, 0.002));
    let borne = whole * binding_share(&made);
    println!(
        "{energy:.0} J, {:.1} kN at the edge, {:.1} kN on the binding's {:.1} kN",
        whole / 1e3,
        borne / 1e3,
        made.hold / 1e3
    );
    // The game said of the user's: "it holds 6593 N" (its strip longer than this one: 1.2 kN).
    assert!(borne < 6593.0, "{borne:.0} N");
}
