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

/// One 20 J chip blow on a lump of `mat`, through the shared contact
/// path (the server's chip, at sim level): the solid after, and the
/// material's grain (m) as the server resolves it (law, else geology).
fn chipped(mat: &str) -> (crate::solid::SolidBody, f64) {
    use crate::items::kit::Densities;
    use crate::solid::{FaceSurface, SolidBase, SolidBody};
    let densities = Densities::from_data(&creeer_data::Data::base()).unwrap();
    let law = densities.law(mat).unwrap();
    let grain = law
        .grain_size
        .unwrap_or_else(|| densities.breaks(mat).map_or(0.0, |b| b.grain));
    let mut solid = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.06),
            surface: FaceSurface::Natural,
        },
        mat,
        densities.of(mat).unwrap(),
        None,
    );
    let hit = solid
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .unwrap();
    crate::solid::work::apply_contact(
        &mut solid,
        &law,
        hit,
        &crate::solid::work::Contact {
            profile: crate::items::ContactProfile::Blunt { tip_radius: 0.015 },
            hardness_pa: 12.0e9,
            friction: 0.5,
            aim_dir: DVec3::NEG_X,
            edge_dir: DVec3::Y,
            energy_j: 20.0,
            impulse_n_s: 0.0,
        },
    )
    .unwrap();
    (solid, grain)
}

#[test]
fn a_worked_face_leaves_a_core_edge_and_thin_stone_a_flake_edge() {
    use crate::solid::{FaceSurface, SolidBase, SolidBody};
    // Chert after a chip: the steep core edge where the flake came off,
    // its radius half the grain (5 µm at chert's 10 µm grains).
    let (core, grain) = chipped("chert");
    let edge = edge_of(&core, grain).expect("the core's edge");
    assert!((edge.angle - CORE_ANGLE).abs() < 1e-12, "{}", edge.angle);
    assert!(
        (edge.radius - 5e-6).abs() < 1e-12,
        "half a grain: {}",
        edge.radius
    );
    assert!(
        edge.length > 0.0 && edge.length < 0.4,
        "patched edge {}",
        edge.length
    );
    // The same blow on granite: grains too coarse for the margin — the
    // face crumbled, no edge (the server lays that chip as grit).
    let (rock, grain) = chipped("granite");
    assert!(
        edge_of(&rock, grain).is_none(),
        "crumbled granite holds no edge"
    );
    // A thin stone carries the keen flake margin along its length.
    let flake = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::new(0.025, 0.020, 0.005),
            surface: FaceSurface::Natural,
        },
        "chert",
        2580.0,
        None,
    );
    let edge = edge_of(&flake, 1e-5).expect("the flake's edge");
    assert!((edge.angle - FLAKE_ANGLE).abs() < 1e-12, "{}", edge.angle);
    assert!(
        (edge.length - 0.05).abs() < 1e-12,
        "its length {}",
        edge.length
    );
    // A virgin chunky stone has no edge yet.
    let virgin = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.06),
            surface: FaceSurface::Natural,
        },
        "chert",
        2580.0,
        None,
    );
    assert!(edge_of(&virgin, 1e-5).is_none());
    // The piece form of a solid carries the same mass and edge.
    let piece = piece_of(&flake, 1e-5);
    assert!((piece.mass() - flake.mass()).abs() < 1e-12 * flake.mass());
    assert!(piece.edge.is_some_and(|e| e.angle == FLAKE_ANGLE));
}

#[test]
fn bark_peels_as_the_branchs_loss() {
    let mut branch = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Rod {
            radius: 0.02,
            length: 0.6,
        },
    );
    let before = branch.mass();
    let strip = strip(&mut branch, ("spruce_bast", 600.0)).expect("it peels");
    assert!((branch.mass() + strip.mass() - before).abs() < 1e-12 * before);
    let thin = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Rod {
            radius: 0.004,
            length: 0.6,
        },
    );
    assert!(super::strip(&mut thin.clone(), ("spruce_bast", 600.0)).is_none());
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
    let made = bind(haft, head, binding, 20e6).unwrap();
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
    let mut branch = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Rod {
            radius: 0.02,
            length: 0.9,
        },
    );
    let binding = strip(&mut branch, ("spruce_bast", 600.0)).unwrap();
    let made = bind(haft.clone(), head.clone(), binding.clone(), 20e6).unwrap();
    // Wraps of the strip's strength (20 MPa over its section), each gripping twice by friction.
    let Form::Block { size } = binding.form else {
        unreachable!()
    };
    let wraps = made.hold / (2.0 * FRICTION * 20e6 * size.y * size.z);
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
    assert!(bind(haft, head, short, 20e6).is_err());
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
    let made = bind(haft, flake, strip, 20e6).unwrap();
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
                    size: DVec3::new(0.9, 0.02, BARK),
                },
            );
            let edge = flake.edge;
            let made = bind_split(haft, flake, bast, 20e6, Some(1.8e6)).expect("binds");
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
            size: DVec3::new(0.9, 0.02, BARK),
        },
    );
    let edge = core.edge;
    let made = bind_split(haft, core, bast, 20e6, Some(1.8e6)).expect("binds");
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
