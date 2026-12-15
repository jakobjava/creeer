//! Version 7: machines kept as their abstract selves.

use super::tests::parked_scene;
use super::*;
use crate::abstraction::snapshot::{Snapshot, StretchNumbers};
use creeer_math::glam::DVec3;

const V7: &[u8] = include_bytes!("fixtures/v7_f7_world.bin");

/// The parked scene and two machines: one abstract mid-stretch, one active.
fn machine_scene() -> Save {
    let mut save = parked_scene();
    let stretch = StretchNumbers {
        rates: vec![-0.0116, 0.0116, 0.0057],
        trends: vec![(0, -1e-7, 0.0), (0, 1e-7, 0.0), (1, -3e-4, 7.25)],
        at: 1405.0,
        began: 1420.0,
        ends: 1780.5,
    };
    let abstract_one = Snapshot {
        abstract_mode: true,
        time: 1500.0,
        amounts: vec![120.5, 59.5, 7.25],
        stretch: Some(stretch),
        measured: Some((
            1405.0,
            vec![-0.0116, 0.0116, 0.0057],
            vec![121.4, 58.6, 6.8],
        )),
        scale: vec![0.0116, 0.0116, 0.0057],
        fast: vec![1, 2, 3, 4],
    };
    let active = Snapshot {
        abstract_mode: false,
        time: 30.0,
        amounts: vec![150.0, 30.0, 0.0],
        stretch: None,
        measured: None,
        scale: Vec::new(),
        fast: Vec::new(),
    };
    save.machines = vec![
        SavedMachine {
            id: 1,
            kind: "powerhouse".into(),
            at: DVec3::new(1e5, 2e5, -3e5),
            born: 12,
            snapshot: abstract_one,
        },
        SavedMachine {
            id: 4,
            kind: "powerhouse".into(),
            at: DVec3::new(-1.5, 0.25, 4e5),
            born: 900,
            snapshot: active,
        },
    ];
    save
}

#[test]
#[ignore = "slow: writes the version 7 fixture; tool run by hand only on a format change — overwrites the committed fixture bytes"]
fn write_v7_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v7_f7_world.bin"
    );
    std::fs::write(path, machine_scene().to_bytes()).unwrap();
}

#[test]
fn the_version_7_fixture_its_machines_are_refused() {
    // The F7 fixture's machines keep F7's 3 stocks; this game keeps 10, so the fixture is
    // refused at decode, naming the machine — not migrated (that would invent stocks the
    // F7 writer never had) and never restored into a panic. Its bytes stay untouched as
    // regression bytes.
    match Save::from_bytes(V7) {
        Err(SaveError::Damaged(why)) => assert!(
            why.contains("machine 0") && why.contains("amounts has 3") && why.contains("keeps 10"),
            "{why}"
        ),
        other => panic!("expected Damaged naming the machine, got {other:?}"),
    }
    // Damaged in its machines: refused.
    for cut in [V7.len() - 1, V7.len() - 40] {
        assert!(Save::from_bytes(&V7[..cut]).is_err(), "cut at {cut}");
    }
}

/// A machine in the shape today's powerhouse keeps: 10 stocks (2 tank volumes, 3 species
/// moles, 3 heat stores, air, reactor temperature), a stretch of 10 rates and 10 trends,
/// and the last probe's 10 rates and 10 stocks.
fn kept_machine() -> SavedMachine {
    let stocks: Vec<f64> = (0..10).map(f64::from).collect();
    SavedMachine {
        id: 7,
        kind: "powerhouse".into(),
        at: DVec3::new(1.0, 2.0, 3.0),
        born: 4,
        snapshot: Snapshot {
            abstract_mode: true,
            time: 1500.0,
            amounts: stocks.clone(),
            stretch: Some(StretchNumbers {
                rates: vec![0.01; 10],
                trends: vec![(0, 0.0, 0.0); 10],
                at: 1405.0,
                began: 1420.0,
                ends: 1780.5,
            }),
            measured: Some((1405.0, vec![0.01; 10], stocks)),
            scale: vec![0.01; 10],
            fast: vec![1, 2, 3],
        },
    }
}

/// The refusal `machine` meets on its way back in, as text.
fn refusal(machine: SavedMachine) -> String {
    let mut save = parked_scene();
    save.machines = vec![machine];
    match Save::from_bytes(&save.to_bytes()) {
        Err(SaveError::Damaged(why)) => why,
        other => panic!("expected Damaged, got {other:?}"),
    }
}

#[test]
fn a_machine_with_short_amounts_is_damaged_not_a_panic() {
    // The kept shape reads back as written.
    let kept = kept_machine();
    let mut save = parked_scene();
    save.machines = vec![kept.clone()];
    assert_eq!(
        Save::from_bytes(&save.to_bytes()).unwrap().machines,
        vec![kept]
    );

    for n in [0, 9] {
        let mut m = kept_machine();
        m.snapshot.amounts = vec![0.0; n];
        let why = refusal(m);
        assert!(
            why.contains("machine 0")
                && why.contains(&format!("amounts has {n}"))
                && why.contains("keeps 10"),
            "{why}"
        );
    }

    let mut m = kept_machine();
    m.kind = "reactor".into();
    let why = refusal(m);
    assert!(
        why.contains("machine 0") && why.contains("reactor") && why.contains("powerhouse"),
        "{why}"
    );

    let mut m = kept_machine();
    m.snapshot.stretch.as_mut().unwrap().rates = vec![0.0; 99];
    let why = refusal(m);
    assert!(
        why.contains("rates has 99") && why.contains("keeps 10"),
        "{why}"
    );

    let mut m = kept_machine();
    m.snapshot.stretch.as_mut().unwrap().trends = vec![(0, 0.0, 0.0)];
    let why = refusal(m);
    assert!(
        why.contains("trends has 1") && why.contains("keeps 10"),
        "{why}"
    );

    let mut m = kept_machine();
    m.snapshot.measured.as_mut().unwrap().1 = vec![0.0; 2];
    let why = refusal(m);
    assert!(
        why.contains("measured rates has 2") && why.contains("keeps 10"),
        "{why}"
    );

    let mut m = kept_machine();
    m.snapshot.amounts[3] = f64::NAN;
    let why = refusal(m);
    assert!(
        why.contains("amounts[3]") && why.contains("finite"),
        "{why}"
    );

    let mut m = kept_machine();
    m.snapshot.stretch.as_mut().unwrap().rates[2] = f64::INFINITY;
    let why = refusal(m);
    assert!(why.contains("rates[2]") && why.contains("finite"), "{why}");
}
