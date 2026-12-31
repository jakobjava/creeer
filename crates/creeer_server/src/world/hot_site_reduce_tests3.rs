//! S3 continued (2): the production build path for an ore charge and
//! the invented-names made-up table arm. Split from
//! `hot_site_reduce_tests2.rs` for the 400-line limit; rig helpers
//! live in `hot_site_reduce_tests.rs` (`super::reduce_tests`).

use super::reduce_tests::{AMBIENT_K, GRAIN_M, kg, ore_bulk, ore_site, reduction_table};
use creeer_sim::items::Bulk;

#[test]
fn ore_charge_builds_a_stratified_site_through_production_build() {
    // The production build path (`build_hot_site`): a species-named ore
    // charge inside a crucible builds a site (4-layer stratified hearth,
    // reduction table attached) where S2 refused it for want of an alloy
    // curve, and the built site steps without panicking.
    use super::super::hot_site_build::build_hot_site;
    use creeer_math::glam::DVec3;
    use creeer_sim::items::{Form, Item, Piece};
    let d = super::reduce_tests::densities();
    let table = d.materials().clone();
    let reduction = reduction_table(&d);
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let mut bed = Bulk::of(charcoal, 0.2, 950.0);
    bed.grain = 0.03;
    let charge = ore_bulk(
        &[("Cu2CO3(OH)2(cr)", 0.5), ("C(gr)", 0.1)],
        GRAIN_M,
        AMBIENT_K,
    );
    // A hollow fired-clay cube crucible (the discover tests' staging).
    let mut piece = Piece::solid(
        "fired_clay",
        1900.0,
        Form::Block {
            size: DVec3::splat(0.06),
        },
    );
    piece.wall = 0.005;
    let _ = Item::Bulk(charge.clone());
    let top = std::f64::consts::PI * 0.075 * 0.075;
    let disc = super::super::hot_site_discover::Discovered {
        vessel: Some(super::super::hot_site_discover::Vessel {
            crucible: creeer_net::entity::EntityId(9001),
            piece,
            charge,
            pieces: false,
            on_heap: false,
        }),
        solid: creeer_net::entity::EntityId(9002),
        bed: creeer_net::entity::EntityId(9003),
        bed_bulk: bed,
        bed_row: "charcoal_wood".to_string(),
        solid_row: "fired_clay".to_string(),
        top_area_m2: top,
        solid_volume_m3: 0.02,
        surface_area_m2: 0.125,
        thickness_m: 0.1,
    };
    let mut site = build_hot_site(&disc, &d, &table, Some(&reduction))
        .expect("an ore charge builds a site (S3 lifts the S2 alloy-curve refusal)");
    let out = site.step(0.1, &table);
    println!(
        "production ore site: layers awake={} bed {:.0} C charge {:.0} C",
        out.asleep,
        out.bed_temperature_k - 273.15,
        out.charge_temperature_k - 273.15
    );
    assert!(!out.asleep, "the built ore site steps awake on a hot bed");
}

#[test]
fn invented_species_and_donor_names_convert_from_rows_alone() {
    // M4 proof: a made-up table naming a species no shipped row uses
    // (cuprite Cu2O(cr)) and an invented donor constituent ("ZzC")
    // converts with zero code change — the donor and gas names the
    // cycle books by are row data (the reductant/oxidised gas names
    // stay real hearth species: the shipped `Hearth` system subset
    // is fixed, `sys.index` lookup is API-forced). On the pre-fix
    // code the invented fields are unknown to the parser and the
    // donor lookup is the `"C(gr)"` literal, so this fails.
    use super::super::hot_site_data::ReductionTable;
    let text = r#"[
        (
            species: "Cu2O(cr)",
            kind: "reduction",
            density: "6100 kg/m^3",
            film: "0.05 m/s",
            diffusivity: "2e-5 m^2/s",
            surface_a: 200.0,
            activation: "70 kJ/mol",
            metal: "copper_c11000",
            metal_species: "Cu(cr)",
            metal_atoms: 2.0,
            co_per_mol: 1.0,
            carbon_per_mol: 0.5,
            reductant: "CO",
            oxidised: "CO2",
            donor: "ZzC",
        ),
    ]"#;
    let invented = ReductionTable::parse(text).expect("invented table parses");
    let d = super::reduce_tests::densities();
    invented
        .validate(d.materials())
        .expect("invented row validates");
    let charge = ore_bulk(&[("Cu2O(cr)", 0.5), ("ZzC", 0.2)], GRAIN_M, 1300.0);
    let (site, _) = ore_site(300.0, 40, charge);
    let site = site.with_reduction(invented);
    let table = d.materials().clone();
    let mut site = site;
    for _ in 0..1200 {
        site.step(0.1, &table);
    }
    let copper = kg(site.charge_bulk(), "copper_c11000");
    println!("invented-row arm: copper pool {copper:.4} kg from Cu2O + ZzC donor");
    assert!(
        copper > 0.01,
        "invented species + invented donor convert from row data alone ({copper:.4} kg)"
    );
}
