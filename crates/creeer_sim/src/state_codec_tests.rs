//! Fire step 9 fix round 1 codec tests: refractory raw books past
//! the damage saturation (the decoder must accept what the producer
//! emits), and hearth decode refusing mole vectors that do not fit
//! the species system (a corrupt save refuses at decode, never by
//! panicking downstream in `from_snapshot`).

use crate::fuel::{FuelLump, equiv_radius};
use crate::fuel_tests::mat;
use crate::hearth::{GasLump, HearthConfig, HearthLumpState, HearthState};
use crate::heat_state::{RefractoryObs, RefractorySnapshot, RefractoryState};
use creeer_math::codec::{Reader, Writer};

fn round_trip<T: creeer_math::codec::Encode + creeer_math::codec::Decode>(
    v: &T,
) -> Result<T, String> {
    let mut w = Writer::new();
    w.put(v);
    let bytes = w.finish();
    Reader::new(&bytes).get().map_err(|e| e.to_string())
}

#[test]
fn refractory_raw_books_past_saturation_round_trip_and_continue() {
    let granite = mat("granite");
    let row = granite
        .refractory
        .expect("granite carries a refractory row");
    let mut state = RefractoryState::new(Some(row), 800.0);
    let obs = |surface_k: f64, core_k: f64, mean_k: f64| RefractoryObs {
        row: Some(row),
        surface_k,
        core_k,
        mean_k,
        service_loss: 0.0,
    };
    // 220 inversion crossings (800 K <-> 900 K across the 846.15 K
    // quartz inversion): >101 completed cycles, raw inversion book
    // past 1.0 (row jump 0.01/cycle).
    for i in 0..220 {
        let mean = if i % 2 == 0 { 800.0 } else { 900.0 };
        state.update(obs(mean, mean, mean));
    }
    // 60 gradient episodes (800 K across the pair vs the 300 K shock
    // gradient), each banked by a calm step: raw banked book past 1.0.
    for _ in 0..60 {
        state.update(obs(1300.0, 500.0, 900.0));
        state.update(obs(900.0, 900.0, 900.0));
    }
    let snap = state.snapshot();
    println!(
        "raw books: cycles {} inversion {:.4} banked {:.4} damage {:.4}",
        snap.cycles,
        snap.inversion,
        snap.gradient_banked,
        state.damage()
    );
    assert!(
        snap.cycles > 101,
        "driven past 101 cycles ({})",
        snap.cycles
    );
    assert!(
        snap.inversion > 1.0,
        "raw inversion past the cap ({})",
        snap.inversion
    );
    assert!(
        snap.gradient_banked > 1.0,
        "raw banked past the cap ({})",
        snap.gradient_banked
    );
    assert_eq!(state.damage(), 1.0, "damage() saturates at the read");
    // The snapshot must decode: the producer's raw books are finite
    // and >= 0 (clamping happens only at the damage() read).
    let decoded: RefractorySnapshot = round_trip(&snap).expect("a produced snapshot must decode");
    assert_eq!(decoded, snap, "raw books survive the round trip exactly");
    let mut restored = RefractoryState::new(Some(row), 800.0);
    restored.restore(decoded);
    assert!(
        restored.snapshot().inversion > 1.0 && restored.snapshot().gradient_banked > 1.0,
        "restored raw books stay past the cap"
    );
    assert_eq!(restored.damage(), 1.0);
    // Continuation matches the uninterrupted wall's reads exactly.
    for i in 0..40 {
        let mean = if i % 2 == 0 { 900.0 } else { 800.0 };
        state.update(obs(mean, mean, mean));
        restored.update(obs(mean, mean, mean));
    }
    for _ in 0..10 {
        state.update(obs(1300.0, 500.0, 900.0));
        state.update(obs(900.0, 900.0, 900.0));
        restored.update(obs(1300.0, 500.0, 900.0));
        restored.update(obs(900.0, 900.0, 900.0));
    }
    assert_eq!(restored.snapshot(), state.snapshot());
    assert_eq!(restored.damage(), state.damage());
}

fn valid_state() -> HearthState {
    let material = mat("spruce_c24");
    let lump = FuelLump::new(
        1.0,
        &crate::heat_state::SolidHeat::uniform(800.0),
        &material,
        equiv_radius(1.0, material.density),
    );
    HearthState {
        cfg: HearthConfig {
            volume_m3: 0.05,
            ambient_k: 293.15,
            pressure_pa: 101_325.0,
            oxygen_mole_fraction: 0.21,
            bed_cross_section_m2: 0.02,
            wall_conductance_w_per_k: 1.0,
        },
        layers: vec![GasLump {
            moles: vec![0.8, 3.0, 0.0, 0.1, 0.2, 0.0, 0.0, 0.0],
            temperature_k: 900.0,
            pressure_pa: 101_325.0,
            volume_m3: 0.05,
        }],
        lumps: vec![HearthLumpState {
            lump: lump.state(),
            radius_m: equiv_radius(1.0, material.density),
            radiation_area_m2: 0.01,
            velocity_scale: 1.0,
        }],
        lump_fractions: vec![0.5],
        warm_layers: vec![None],
        warm_boud: vec![None],
    }
}

#[test]
fn hearth_decode_refuses_mole_vectors_that_do_not_fit_the_species() {
    let good = valid_state();
    let decoded: HearthState = round_trip(&good).expect("a valid state decodes");
    assert_eq!(decoded, good);
    let mut truncated = good.clone();
    truncated.layers[0].moles.truncate(7);
    let mut overlong = good.clone();
    overlong.layers[0].moles.push(1.0);
    let mut ragged = good.clone();
    ragged.layers.push(GasLump {
        moles: vec![1.0; 7],
        ..good.layers[0].clone()
    });
    ragged.warm_layers.push(None);
    ragged.warm_boud.push(None);
    let mut warm_bad = good.clone();
    warm_bad.warm_layers[0] = Some((vec![1.0; 3], 900.0));
    let mut boud_bad = good.clone();
    boud_bad.warm_boud[0] = Some(vec![1.0; 5]);
    for (name, bad) in [
        ("truncated moles", truncated),
        ("overlong moles", overlong),
        ("ragged layers", ragged),
        ("warm moles mismatch", warm_bad),
        ("boudouard warm mismatch", boud_bad),
    ] {
        assert!(
            round_trip::<HearthState>(&bad).is_err(),
            "{name} must refuse at decode, not panic downstream"
        );
    }
}
