//! Regression tests for audit-building-terrain B1/M5/M6 residuals (fix-audit-terrain):
//! chunk ids past a thousand kilometres, and the replacement journal behind
//! `Edits::replaced_since` answering exactly what a scan of the stamps answers.

use crate::chunk::ChunkKey;
use crate::edits::{Brush, Edit, Edits};
use creeer_math::glam::{DVec3, IVec3};
use std::collections::HashSet;

/// M6: level-0 chunk positions used to pack into 19 bits per coordinate, so ids wrapped
/// every 2,097,152 m and aliased on any planet over ~1,049 km radius (shipped giant radii
/// reach 7,000 km). Ids must stay distinct at antipodal surface points of a 2,000 km
/// planet (±500,000 chunks of 4 m) and at giant-planet extremes.
#[test]
fn chunk_ids_stay_unique_past_a_thousand_kilometres() {
    let at = |level: u8, x: i32, y: i32, z: i32| ChunkKey {
        level,
        pos: IVec3::new(x, y, z),
    };
    // The audit's colliding pairs at level 0.
    let xs = [-262_144, 0, 262_144, 524_288];
    let ids: HashSet<u64> = xs.iter().map(|&x| at(0, x, 0, 0).id()).collect();
    assert_eq!(ids.len(), xs.len(), "level-0 ids alias at {xs:?}");
    // A sweep across ±1,000,000 km at level 0 (100 m steps in chunk units, thinned),
    // every axis, plus the antipodes of a 2,000 km planet and a 7,000 km giant.
    let mut seen: HashSet<u64> = HashSet::new();
    let mut check = |key: ChunkKey| {
        assert!(seen.insert(key.id()), "id collision at {key:?}");
    };
    for level in [0u8, 1, 3, 9, 18] {
        for v in (-1_750_000..=1_750_000).step_by(99_991) {
            check(at(level, v, 0, 0));
            check(at(level, 0, v, 0));
            check(at(level, 0, 0, v));
        }
    }
    for v in [500_000, 1_750_000] {
        check(at(0, v, v, v));
        check(at(0, -v, -v, -v));
    }
    assert!(seen.len() > 300);
}

/// M5(c): `replaced_since` (journal fast path, stamp-scan fallback) must answer exactly
/// the edits a scan of the per-edit stamps answers, for every (seq, told) a client might
/// hold — including after enough replacements to evict the journal's retained window.
/// A mirror of the stamps is kept here as the reference.
#[test]
fn replaced_since_matches_a_scan_of_the_stamps() {
    let mut edits = Edits::default();
    let mut stamps: Vec<u64> = Vec::new();
    let mut seq = 0u64;
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let small = |v: usize| f64::from(u32::try_from(v).expect("small"));
    let brush = |k: usize| {
        Edit::Dig(Brush::Sphere {
            center: DVec3::new(small(k % 13), small(k % 7), 0.0),
            radius: 0.5,
        })
    };
    for k in 0..120 {
        edits.push(brush(k));
        stamps.push(0);
    }
    // Interleave appends and replacements far past any retained journal window.
    for round in 0..40_000 {
        let k = usize::try_from(next() % edits.len() as u64).expect("below the log length");
        let grown = brush(k + round);
        edits.replace(k, grown);
        seq += 1;
        stamps[k] = seq;
        if round % 997 == 0 {
            let told = edits.len();
            edits.push(brush(told));
            stamps.push(0);
        }
        if round % 5_000 == 0 || round == 39_999 {
            for ask_seq in [0, seq / 2, seq.saturating_sub(3), seq] {
                for told in [0, 1, stamps.len() / 2, stamps.len()] {
                    let want: Vec<usize> = stamps
                        .iter()
                        .take(told)
                        .enumerate()
                        .filter(|&(_, &at)| at > ask_seq)
                        .map(|(k, _)| k)
                        .collect();
                    assert_eq!(
                        edits.replaced_since(ask_seq, seq_told(&edits, told)),
                        want,
                        "seq {ask_seq} told {told} after {seq} replacements"
                    );
                }
            }
        }
    }
    assert_eq!(edits.replacement_seq(), seq);
}

/// `told` may exceed the log a client was shown only by construction in tests; the scan
/// clamps it. Mirrors `Iterator::take` clamping.
fn seq_told(edits: &Edits, told: usize) -> usize {
    told.min(edits.len())
}
