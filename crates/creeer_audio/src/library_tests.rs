//! The shipped sound data loads, every entry is in range, and what it names is there.

use crate::library::Library;

#[test]
fn the_shipped_sound_data_loads_and_names_what_is_there() {
    let lib = Library::base();
    assert!(!lib.matters.is_empty());
    // Every engineering material sounds, those with entries by them.
    let spruce = lib.matter("spruce_c24").unwrap();
    assert!((spruce.acoustic.loss - 0.008).abs() < 1e-12);
    assert!(spruce.creak.is_some());
    let granite = lib.matter("granite").unwrap();
    assert!(
        (granite.acoustic.loss - 0.005).abs() < 1e-12,
        "the solver's damping"
    );
    // Fasteners driven by what the data says.
    let nail = lib.driver("nail_75").unwrap();
    assert_eq!(nail.blows, 5);
    assert!(lib.driver("bast_lashing").is_none());
    // The fasteners named are the catalogue's (data/fasteners.ron).
    let fasteners =
        std::fs::read_to_string(creeer_data::locate::source_tree().join("fasteners.ron")).unwrap();
    for d in &lib.drivers {
        assert!(
            fasteners.contains(&format!("name: \"{}\"", d.fastener)),
            "{}",
            d.fastener
        );
    }
    // The grounds named are rocks (data/geology/rocks.ron), but for the default.
    let rocks =
        std::fs::read_to_string(creeer_data::locate::source_tree().join("geology/rocks.ron"))
            .unwrap();
    for g in lib.grounds.iter().filter(|g| g.rock != "default") {
        assert!(
            rocks.contains(&format!("name: \"{}\"", g.rock)),
            "{}",
            g.rock
        );
    }
    assert_eq!(lib.ground("basalt").rock, "default");
    assert_eq!(lib.ground("gravel").rock, "gravel");
}

/// M2 (audit-render-audio): `oak_green` and the four basts had no `loss:` row, so they
/// inherited the structure solver's stiffness-proportional `damping` c (s, calibrated at
/// 20 Hz as c = η/ω) *as* the loss factor η — a hundredfold too little damping. Green oak's
/// η is 0.02 (engineering.ron's green-woods comment) and bast's is 0.025 (its c of 2.0e-4
/// at 20 Hz: η = c·ω).
#[test]
fn oak_and_bast_loss_factors_are_the_acoustic_ones_not_the_solvers() {
    let lib = Library::base();
    let oak = lib.matter("oak_green").unwrap();
    assert!(
        (0.015..=0.03).contains(&oak.acoustic.loss),
        "oak_green loss {}",
        oak.acoustic.loss
    );
    for id in ["spruce_bast", "pine_bast", "birch_bast", "oak_bast"] {
        let bast = lib.matter(id).unwrap();
        assert!(
            (0.015..=0.035).contains(&bast.acoustic.loss),
            "{id} loss {}",
            bast.acoustic.loss
        );
    }
    // The mode it buys: a 3 m × 0.2 m oak bar's first bending mode dies in about two
    // seconds (T60 = ln(1000)/(π·f·η)), not the minutes the solver's c as η gave.
    use crate::modes::{Blow, Shape, bar};
    let shape = Shape::Bar {
        length: 3.0,
        width: 0.2,
        depth: 0.2,
        round: true,
    };
    let mass = oak.acoustic.density * shape.volume();
    let blow = Blow {
        along: 0.25,
        impulse: [0.0, 1.0, 0.0],
        contact: 1e-3,
    };
    let modes = bar(&oak.acoustic, &shape, mass, &blow, 0.0);
    let first = modes
        .as_slice()
        .iter()
        .min_by(|a, b| a.freq.total_cmp(&b.freq))
        .expect("the bar rings");
    let t60 = 6.908 / f64::from(first.decay);
    eprintln!("oak bar first mode {:.1} Hz, T60 {t60:.2} s", first.freq);
    assert!(
        (1.0..=4.0).contains(&t60),
        "oak bar first mode {:.1} Hz T60 {t60:.2} s",
        first.freq
    );
}

/// M6 (load side): every hearing field the settings are derived from must be finite and
/// in range — a NaN release or a −1000 dB floor used to load and poison the mixer.
#[test]
fn hearing_rejects_non_finite_or_insane_settings_fields() {
    use crate::library::Hearing;
    let shipped = Library::base().hearing.clone();
    assert!(shipped.validate().is_ok());
    let bad = |name: &str, mutate: &dyn Fn(&mut Hearing)| {
        let mut h = shipped.clone();
        mutate(&mut h);
        let err = h.validate().expect_err("a degenerate field loads");
        assert!(err.contains(name), "{name}: {err}");
    };
    bad("release", &|h: &mut Hearing| h.release = f64::NAN);
    bad("floor", &|h: &mut Hearing| h.floor = f64::NAN);
    bad("floor", &|h: &mut Hearing| h.floor = -1000.0);
    bad("headroom", &|h: &mut Hearing| h.headroom = f64::INFINITY);
    bad("window", &|h: &mut Hearing| h.window = f64::NAN);
    bad("threshold", &|h: &mut Hearing| {
        h.threshold = f64::NEG_INFINITY
    });
    bad("range", &|h: &mut Hearing| h.range = f64::NAN);
    bad("voices", &|h: &mut Hearing| h.voices = 0);
}

#[test]
fn a_body_is_known_by_its_stiffness_and_density() {
    let lib = Library::base();
    assert_eq!(lib.nearest(210e9, 7850.0).id, "steel_s235");
    assert_eq!(lib.nearest(50e9, 2650.0).id, "granite");
    assert!(lib.nearest(11e9, 450.0).id.starts_with("spruce"));
}
