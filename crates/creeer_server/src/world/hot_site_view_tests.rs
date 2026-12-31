//! A vessel by a heap takes what its place there gives, and no more than the fire has.

use super::*;

const FUEL_K: f64 = 1100.0;

/// The cone of about 1.2 kg of loose charcoal.
fn cone() -> Cone {
    let (radius_m, height_m) = (0.18, 0.126);
    Cone {
        radius_m,
        height_m,
        volume_m3: PI * radius_m * radius_m * height_m / 3.0,
    }
}

/// A 10 cm pot with its middle `off` m east of the heap's axis and `high` m over the floor.
fn pot(off: f64, high: f64) -> Stand {
    Stand {
        offset: DVec3::new(off, high - 0.25 * cone().height_m, 0.0),
        half: DVec3::splat(0.05),
        turn: DQuat::IDENTITY,
        up: DVec3::Y,
        fuel: String::new(),
        wall: String::new(),
        gravity: 9.81,
    }
}

fn takes(stand: &Stand, charge_k: f64) -> Taken {
    taken(stand, (&cone(), 0.03), (FUEL_K, charge_k), (0.9, 0.9), 0.1)
}

/// The slope's patches make up the cone's whole skin, all facing out and up.
#[test]
fn the_slope_is_the_cones_skin() {
    let c = cone();
    let patches = slope(&c, DVec3::ZERO, DVec3::Y);
    let area: f64 = patches.iter().map(|p| p.area_m2).sum();
    let skin = PI * c.radius_m * (c.radius_m * c.radius_m + c.height_m * c.height_m).sqrt();
    assert!((area - skin).abs() < 1e-12 * skin, "{area} of {skin} m2");
    for p in &patches {
        assert!((p.normal.length() - 1.0).abs() < 1e-12);
        assert!(p.normal.y > 0.0 && p.normal.dot(DVec3::new(p.at.x, 0.0, p.at.z)) > 0.0);
    }
}

/// Far off the heap fills as much of the view as a distant patch of its size does.
#[test]
fn far_away_it_falls_with_the_square_of_the_distance() {
    let at = |off: f64| takes(&pot(off, 0.05), 300.0).radiation_w;
    let (near, far) = (at(20.0), at(40.0));
    assert!((near / far - 4.0).abs() < 0.1, "{near} W and {far} W");
    let steps: Vec<f64> = (0..12).map(|i| at(0.27 + 0.05 * f64::from(i))).collect();
    assert!(steps.windows(2).all(|w| w[1] < w[0]), "{steps:?}");
}

/// However near a face comes to the glow, it takes no more than a black room at the fire's heat would
/// give it, turned however.
#[test]
fn no_place_gives_more_than_the_fire_has() {
    let area = 6.0 * 0.01;
    let most = 0.9 * STEFAN_BOLTZMANN * det::pow(FUEL_K, 4.0) * area;
    for i in 0..60 {
        for high in [0.05, 0.1, 0.15, 0.2] {
            for turn in [0.0, 0.4, 0.8] {
                let mut p = pot(0.01 * f64::from(i), high);
                p.turn = DQuat::from_rotation_y(turn);
                let got = takes(&p, 300.0);
                assert!((0.0..=most).contains(&got.radiation_w), "{got:?}");
                assert!((0.0..=1.0 + 1e-12).contains(&got.open), "{got:?}");
            }
        }
    }
}

/// Among the coals it takes several times what it does beside them; as hot as they are, nothing.
#[test]
fn among_the_coals_it_is_heated_best() {
    let watts = |p: &Stand| {
        let got = takes(p, 500.0);
        got.radiation_w + got.contact_w_k * (FUEL_K - 500.0)
    };
    let (among, beside, off) = (
        watts(&pot(0.05, 0.05)),
        watts(&pot(0.25, 0.05)),
        watts(&pot(0.6, 0.05)),
    );
    assert!(
        among > 3.0 * beside && beside > 3.0 * off,
        "{among} {beside} {off}"
    );
    assert_eq!(takes(&pot(0.25, 0.05), FUEL_K).radiation_w, 0.0);
}

/// A heap burnt to nothing gives nothing, and no number comes out of it that is none.
#[test]
fn a_heap_burnt_away_gives_nothing() {
    let gone = Cone {
        radius_m: 0.0,
        height_m: 0.0,
        volume_m3: 0.0,
    };
    let got = taken(
        &pot(0.0, 0.05),
        (&gone, 0.03),
        (300.0, 900.0),
        (0.9, 0.9),
        0.1,
    );
    assert_eq!(
        (got.radiation_w, got.contact_w_k, got.open),
        (0.0, 0.0, 1.0)
    );
}
