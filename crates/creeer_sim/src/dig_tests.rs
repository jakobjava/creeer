use super::*;
use crate::strike;
use crate::tools::Recipe;
use creeer_data::Data;
use creeer_terrain::geology::rocks::RockTable;

const G: f64 = 9.81;
/// Hardened tool steel (`tools.ron`) and a chert head's hardness from its minerals.
const STEEL: f64 = 6.0e9;

fn rocks() -> RockTable {
    RockTable::from_data(&Data::base()).expect("rocks")
}

/// A ground's mean hardness, specific energy and whether it is solid.
fn ground(rocks: &RockTable, name: &str) -> (f64, f64, bool) {
    let id = rocks.rock(name).expect(name);
    let r = &rocks.rocks[usize::from(id)];
    (
        mean_hardness(rocks.hardnesses(id)),
        excavation_energy(r.strength, r.density, G),
        matches!(r.strength, Strength::Solid { .. }),
    )
}

/// The catalogue's pickaxe's blow: its energy into ground that does not give (J).
fn pick_blow() -> f64 {
    let tools = Recipe::all(&Data::base()).expect("tools");
    let s = strike::swing_of(
        tools[0].mass,
        tools[0].gyration,
        tools[0].carry,
        tools[0].strike,
    );
    0.5 * s.mass * s.speed * s.speed
}

#[test]
fn every_rock_has_a_strength_and_its_minerals_a_hardness() {
    let rocks = rocks();
    for m in &rocks.minerals {
        assert!(m.hardness > 1e7 && m.hardness < 3e10, "{}", m.name);
    }
    for r in &rocks.rocks {
        let e = excavation_energy(r.strength, r.density, G);
        assert!(e > 1e3 && e < 5e8, "{}: {e} J/m³", r.name);
    }
}

/// The G3.2 S0 ore rocks (docs/research/g3-metal-casting.md §4 S0): an oxide
/// copper rock graded in malachite/cuprite (the crucible loop's ore; the
/// sulphide porphyry stays for a later milestone) and a tin vein rock graded
/// in cassiterite, each at a deposit-average grade a player can work with.
#[test]
fn the_g32_ore_rocks_carry_workable_grades() {
    let rocks = rocks();
    let grade = |rock: &str, element: &str| {
        rocks.element_fraction(
            rocks.rock(rock).expect(rock),
            creeer_materials::elements::atomic_number(element).expect(element),
        )
    };
    let cu = grade("oxide copper ore", "Cu");
    assert!((0.01..0.04).contains(&cu), "oxide Cu {cu}");
    let sn = grade("tin vein ore", "Sn");
    assert!((0.005..0.012).contains(&sn), "vein Sn {sn}");
    for name in ["oxide copper ore", "tin vein ore"] {
        let r = &rocks.rocks[usize::from(rocks.rock(name).expect(name))];
        assert!(r.ore, "{name} is an ore");
        assert!(!r.graded.is_empty(), "{name} grades its ore minerals");
        assert!(r.breaks.is_some(), "{name} is a solid rock");
    }
    // Cuprite, the oxide zone's other copper mineral, is in the pack.
    assert!(
        rocks.minerals.iter().any(|m| m.name == "cuprite"),
        "cuprite mineral"
    );
}

#[test]
fn loose_soil_takes_a_tillage_tools_specific_draft() {
    // McKyes 1985: 20–100 kPa in loam.
    let (_, soil, solid) = ground(&rocks(), "soil");
    assert!(!solid);
    assert!((20e3..100e3).contains(&soil), "{soil}");
}

#[test]
fn a_blow_digs_by_the_specific_energy_relation() {
    let rocks = rocks();
    let energy = pick_blow();
    assert!((150.0..400.0).contains(&energy), "{energy} J");
    let chert = mean_hardness(rocks.hardnesses(rocks.rock("chert").expect("chert")));
    let mut volumes = Vec::new();
    for name in ["granite", "sandstone", "soil"] {
        let (hard, e_s, solid) = ground(&rocks, name);
        for (head, tip) in [(STEEL, 0.003), (chert, 0.003)] {
            let eta = efficiency(tip, head, hard, solid);
            let v = dug(energy, eta, e_s);
            // The law itself: the volume's specific energy is e_s / η.
            assert!((energy * eta / v - e_s).abs() < 1e-9 * e_s);
            volumes.push((name, head, v));
        }
    }
    let v = |name: &str, head: f64| {
        (volumes.iter())
            .find(|x| x.0 == name && x.1.to_bits() == head.to_bits())
            .map(|x| x.2)
            .expect("measured")
    };
    // A pick in soil: about a litre a blow; on granite under a cubic centimetre.
    assert!(
        (3e-4..3e-3).contains(&v("soil", STEEL)),
        "{}",
        v("soil", STEEL)
    );
    assert!(v("granite", STEEL) < 1e-6, "{}", v("granite", STEEL));
    // Weaker rock gives more; a chert head, harder than steel, breaks granite better.
    assert!(v("sandstone", STEEL) > 2.0 * v("granite", STEEL));
    assert!(v("granite", chert) > v("granite", STEEL));
    // In loose ground the head's hardness does not matter.
    assert!((v("soil", chert) - v("soil", STEEL)).abs() < 1e-15);
}

#[test]
fn a_blunt_face_breaks_less_than_a_point() {
    let sharp = efficiency(0.0, STEEL, 8e9, true);
    assert!((efficiency(BLUNT, STEEL, 8e9, true) - 0.5 * sharp).abs() < 1e-12);
    assert!(efficiency(0.04, STEEL, 8e9, true) < 0.06 * sharp);
}

#[test]
fn a_soft_head_barely_marks_hard_rock_and_wears_away() {
    let rocks = rocks();
    let granite = rocks.rock("granite").expect("granite");
    let (hard, e_s, _) = ground(&rocks, "granite");
    // Copper (annealed, 3 × 220 MPa) against granite's grains.
    let copper = 0.66e9;
    assert!(efficiency(0.003, copper, hard, true) < 0.05 * efficiency(0.003, STEEL, hard, true));
    let soft = wear(100.0, copper, rocks.hardnesses(granite), e_s);
    let steel = wear(100.0, STEEL, rocks.hardnesses(granite), e_s);
    assert!(soft > 5.0 * steel, "{soft} vs {steel}");
}

#[test]
fn a_stone_head_wears_faster_on_granite_than_on_sandstone() {
    let rocks = rocks();
    let chert = mean_hardness(rocks.hardnesses(rocks.rock("chert").expect("chert")));
    let wear_on = |name: &str, head: f64| {
        let id = rocks.rock(name).expect(name);
        let (_, e_s, _) = ground(&rocks, name);
        wear(100.0, head, rocks.hardnesses(id), e_s)
    };
    assert!(wear_on("granite", chert) > wear_on("sandstone", chert));
    // A steel pick's point loses about 0.2 mm³ a blow on granite (the one Archard law's calibration).
    let steel = wear_on("granite", STEEL) * pick_blow() / 100.0;
    assert!((0.05e-9..0.5e-9).contains(&steel), "{steel} m³");
    // Soil barely wears anything.
    assert!(wear_on("soil", STEEL) < 1e-3 * wear_on("granite", STEEL));
}

#[test]
fn abrasion_passes_between_its_regimes_continuously() {
    assert_eq!(abrasion(0.5, 1.0), SOFT);
    assert_eq!(abrasion(2.0, 1.0), 1.0);
    assert!((abrasion(0.8, 1.0) - SOFT).abs() < 1e-12);
    assert!((abrasion(1.2, 1.0) - 1.0).abs() < 1e-12);
    assert!(abrasion(1.0, 1.0) > SOFT && abrasion(1.0, 1.0) < 1.0);
}

#[test]
fn a_worn_edge_blunts_as_its_wedge_is_cut_back() {
    // A 30° edge 5 cm long: 1 mm³ lost leaves a flat sqrt(4·tan15°·1e-9/0.05) wide.
    let r = worn_tip(30f64.to_radians(), 0.05, 1e-9);
    let w = (4.0 * creeer_math::det::tan(15f64.to_radians()) * 1e-9 / 0.05).sqrt();
    assert!((r - 0.5 * w).abs() < 1e-15);
    assert_eq!(worn_tip(0.5, 0.05, 0.0), 0.0);
}

#[test]
fn a_dug_ores_composition_follows_its_grade() {
    let rocks = rocks();
    let ore = rocks.rock("porphyry copper ore").expect("ore");
    let mass =
        |c: &[(String, f64)], name: &str| (c.iter()).find(|(n, _)| n == name).map_or(0.0, |x| x.1);
    let average = rocks.composition(ore, 1.0);
    let core = rocks.composition(ore, 2.5);
    let rim = rocks.composition(ore, 0.0);
    for c in [&average, &core, &rim] {
        let total: f64 = c.iter().map(|x| x.1).sum();
        assert!((total - 1.0).abs() < 1e-12);
    }
    let (a, k) = (mass(&average, "chalcopyrite"), mass(&core, "chalcopyrite"));
    // 2.5 times the volume; the mass fraction a little less, the solid now denser.
    assert!(k > 2.3 * a && k < 2.5 * a, "{a} {k}");
    assert_eq!(mass(&rim, "chalcopyrite"), 0.0);
    // A rock without graded minerals keeps its own.
    let granite = rocks.rock("granite").expect("granite");
    assert_eq!(
        rocks.composition(granite, 2.0),
        rocks.composition(granite, 1.0)
    );
}

/// GS-2 (audit row 44): one wear law for wood and ground. The same
/// head (hardness, Pa) and blow energy (J) wear identically by the
/// wood path (`apply_contact`'s wear, multiplier 1.0) and the ground
/// path (`dig::wear` where its abrasive multiplier is 1.0: full
/// abrasion at a third of the reference specific energy) — to 1e-12
/// relative. At full abrasion on reference-strength ground digging's
/// multiplier is its calibrated rate (3.0), so its wear there is
/// exactly three times the bare law's — the former `WEAR` calibration,
/// unchanged.
#[test]
fn one_wear_law_for_wood_and_ground() {
    use crate::items::kit::Densities;
    use crate::items::{ContactProfile, Edge};
    use crate::solid::work::{Contact, apply_contact};
    use crate::solid::{FaceSurface, SolidBase, SolidBody};
    use creeer_math::glam::DVec3;

    let energy = 241.0;
    let head = STEEL;
    // Ground path: minerals twice as hard as the head abrade fully
    // (`abrasion` is 1.0 above 1.2×); at REFERENCE/3 the multiplier
    // (rate 3.0 × abrasion 1.0 × excavation/REFERENCE) is 1.0.
    let ground_wear = wear(
        energy,
        head,
        [(2.0 * head, 1.0)].into_iter(),
        REFERENCE / 3.0,
    );
    let bare = crate::solid::work::head_wear(energy, head, 1.0);
    assert!(
        (ground_wear - bare).abs() <= 1e-12 * bare,
        "ground {ground_wear} vs bare law {bare}"
    );
    // Digging's former calibration, folded into the multiplier: full
    // abrasion at reference strength wears exactly 3× the bare law.
    let reference_wear = wear(energy, head, [(2.0 * head, 1.0)].into_iter(), REFERENCE);
    assert!(
        (reference_wear - 3.0 * bare).abs() <= 1e-12 * bare,
        "reference ground {reference_wear} vs 3× bare {}",
        3.0 * bare
    );

    // Shipped-ground leg (round-1 minor 3): a steel head on granite at
    // its shipped specific energy — `dig::wear` must equal both the
    // former dig formula computed independently here and `head_wear`
    // at the same explicit multiplier, to 1e-12 relative.
    let rocks = rocks();
    let granite = rocks.rock("granite").expect("granite");
    let (_, e_s, _) = ground(&rocks, "granite");
    let abrasive_sum: f64 = rocks
        .hardnesses(granite)
        .map(|(h, f)| f * abrasion(h, head))
        .sum();
    let shipped = wear(energy, head, rocks.hardnesses(granite), e_s);
    let old_formula = 3e-3 * abrasive_sum * (e_s / REFERENCE) * energy / head;
    let via_law =
        crate::solid::work::head_wear(energy, head, 3.0 * abrasive_sum * (e_s / REFERENCE));
    println!(
        "granite leg: e_s {e_s:.3e} J/m³, abrasive {abrasive_sum:.4}, \
         dig {} m³, old formula {old_formula:.3e} m³",
        shipped
    );
    assert!(
        (shipped - old_formula).abs() <= 1e-12 * old_formula,
        "shipped ground {shipped} vs old formula {old_formula}"
    );
    assert!(
        (shipped - via_law).abs() <= 1e-12 * via_law,
        "shipped ground {shipped} vs head_wear {via_law}"
    );

    // Wood path: one square steel blow on a grained spruce block.
    let densities = Densities::from_data(&Data::base()).expect("base pack");
    let law = densities.law("spruce_green").expect("spruce law");
    let mut block = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.15, 0.6),
            surface: FaceSurface::Natural,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    let hit = block
        .raycast(DVec3::new(0.6, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit");
    let out = apply_contact(
        &mut block,
        &law,
        hit,
        &Contact {
            profile: ContactProfile::Wedge(Edge {
                angle: 25.0_f64.to_radians(),
                length: 0.09,
                radius: 1.0e-5,
            }),
            hardness_pa: head,
            friction: densities
                .friction("steel_s235", "spruce_green")
                .expect("steel pair"),
            aim_dir: DVec3::NEG_X,
            edge_dir: DVec3::Y,
            energy_j: energy,
            impulse_n_s: 0.0,
        },
    )
    .expect("the blow bites");
    assert!(out.removed_m3 > 0.0, "matter moved: wear is charged");
    println!(
        "241 J steel head: wood {} m³, ground {ground_wear:.3e} m³",
        out.wear_m3
    );
    assert!(
        (out.wear_m3 - ground_wear).abs() <= 1e-12 * ground_wear,
        "wood {} vs ground {ground_wear}",
        out.wear_m3
    );
}

#[test]
fn a_blow_into_soil_loads_a_binding_less_than_one_on_rock() {
    let rocks = rocks();
    let energy = pick_blow();
    let impulse = (2.0 * energy * 2.0, 0.002);
    let force = |name: &str| {
        let (hard, e_s, solid) = ground(&rocks, name);
        let v = dug(energy, efficiency(0.003, STEEL, hard, solid), e_s);
        peak_force(energy, v, impulse)
    };
    // In soil the head goes in about a tool's bite: the energy over 10 cm, a few kN; a stone
    // axe's bark binding holds about 7 kN (ADR-0030).
    assert!(force("soil") < 4e3, "{} N", force("soil"));
    assert!(force("granite") > 10.0 * force("soil"));
}
