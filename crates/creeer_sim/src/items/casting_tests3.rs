//! Round-1 fix tests (REVIEW.md 14:02, items 1, 4-9): severed casting
//! halves keep their alloy law, born density never exceeds sound density
//! and born volume reflects the fill, finish is one-shot, a hotter mould
//! adds no heat, merge_pour's zero-mass contract, out-of-domain refusal,
//! and the friction sizing ratio. Written red first on the S6 tip.

use super::super::pool::LiquidPool;
use super::{CastingNode, effusivity_of, merge_pour};
use crate::items::kit::Densities;
use crate::solid::shapes;
use crate::solid::{FaceSurface, SolidBody, SolidCut};
use creeer_data::Data;
use creeer_math::glam::DVec3;

fn densities() -> Densities {
    Densities::from_data(&Data::base()).expect("base pack loads")
}

fn bronze_pool(
    mass: f64,
    temperature_k: f64,
    cu: f64,
    table: &creeer_materials::MaterialTable,
) -> LiquidPool {
    LiquidPool::from_element_masses(
        &[
            ("copper_c11000".to_owned(), cu * mass),
            ("tin_white".to_owned(), (1.0 - cu) * mass),
        ],
        temperature_k,
        table,
    )
    .expect("the pool forms")
}

fn freeze(
    node: &mut CastingNode,
    table: &creeer_materials::MaterialTable,
    alloys: &creeer_materials::alloy::AlloyTable,
    max_steps: usize,
) {
    for _ in 0..max_steps {
        if node.step(0.1, table, alloys).frozen {
            return;
        }
    }
    panic!("the pool did not freeze in {max_steps} steps");
}

fn sand_effusivity(d: &Densities) -> f64 {
    effusivity_of(d.material("fired_clay").expect("fired clay row"), 293.15)
}

/// Item 1 (sim half): severing a born casting in two — both halves keep
/// the alloy composition and the recorded cooling rate, so each half's
/// synthesised law resolves (before the fix both fell back to
/// `law("Cu-Sn-10") = None` and strikes refused).
#[test]
fn severed_casting_halves_keep_alloy_and_cooling() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    // A two-cell cavity (stacked boxes sharing the z=0 face).
    let lo = shapes::cell_box(
        DVec3::new(0.0, 0.0, -0.01),
        DVec3::new(0.03, 0.03, 0.01),
        FaceSurface::Natural,
    )
    .expect("lo cell");
    let hi = shapes::cell_box(
        DVec3::new(0.0, 0.0, 0.01),
        DVec3::new(0.03, 0.03, 0.01),
        FaceSurface::Natural,
    )
    .expect("hi cell");
    let volume = lo.volume + hi.volume;
    let area = 2.0 * (0.06 * 0.06 + 0.06 * 0.04 + 0.06 * 0.04);
    let sound = alloys
        .sound_density(&[
            ("copper_c11000".to_owned(), 0.9),
            ("tin_white".to_owned(), 0.1),
        ])
        .unwrap();
    let mut node = CastingNode::new(
        bronze_pool(sound * volume * 0.95, 1350.0, 0.9, table),
        area,
        sand_effusivity(&d),
        293.15,
        table,
        &alloys,
    )
    .unwrap();
    freeze(&mut node, table, &alloys, 5000);
    let (casting, _book) = node
        .finish(&[lo, hi], volume, table, &alloys)
        .expect("the two-cell cavity births a casting");
    assert!(
        !casting.alloy.is_empty(),
        "the born casting carries its alloy"
    );
    let law = d.law_for_solid(&casting).expect("the born law resolves");
    let mut severed = casting.clone();
    assert!(
        severed.apply(SolidCut::Sever { a: 0, b: 1 }).changed,
        "the shared-face bond severs"
    );
    let halves = severed.components_with_law(Some(&law));
    assert_eq!(halves.len(), 2, "two halves after the sever");
    for half in &halves {
        assert_eq!(
            half.alloy, casting.alloy,
            "each half keeps the parent's alloy composition"
        );
        assert_eq!(
            half.cooling_rate_k_s, casting.cooling_rate_k_s,
            "each half keeps the recorded cooling rate"
        );
        assert!(
            half.cooling_rate_k_s > 0.0,
            "the cooling rate was recorded at freezing"
        );
        assert!(
            d.law_for_solid(half).is_some(),
            "each half's law resolves (no strike refusal)"
        );
    }
}

/// Items 4+5 (sim book): a full mould's born density never exceeds the
/// sound density (porosity books the deficit; it is never floored away),
/// and a half-full mould births a half-volume casting — mass conserved
/// either way.
#[test]
fn born_density_never_exceeds_sound_and_half_fill_births_half_volume() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let cell = shapes::cell_box(
        DVec3::ZERO,
        DVec3::new(0.03, 0.03, 0.003),
        FaceSurface::Natural,
    )
    .expect("plate cell");
    let volume = cell.volume;
    let area = 2.0 * (0.06 * 0.06 + 0.06 * 0.006 + 0.06 * 0.006);
    let sound = alloys
        .sound_density(&[
            ("copper_c11000".to_owned(), 0.9),
            ("tin_white".to_owned(), 0.1),
        ])
        .unwrap();
    let birth = |poured: f64| {
        let mut node = CastingNode::new(
            bronze_pool(poured, 1350.0, 0.9, table),
            area,
            sand_effusivity(&d),
            293.15,
            table,
            &alloys,
        )
        .unwrap();
        freeze(&mut node, table, &alloys, 5000);
        node.finish(&[cell.clone()], volume, table, &alloys)
            .expect("the pool births")
    };
    // Full: poured at the cavity's sound mass (the server drain's book,
    // bulk_density ~ solid mix) — density must land at or below sound.
    let (full, full_book) = birth(sound * volume);
    assert!(
        full.density <= sound * (1.0 + 1e-9),
        "born density {:.1} must not exceed sound {sound:.1}",
        full.density
    );
    assert!(
        (0.0..=0.20).contains(&full_book.porosity),
        "porosity {} in [0, 0.20]",
        full_book.porosity
    );
    assert!(
        (full_book.porosity - (1.0 - full.density / sound)).abs() < 1e-9,
        "porosity is the density book's deficit"
    );
    assert!(
        (full.mass() - sound * volume).abs() < 1e-9,
        "mass conserved"
    );
    // Half: poured at half the sound mass — born volume reflects the fill.
    let (half, half_book) = birth(0.5 * sound * volume);
    assert!(
        half_book.born_volume_m3 < 0.60 * volume,
        "half-full born volume {:.3e} reflects the fill (< 60 % of {:.3e})",
        half_book.born_volume_m3,
        volume
    );
    assert!(
        half_book.born_volume_m3 > 0.30 * volume,
        "and is not a sliver: {:.3e}",
        half_book.born_volume_m3
    );
    assert!(
        half.density <= sound * (1.0 + 1e-9),
        "half born density {:.1} <= sound {sound:.1}",
        half.density
    );
    assert!(
        (half.mass() - 0.5 * sound * volume).abs() < 1e-9,
        "half mass conserved"
    );
}

/// Item 7: finish() is one-shot — a second call books nothing (no second
/// birth, no second riser feed); the pool and riser masses are untouched.
#[test]
fn finish_is_one_shot() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let cell = shapes::cell_box(
        DVec3::ZERO,
        DVec3::new(0.03, 0.03, 0.003),
        FaceSurface::Natural,
    )
    .expect("plate cell");
    let volume = cell.volume;
    let area = 2.0 * (0.06 * 0.06 + 0.06 * 0.006 + 0.06 * 0.006);
    let sound = alloys
        .sound_density(&[
            ("copper_c11000".to_owned(), 0.9),
            ("tin_white".to_owned(), 0.1),
        ])
        .unwrap();
    let mut node = CastingNode::new(
        bronze_pool(0.9 * sound * volume, 1350.0, 0.9, table),
        area,
        sand_effusivity(&d),
        293.15,
        table,
        &alloys,
    )
    .unwrap();
    node.set_riser(bronze_pool(0.05, 1350.0, 0.9, table), 0.02);
    freeze(&mut node, table, &alloys, 5000);
    let (_solid, book) = node
        .finish(&[cell], volume, table, &alloys)
        .expect("first finish");
    let (pool_after, riser_after) = (node.pool().mass(), node.riser_mass_kg());
    assert!(book.fed_kg > 0.0, "the riser fed the first birth");
    let second = node.finish(
        &[shapes::cell_box(
            DVec3::ZERO,
            DVec3::new(0.03, 0.03, 0.003),
            FaceSurface::Natural,
        )
        .unwrap()],
        volume,
        table,
        &alloys,
    );
    assert!(second.is_none(), "a second finish() is an explicit no-op");
    assert_eq!(node.pool().mass(), pool_after, "pool mass unchanged");
    assert_eq!(
        node.riser_mass_kg(),
        riser_after,
        "no second riser feed was booked"
    );
}

/// Item 8: a mould hotter than the pool creates no heat — the freeze
/// step's enthalpy floor must not jump the pool to the mould temperature.
#[test]
fn a_hotter_mould_adds_no_heat_through_the_floor() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let mut node = CastingNode::new(
        bronze_pool(0.2, 1350.0, 0.9, table),
        0.01,
        sand_effusivity(&d),
        1500.0,
        table,
        &alloys,
    )
    .expect("a node against a hot mould builds");
    let before = node.pool().temperature_k();
    let step = node.step(0.1, table, &alloys);
    assert!(
        (step.temperature_k - before).abs() < 1e-9,
        "temperature {} -> {} with a hotter mould (no heat from the floor clamp)",
        before,
        step.temperature_k
    );
    assert!(
        (node.pool().temperature_k() - before).abs() < 1e-9,
        "the pool bulk gained no heat"
    );
}

/// Item 9: merge_pour's contract — zero-mass merges produce no NaN
/// temperature and the return value matches the doc (true iff merged).
#[test]
fn merge_pour_zero_mass_contract() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let empty = |temp: f64| {
        LiquidPool::from_bulk(crate::items::Bulk {
            mass: 0.0,
            composition: vec![("copper_c11000".to_owned(), 1.0)],
            temperature: temp,
            specific_heat: 385.0,
            grain: 0.0,
            bulk_density: 8743.0,
            phase_fraction_solid: 0.0,
        })
    };
    // 0 + 0: nothing merges, nothing becomes NaN.
    let mut dst = empty(900.0);
    let merged = merge_pour(&mut dst, &empty(1200.0), table, &alloys);
    assert!(!merged, "0 + 0 pours nothing: false, per the contract");
    assert!(
        dst.temperature_k().is_finite() && dst.temperature_k() == 900.0,
        "dst untouched, temperature {} (no NaN)",
        dst.temperature_k()
    );
    // Empty dst + real bronze: merges, lands on the bronze temperature.
    let src = bronze_pool(0.1, 1350.0, 0.9, table);
    let mut dst = empty(900.0);
    assert!(
        merge_pour(&mut dst, &src, table, &alloys),
        "an empty dst still receives a real pour"
    );
    assert!(
        dst.temperature_k().is_finite(),
        "merged temperature is finite: {}",
        dst.temperature_k()
    );
    assert!(
        (dst.temperature_k() - 1350.0).abs() < 1.0,
        "empty dst adopts the pour temperature: {}",
        dst.temperature_k()
    );
    assert!((dst.mass() - 0.1).abs() < 1e-12, "mass merged whole");
}

/// Item 6 (sim half): a 25 % Sn pool — beyond the Cu-Sn curve domain —
/// freezes on the fallback curve but is refused at birth, and no alloy
/// law resolves for it anywhere (never the 12 % values under a new name).
#[test]
fn out_of_domain_casting_refuses_to_be_born() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let cell = shapes::cell_box(
        DVec3::ZERO,
        DVec3::new(0.03, 0.03, 0.003),
        FaceSurface::Natural,
    )
    .expect("plate cell");
    let volume = cell.volume;
    let area = 2.0 * (0.06 * 0.06 + 0.06 * 0.006 + 0.06 * 0.006);
    let composition = vec![
        ("copper_c11000".to_owned(), 0.75),
        ("tin_white".to_owned(), 0.25),
    ];
    assert!(
        d.alloy_law(&composition, 8600.0, 3.0).is_none(),
        "no alloy law resolves out of domain (not even the weighted mix)"
    );
    let mut node = CastingNode::new(
        bronze_pool(0.2, 1350.0, 0.75, table),
        area,
        sand_effusivity(&d),
        293.15,
        table,
        &alloys,
    )
    .expect("the weighted curve still freezes the pool");
    freeze(&mut node, table, &alloys, 5000);
    assert!(
        node.finish(&[cell], volume, table, &alloys).is_none(),
        "birth is refused out of domain: no Cu-Sn-25 casting at 12 % values"
    );
}

/// Item 2 (sizing half): with friction the value the
/// dominant-constituent facade resolves (steel-on-copper ~0.54, not the
/// pre-fix 0 on a synthesised id), the wedge sizing depth shrinks by the
/// denominator ratio sqrt(tan/(tan+mu)) (sizing.rs wedge integral). The
/// sizing rig is the shipped spruce wedge (ADR-0048's steel-axe depth,
/// unclamped at 241 J); the bronze resolution itself is pinned by the
/// server tool_friction_solid test.
#[test]
fn friction_shrinks_the_wedge_depth_by_the_denom_ratio() {
    use crate::items::{ContactProfile, Edge};
    use crate::solid::work::{Contact, apply_contact};
    use crate::solid::{SolidBase, StemRing};
    let d = densities();
    let log = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -0.6),
                    radius: 0.15,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.6),
                    radius: 0.15,
                },
            ],
            sides: 12,
            bark: true,
            r#gen: crate::solid::STEM_GEN,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    let law = d.law("spruce_green").expect("spruce law");
    // The friction the facade resolves for a steel head on the casting's
    // dominant constituent (copper): the packed pair value, never 0.
    let mu = d
        .friction("steel_hardened", "copper_c11000")
        .expect("steel-on-copper pair resolves");
    assert!(
        mu > 0.4,
        "constituent friction {mu} is the packed pair value"
    );
    let depth_at = |friction: f64| {
        let mut solid = log.clone();
        let hit = solid
            .raycast(DVec3::new(0.6, 0.0, 0.0), DVec3::NEG_X, 2.0)
            .expect("side hit");
        let contact = Contact {
            aim_dir: DVec3::ZERO,
            edge_dir: DVec3::ZERO,
            impulse_n_s: 0.0,
            profile: ContactProfile::Wedge(Edge {
                angle: 25.0_f64.to_radians(),
                length: 0.09,
                radius: 1.0e-5,
            }),
            hardness_pa: 6.0e9,
            energy_j: 241.0,
            friction,
        };
        let outcome = apply_contact(&mut solid, &law, hit, &contact).expect("the blow lands");
        match outcome.cut {
            SolidCut::Wedge { depth, .. } => depth,
            other => panic!("expected a wedge cut, got {other:?}"),
        }
    };
    let (free, gripped) = (depth_at(0.0), depth_at(mu));
    let tan_half = creeer_math::det::tan(12.5_f64.to_radians());
    let predicted = (tan_half / (tan_half + mu)).sqrt();
    println!(
        "wedge depth: mu=0 {free:.5} m, mu={mu:.3} {gripped:.5} m, ratio {:.3} (predicted {predicted:.3})",
        gripped / free
    );
    assert!(
        gripped < free,
        "friction must shrink the depth ({gripped} !< {free} at mu=0)"
    );
    assert!(
        ((gripped / free) - predicted).abs() < 0.15 * predicted,
        "depth ratio {:.3} tracks the denominator ratio {predicted:.3}",
        gripped / free
    );
}
