//! Unit tests for `spark_fx`: determinism, scaling, cone ejection, gravity/drag,
//! blackbody cooling colour progression, pool cap, and invalid-input guards.

use super::*;
use creeer_render::DebugLines;

#[test]
fn count_scales_and_clamps_with_energy() {
    assert_eq!(burst_count(0.01), MIN_BURST_COUNT);
    assert_eq!(burst_count(0.5), 11);
    assert_eq!(burst_count(1.2), 18);
    assert_eq!(burst_count(5.0), MAX_BURST_COUNT);
    assert_eq!(burst_count(100.0), MAX_BURST_COUNT);
}

#[test]
fn non_positive_or_non_finite_energy_spawns_nothing() {
    let mut fx = SparkFx::new();
    fx.spawn(DVec3::ZERO, DVec3::Y, 0.0);
    fx.spawn(DVec3::ZERO, DVec3::Y, -2.0);
    fx.spawn(DVec3::ZERO, DVec3::Y, f64::NAN);
    fx.spawn(DVec3::ZERO, DVec3::Y, f64::INFINITY);
    fx.spawn(DVec3::new(f64::NAN, 0.0, 0.0), DVec3::Y, 1.0);
    assert!(fx.is_empty());
}

#[test]
fn deterministic_burst_and_hemisphere_ejection() {
    let mut a = SparkFx::new();
    let mut b = SparkFx::new();
    let at = DVec3::new(6_371_000.0, 2.0, -3.0);
    let n = DVec3::new(1.0, 0.0, 0.0);
    a.spawn(at, n, 1.5);
    b.spawn(at, n, 1.5);
    assert_eq!(a.len(), b.len());
    assert_eq!(a.len(), burst_count(1.5));
    // Every initial velocity points strictly into the outward normal hemisphere.
    for s in &a.sparks {
        assert!(
            s.vel.dot(n) > 0.0,
            "spark must eject outward around normal, got dot={}",
            s.vel.dot(n)
        );
    }

    let (mut la, mut lb) = (DebugLines::default(), DebugLines::default());
    a.step(0.05);
    b.step(0.05);
    a.draw(&mut la);
    b.draw(&mut lb);
    let (mut va, mut vb) = (Vec::new(), Vec::new());
    la.write_vertices(at, &mut va);
    lb.write_vertices(at, &mut vb);
    assert_eq!(va, vb, "same burst input must produce identical streaks");
    assert_eq!(la.len(), a.len());
}

#[test]
fn ballistic_gravity_and_lifetime_expire_sparks() {
    let mut fx = SparkFx::new();
    fx.spawn(DVec3::ZERO, DVec3::Y, 1.0);
    let initial_vy_sum: f64 = fx.sparks.iter().map(|s| s.vel.y).sum();
    fx.step(0.1);
    let after_vy_sum: f64 = fx.sparks.iter().map(|s| s.vel.y).sum();
    assert!(after_vy_sum < initial_vy_sum, "gravity + drag reduce vy");
    assert!(!fx.is_empty());

    // Advance past max lifetime (0.42 s).
    for _ in 0..8 {
        fx.step(0.08);
    }
    assert!(fx.is_empty(), "all sparks must cool and expire");
}

#[test]
fn blackbody_cooling_shifts_from_hot_yellow_white_to_orange_red() {
    let hot_k = cooling_temp_k(1850.0, 0.0);
    let cool_k = cooling_temp_k(1850.0, 0.72);
    assert!(hot_k > 1800.0 && cool_k < 950.0 && cool_k > 800.0);

    let hot = creeer_art::blackbody::glow_srgb(hot_k).expect("visible above Draper");
    let cool = creeer_art::blackbody::glow_srgb(cool_k).expect("visible above Draper");
    // Green and blue drop steeply as blackbody cools from ~1850 K to ~900 K.
    assert!(
        hot.0[1] > cool.0[1],
        "hotter spark has brighter green channel: {hot:?} vs {cool:?}"
    );
    assert!(
        hot.0[0] >= cool.0[0],
        "red stays dominant while cooling: {hot:?} vs {cool:?}"
    );
}

#[test]
fn pool_cap_never_exceeded() {
    let mut fx = SparkFx::new();
    for k in 0..30 {
        fx.spawn(DVec3::new(0.0, f64::from(k) * 0.01, 0.0), DVec3::Y, 5.0);
        assert!(fx.len() <= MAX_SPARKS);
    }
    assert_eq!(fx.len(), MAX_SPARKS);
}

#[test]
fn spark_audio_spec_scales_with_energy_and_rejects_non_positive() {
    use crate::sounds_blows::spark_burst_spec;
    assert!(spark_burst_spec(DVec3::ZERO, 0.0, 1).is_none());
    assert!(spark_burst_spec(DVec3::ZERO, -0.5, 1).is_none());
    assert!(spark_burst_spec(DVec3::ZERO, f64::NAN, 1).is_none());
    assert!(spark_burst_spec(DVec3::new(f64::INFINITY, 0.0, 0.0), 1.0, 1).is_none());

    let low = spark_burst_spec(DVec3::ZERO, 0.25, 42).expect("positive energy sounds");
    let high = spark_burst_spec(DVec3::ZERO, 2.0, 42).expect("higher energy sounds");
    assert!(high.peak > low.peak, "higher spark energy is louder");
    assert!(
        high.click.corner >= 2000.0 && high.click.contact <= 1.0e-4,
        "spark click stays crisp and high-frequency"
    );
    // Synthesize a few samples to verify finite non-silent audio output.
    let mut voice = creeer_audio::voice::Voice::new(high, 48_000.0, 0);
    let mut energy = 0.0_f64;
    for _ in 0..4800 {
        let s = voice.sample();
        assert!(s.is_finite());
        energy += f64::from(s * s);
    }
    assert!(energy > 0.0, "spark audio voice must produce sound");
}
