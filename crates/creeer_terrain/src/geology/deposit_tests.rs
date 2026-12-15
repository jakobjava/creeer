//! Audit m4 item 3: deposit suppression by layer position, not rock id.
//!
//! Split out of `tests.rs` (397 of 400 lines at the base) per the brief.

use super::{Geology, Layer, Province};
use crate::Planet;
use crate::elevation::Octaves;
use crate::geology::deposits::DepositKind;
use crate::noise::Perlin;
use crate::tiles::TileKey;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

fn home() -> &'static Planet {
    static PLANET: OnceLock<Planet> = OnceLock::new();
    PLANET.get_or_init(|| {
        Planet::load(&creeer_data::Data::base(), "planets/home.ron").expect("loads")
    })
}

/// A province whose top rock id recurs at every depth: a deposit under it
/// must appear once the sample is below layer 0, and stay hidden inside
/// layer 0 (soil/mud cover semantics, by position). Comparing rock ids
/// instead suppressed the deposit at every depth.
#[test]
fn a_deposit_below_a_recurring_top_rock_still_appears() {
    let home = home();
    let rocks = home.geology.rocks.clone();
    let granite = rocks.rock("granite").expect("granite");
    let ore = rocks.rock("porphyry copper ore").expect("ore");
    let noise = |i: u64| Perlin::new(7 ^ 0x6765_6f6c_6f67_7900 ^ i.wrapping_mul(0x9e37));
    let geology = Geology {
        rocks,
        provinces: vec![Province {
            name: "test".to_owned(),
            elevation: (f64::NEG_INFINITY, f64::INFINITY),
            bias: 0.0,
            folds: None,
            column: vec![
                Layer {
                    rock: granite,
                    thickness: (0.3, 0.3),
                },
                Layer {
                    rock: granite,
                    thickness: (10.0, 10.0),
                },
                Layer {
                    rock: granite,
                    thickness: (f64::INFINITY, f64::INFINITY),
                },
            ],
        }],
        deposits: vec![DepositKind {
            name: "test ore".to_owned(),
            rock: ore,
            provinces: vec![0],
            elevation: (f64::NEG_INFINITY, f64::INFINITY),
            latitude: (0.0, std::f64::consts::FRAC_PI_2),
            level: 0,
            chance: 1.0,
            size: (100.0, 100.0),
            // Centre 5 m down with a 10 m vertical radius: the lens reaches
            // both inside the 0.3 m top layer and below it.
            thickness: (20.0, 20.0),
            depth: (5.0, 5.0),
            irregularity: 0.0,
        }],
        elevation: Arc::clone(&home.elevation),
        datum: home.datum,
        radius: home.elevation.radius,
        seed: 7,
        province_noise: Octaves {
            wavelength: 900_000.0,
            octaves: 2,
            gain: 0.5,
        },
        variation: 30_000.0,
        province_noises: vec![noise(0)],
        layer_noises: (100..116).map(noise).collect(),
        fold_noise: noise(200),
        outline_noise: noise(201),
        deposit_cache: Mutex::new(HashMap::new()),
    };
    let deposit = (0..6)
        .find_map(|face| {
            geology.generate_deposit(
                0,
                TileKey {
                    face,
                    level: 0,
                    i: 0,
                    j: 0,
                },
            )
        })
        .expect("chance 1.0 places a deposit");
    let up = deposit.center.normalize();
    let height = geology.elevation_at(up);
    let surface_radius = home.datum.radius(up) + height;
    // Sanity: both probe points are geometrically inside the deposit, and
    // the column rock is granite at both depths (the recurring id).
    let in_cover = up * (surface_radius - 0.1);
    assert!(
        deposit.hit(in_cover, &geology).is_some(),
        "0.1 m point in lens"
    );
    assert!(
        deposit.hit(deposit.center, &geology).is_some(),
        "centre in lens"
    );
    assert_eq!(geology.column_rock(0, in_cover, 0.1, 1.0), granite);
    assert_eq!(geology.column_rock(0, deposit.center, 5.0, 1.0), granite);
    // Inside layer 0 the deposit stays hidden under the cover.
    let covered = geology.sample(in_cover, height, &[deposit], 1.0);
    assert_eq!(covered.rock, granite);
    assert_eq!(covered.deposit, None);
    // Below layer 0 the same rock id no longer suppresses the deposit.
    let exposed = geology.sample(deposit.center, height, &[deposit], 1.0);
    assert_eq!(exposed.rock, ore);
    assert!(exposed.deposit.is_some());
}
