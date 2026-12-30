#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
use super::*;
use crate::analysis::spectrum;
use crate::offline::alone;

const RATE: f32 = 48_000.0;

fn lib() -> Library {
    Library::base()
}

fn rms_after(s: &[f32], from: f64) -> f32 {
    let w = &s[(from * f64::from(RATE)) as usize..];
    (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt()
}

#[test]
fn twice_the_heat_is_so_much_louder() {
    let l = lib();
    let a = alone(
        crate::fire::fire(&l, 1000.0, 0.01, 0.5, DVec3::ZERO, 3),
        RATE,
        0.8,
    );
    let b = alone(
        crate::fire::fire(&l, 2000.0, 0.01, 0.5, DVec3::ZERO, 3),
        RATE,
        0.8,
    );
    let db = 20.0 * (rms_after(&b, 0.2) / rms_after(&a, 0.2).max(1e-12)).log10();
    assert!(
        (db - 3.0).abs() < 0.5,
        "twice the heat came out {db:.2} dB louder, expected 3 dB"
    );
}

#[test]
fn moisture_crackles_and_dry_fuel_does_not() {
    let l = lib();
    let dry = alone(
        crate::fire::fire(&l, 1000.0, 0.01, 0.0, DVec3::ZERO, 3),
        RATE,
        1.0,
    );
    let wet = alone(
        crate::fire::fire(&l, 1000.0, 0.01, 1.0, DVec3::ZERO, 3),
        RATE,
        1.0,
    );
    let pops = |s: &[f32]| s.iter().filter(|x| x.abs() > 0.15).count();
    assert!(pops(&dry) == 0, "dry fuel crackles");
    assert!(pops(&wet) > 10, "wet fuel does not crackle");
}

#[test]
fn no_fire_no_sound() {
    let l = lib();
    let s = alone(
        crate::fire::fire(&l, 0.0, 0.01, 0.5, DVec3::ZERO, 3),
        RATE,
        0.5,
    );
    assert!(
        s.iter().all(|x| x.abs() < 1e-9),
        "a fire without heat sounds"
    );
}

#[test]
fn more_gas_flow_brightens_the_hiss() {
    let l = lib();
    let centroid = |flow: f64| -> f64 {
        let s = alone(
            crate::fire::fire(&l, 1000.0, flow, 0.5, DVec3::ZERO, 3),
            RATE,
            0.8,
        );
        let sp = spectrum(&s, RATE);
        let tot: f64 = sp.iter().map(|(f, x)| f * x * x).sum::<f64>();
        let w: f64 = sp.iter().map(|(_, x)| x * x).sum::<f64>();
        tot / w
    };
    let slow = centroid(0.01);
    let fast = centroid(0.1);
    assert!(
        fast > 1.2 * slow,
        "more flow should brighten the hiss: {slow:.0} to {fast:.0} Hz centroid"
    );
}
