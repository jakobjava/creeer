//! Decoding and indexing bounds for the edit log (split out for the 400-line limit).

use crate::edits::{Brush, Edit, Edits};
use creeer_math::glam::DVec3;

/// A saved log naming a brush no tool makes (a 1e9 m sphere, or a capsule 1e9 m long) is
/// refused at decode, promptly: indexing it would enumerate ~10^14 cells and hang the
/// process before any caller could apply its own size check.
#[test]
fn a_saved_edit_log_with_an_absurd_brush_is_refused() {
    let mut one = Edits::default();
    one.push(Edit::Dig(Brush::Sphere {
        center: DVec3::new(1.0, 2.0, 3.0),
        radius: 1.0,
    }));
    let mut bytes = one.to_bytes();
    // Header (20) + tag (1) + rock (2) + centre (24): the radius float.
    bytes[47..55].copy_from_slice(&1e9_f64.to_le_bytes());
    assert!(
        Edits::from_bytes(&bytes).is_err(),
        "a 1e9 m sphere must be refused, not indexed"
    );
    let mut tunnel = Edits::default();
    tunnel.push(Edit::Dig(Brush::Capsule {
        a: DVec3::ZERO,
        b: DVec3::new(1.0, 0.0, 0.0),
        radius: 1.0,
    }));
    let mut bytes = tunnel.to_bytes();
    // Header (20) + tag (1) + rock (2) + a (24): b.x.
    bytes[47..55].copy_from_slice(&1e9_f64.to_le_bytes());
    assert!(
        Edits::from_bytes(&bytes).is_err(),
        "a 1e9 m capsule must be refused, not indexed"
    );
}

/// A brush spanning too many index cells to enumerate (here radius 300 m, ~37^3 cells) is
/// kept on the always-scanned list instead: indexing it returns at once, and it still
/// applies in log order among the indexed edits around it.
#[test]
fn a_brush_too_wide_to_index_still_applies_in_order() {
    let p = DVec3::new(1.0e5, 2.0e5, 3.0e5);
    let mut edits = Edits::default();
    edits.push(Edit::Dig(Brush::Sphere {
        center: p,
        radius: 1.0,
    }));
    edits.push(Edit::Fill(
        Brush::Sphere {
            center: p,
            radius: 300.0,
        },
        5,
    ));
    // Inside the small dig but also inside the later fill: the fill wins (later edit).
    assert!(
        edits.density(p, -1.0) < 0.0,
        "the wide fill applies after the dig"
    );
    assert_eq!(Edits::material(edits.log(), p, 0.0), Some(5));
    edits.push(Edit::Dig(Brush::Sphere {
        center: p,
        radius: 2.0,
    }));
    assert!(
        edits.density(p, -1.0) > 0.0,
        "a later dig overrides the wide fill"
    );
    // Replacing the wide edit with a small one re-indexes it in place.
    edits.replace(
        1,
        Edit::Fill(
            Brush::Sphere {
                center: p + DVec3::X * 100.0,
                radius: 1.0,
            },
            6,
        ),
    );
    assert_eq!(Edits::material(edits.log(), p, 0.0), None);
    assert_eq!(
        Edits::material(edits.log(), p + DVec3::X * 100.0, 0.0),
        Some(6)
    );
}

/// `affecting` answers from the spatial index (or a short scan for huge boxes): either
/// way it is exactly the edits a scan of the whole log with the same predicate returns,
/// in log order — wide brushes, sub-cell brushes and far boxes included.
#[test]
fn affecting_matches_a_scan_of_the_whole_log() {
    use crate::edits::round;
    // A small deterministic scatter of edits around the origin.
    let mut state = 0x1234_5678u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % 2000) as f64 - 1000.0
    };
    let mut edits = Edits::default();
    for k in 0..300 {
        let c = DVec3::new(next(), next(), next());
        let radius = [0.05, 0.4, 1.0, 3.0, 12.0][k % 5];
        let brush = if k % 3 == 0 {
            Brush::Capsule {
                a: c,
                b: c + DVec3::new(next() * 0.05, next() * 0.05, 0.0),
                radius,
            }
        } else {
            Brush::Sphere { center: c, radius }
        };
        edits.push(if k % 4 == 0 {
            Edit::Fill(brush, u16::try_from(k % 7).expect("small"))
        } else {
            Edit::Dig(brush)
        });
    }
    // One brush too wide to index (the always-scanned list).
    edits.push(Edit::Fill(
        Brush::Sphere {
            center: DVec3::ZERO,
            radius: 300.0,
        },
        3,
    ));
    let scan = |lo: DVec3, hi: DVec3, cell: f64| -> Vec<Edit> {
        let reach = round(cell);
        edits
            .log()
            .iter()
            .filter(|e| {
                let (blo, bhi) = e.brush().bounds();
                e.brush().radius() >= 0.5 * cell
                    && (blo - reach).cmple(hi).all()
                    && (bhi + reach).cmpge(lo).all()
            })
            .copied()
            .collect()
    };
    for (lo, hi, cell) in [
        (DVec3::splat(-10.0), DVec3::splat(10.0), 0.125),
        (DVec3::splat(-10.0), DVec3::splat(10.0), 4.0),
        (DVec3::splat(-10.0), DVec3::splat(10.0), 0.0),
        (
            DVec3::new(-900.0, 800.0, -950.0),
            DVec3::new(-850.0, 850.0, -900.0),
            1.0,
        ),
        (DVec3::splat(-5000.0), DVec3::splat(5000.0), 32.0),
        (DVec3::splat(1.0e6), DVec3::splat(1.0e6 + 10.0), 0.125),
    ] {
        assert_eq!(
            edits.affecting(lo, hi, cell),
            scan(lo, hi, cell),
            "box {lo:?}..{hi:?} cell {cell}"
        );
    }
}

/// Meshing a chunk must not cost more because of edits a continent away: the edit log
/// grows append-only for the life of a world, and chunk builds used to scan all of it,
/// about seven times over. The chunk is coarse (level 9, 512 m): its box spans more
/// index cells than a young log has edits, which is where the whole-log fallback and the
/// repeated per-build scans taxed every chunk. Ignored (timing): run in release.
#[test]
#[ignore = "slow: measurement: run in release with --nocapture"]
fn mesh_chunk_cost_does_not_grow_with_far_edits() {
    use crate::chunk::ChunkKey;
    use crate::{Planet, Terrain};
    use std::time::Instant;
    let terrain =
        Terrain::new(Planet::load(&creeer_data::Data::base(), "planets/home.ron").expect("loads"));
    let up = DVec3::new(0.2, 0.9, -0.4).normalize();
    let surface = up * (terrain.planet().datum.radius(up) + terrain.surface_height(up));
    let key = ChunkKey::containing(surface, 9);
    let (east, _) = crate::geology::deposits::tangent_frame(up);
    let warm = |t: &Terrain| {
        let _ = t.mesh_chunk(key);
    };
    let timed = |t: &Terrain| {
        warm(t);
        let start = Instant::now();
        for _ in 0..20 {
            let _ = t.mesh_chunk(key);
        }
        start.elapsed().as_secs_f64() * 1e3 / 20.0
    };
    let empty = timed(&terrain);
    // The edits a chunk build fetches (about seven times over per chunk): timed apart
    // from meshing itself, which would hide the scan.
    let timed_edits = |t: &Terrain| {
        let start = Instant::now();
        for _ in 0..200 {
            let _ = t.chunk_edits(key);
        }
        start.elapsed().as_secs_f64() * 1e3 / 200.0
    };
    let empty_edits = timed_edits(&terrain);
    // 50,000 edits 100 km away: a mature world's worth of digging elsewhere.
    for k in 0..50_000 {
        let c = surface
            + east * 100_000.0
            + east * f64::from(k % 100)
            + up * f64::from(k / 100 % 100) * 0.3;
        terrain.edit(Edit::Dig(Brush::Sphere {
            center: c,
            radius: 0.2,
        }));
    }
    let far = timed(&terrain);
    let far_edits = timed_edits(&terrain);
    println!("mesh_chunk: {empty:.3} ms empty log, {far:.3} ms with 50,000 far edits");
    println!("chunk_edits: {empty_edits:.4} ms empty, {far_edits:.4} ms with far edits");
    assert!(
        far_edits < empty_edits * 4.0 + 0.05,
        "far edits tax every chunk build: {empty_edits:.4} ms vs {far_edits:.4} ms"
    );
    assert!(
        far < empty * 4.0 + 2.0,
        "far edits tax meshing: {empty:.3} ms vs {far:.3} ms"
    );
}

/// One blow after a long history must not re-clone the whole edit log: the snapshot the
/// density hot path reads is refreshed after every version bump, and used to deep-clone
/// the log plus its spatial index under the write lock. Ignored (timing): run in release.
#[test]
#[ignore = "slow: measurement: run in release with --nocapture"]
fn density_after_one_blow_does_not_clone_the_log() {
    use crate::{Planet, Terrain};
    use std::time::Instant;
    let make = || {
        Terrain::new(Planet::load(&creeer_data::Data::base(), "planets/home.ron").expect("loads"))
    };
    let blow_and_read = |t: &Terrain, p: DVec3| {
        t.edit(Edit::Dig(Brush::Sphere {
            center: p,
            radius: 0.2,
        }));
        t.density(p)
    };
    let cost = |t: &Terrain, p: DVec3| {
        let _ = t.density(p); // warm any snapshot
        let start = Instant::now();
        for _ in 0..50 {
            let _ = blow_and_read(t, p);
        }
        start.elapsed().as_secs_f64() * 1e3 / 50.0
    };
    let young = make();
    let up = DVec3::new(0.2, 0.9, -0.4).normalize();
    let surface = up * (young.planet().datum.radius(up) + young.surface_height(up));
    let p = surface + up;
    let young_cost = cost(&young, p);
    // A mature world: 50,000 edits spread over 20 km of index cells, 100 km away.
    let mature = make();
    let (east, north) = crate::geology::deposits::tangent_frame(up);
    for k in 0..50_000 {
        let a = f64::from(k % 250) * 80.0;
        let b = f64::from(k / 250 % 200) * 80.0;
        mature.edit(Edit::Dig(Brush::Sphere {
            center: surface + east * (100_000.0 + a) + north * b,
            radius: 0.2,
        }));
    }
    let mature_cost = cost(&mature, p);
    println!("blow+density: {young_cost:.4} ms young log, {mature_cost:.4} ms after 50,000 edits");
    assert!(
        mature_cost < young_cost * 4.0 + 0.25,
        "a blow's snapshot refresh grows with the log: {young_cost:.4} ms vs {mature_cost:.4} ms"
    );
}

/// An up-to-date client asks every tick which edits were replaced in their place since it
/// last looked; with nothing replaced that must cost nothing, not a scan of the whole
/// prefix it was already told about. Ignored (timing): run in release with --nocapture.
#[test]
#[ignore = "slow: measurement: run in release with --nocapture"]
fn replaced_since_when_up_to_date_costs_nothing() {
    use std::time::Instant;
    let mut small = Edits::default();
    for k in 0..10 {
        small.push(Edit::Dig(Brush::Sphere {
            center: DVec3::new(f64::from(k), 0.0, 0.0),
            radius: 0.5,
        }));
    }
    let mut big = Edits::default();
    for k in 0..50_000 {
        big.push(Edit::Dig(Brush::Sphere {
            center: DVec3::new(f64::from(k % 250) * 80.0, f64::from(k / 250) * 80.0, 0.0),
            radius: 0.5,
        }));
    }
    let per_call = |e: &Edits| {
        let seq = e.replacement_seq();
        let told = e.len();
        // Warm once, then time many up-to-date asks (the result is always empty).
        assert!(e.replaced_since(seq, told).is_empty());
        let start = Instant::now();
        for _ in 0..200 {
            let _ = e.replaced_since(seq, told);
        }
        start.elapsed().as_secs_f64() * 1e3 / 200.0
    };
    let (small_ms, big_ms) = (per_call(&small), per_call(&big));
    println!("replaced_since up to date: {small_ms:.5} ms (10 edits), {big_ms:.5} ms (50,000)");
    assert!(
        big_ms < small_ms * 4.0 + 0.005,
        "an up-to-date ask scans the log prefix: {small_ms:.5} ms vs {big_ms:.5} ms"
    );
}

/// Replacing one edit any number of times retains replacement history bounded by the log
/// (one stamp per edit), not by the number of replacements: a long digging session must
/// not grow memory (or every snapshot clone) per blow landed.
#[test]
fn replacing_one_edit_many_times_keeps_its_history_bounded() {
    let mut edits = Edits::default();
    edits.push(Edit::Dig(Brush::Sphere {
        center: DVec3::new(1.0, 2.0, 3.0),
        radius: 1.0,
    }));
    for _ in 0..100_000 {
        edits.replace(
            0,
            Edit::Dig(Brush::Sphere {
                center: DVec3::new(1.0, 2.0, 3.0),
                radius: 2.0,
            }),
        );
    }
    // One stamp per edit: a hundred thousand replacements of the one edit report it
    // once, and nothing since the current sequence.
    assert_eq!(edits.replaced_since(0, edits.len()), [0]);
    assert_eq!(edits.replacement_seq(), 100_000);
    assert!(
        edits
            .replaced_since(edits.replacement_seq(), edits.len())
            .is_empty()
    );
}
