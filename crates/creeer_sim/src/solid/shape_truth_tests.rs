//! ADR-0057 proofs: message application bit-identical over
//! 200 blows, load time independent of cut count, sliver settle, and
//! one-time legacy migration in `save/solids.rs`.

use super::*;
use creeer_math::codec::{Reader, Writer};
use creeer_math::glam::DVec3;

/// Bore-grid position `k`: three offset grids over the ±0.24 m square, so
/// hundreds of successive bores each meet some fresh matter.
fn bore_grid_xy(k: u32) -> (f64, f64) {
    let (pass, idx) = if k < 169 {
        (0, k)
    } else if k < 169 + 144 {
        (1, k - 169)
    } else {
        (2, k - 313)
    };
    let n: u32 = match pass {
        0 => 13,
        1 => 12,
        _ => 17,
    };
    let (step, off) = match pass {
        0 => (0.04, -0.24),
        1 => (0.04, -0.22),
        _ => (0.028, -0.224),
    };
    #[allow(clippy::cast_precision_loss)]
    let (i, j) = (idx % n, idx / n);
    #[allow(clippy::cast_precision_loss)]
    let (fx, fy) = (i as f64, j as f64);
    (off + step * fx, off + step * fy)
}

/// ADR-0057 (rule e): a client replica applying the same 200 change
/// messages through `apply_message` ends bit-identical to the server
/// solid, and a revision gap is refused (whole-shape resync) untouched.
#[test]
fn shape_truth_200_blows_bit_identical_and_gap_resyncs() {
    let base = SolidBase::Box {
        half: DVec3::splat(0.30),
        surface: FaceSurface::CutWood,
    };
    let mut server = SolidBody::from_base(base.clone(), "oak", 700.0, Some(DVec3::Z));
    let mut client = SolidBody::from_base(base, "oak", 700.0, Some(DVec3::Z));
    let mut sent = 0;
    for k in 0..200u32 {
        // A bore grid (13x13 at 40 mm, then the half-step offset grid):
        // every bore meets fresh matter, so every message bites.
        let (gx, gy) = bore_grid_xy(k);
        let cut = SolidCut::Bore {
            point: DVec3::new(gx, gy, 0.30),
            axis: DVec3::NEG_Z,
            radius: 0.015,
            depth: 0.62,
            sides: 8,
            surface: FaceSurface::CutWood,
        };
        let expected = client.revision;
        let res = server.apply(cut.clone());
        if res.changed {
            sent += 1;
            client
                .apply_message(expected, cut)
                .expect("revision follows");
        }
    }
    assert!(sent >= 190, "design cuts to bite: sent {sent}/200");
    assert_eq!(client.revision, server.revision);
    assert_eq!(client.spec(), server.spec(), "specs must be identical");
    let enc = |s: &SolidBody| {
        let mut w = Writer::new();
        w.put(&s.spec());
        w.finish()
    };
    assert_eq!(enc(&client), enc(&server), "wire bytes must match");
    // A gap (skipped message) is refused and leaves the replica untouched.
    let before = client.cells();
    let gap = client.apply_message(
        client.revision + 5,
        SolidCut::Bore {
            point: DVec3::new(0.0, 0.0, 0.30),
            axis: DVec3::NEG_Z,
            radius: 0.015,
            depth: 0.62,
            sides: 8,
            surface: FaceSurface::CutWood,
        },
    );
    assert_eq!(
        gap,
        Err(RevisionGap {
            expected: client.revision + 5,
            found: client.revision,
        })
    );
    assert_eq!(client.cells(), before, "gap must not mutate");
}

/// ADR-0057: load time is O(cells), not O(cuts): a solid played through
/// 500 cuts decodes about as fast as one played through 1.
#[test]
fn shape_truth_load_time_independent_of_cut_count() {
    use std::time::Instant;
    let decode = |solid: &SolidBody| {
        let mut w = Writer::new();
        w.put(&solid.spec());
        let bytes = w.finish();
        let t = Instant::now();
        let mut best = f64::INFINITY;
        for _ in 0..20 {
            let one = Instant::now();
            let spec: codec::SolidSpec = Reader::new(&bytes).get().expect("decode");
            let back = SolidBody::from_spec(spec);
            assert_eq!(back.cells().len(), solid.cells().len());
            best = best.min(one.elapsed().as_secs_f64());
        }
        let _ = t;
        best
    };
    let mut one_cut = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::splat(0.30),
            surface: FaceSurface::CutWood,
        },
        "oak",
        700.0,
        Some(DVec3::Z),
    );
    one_cut.apply(SolidCut::Wedge {
        point: DVec3::new(0.30, 0.0, 0.0),
        into: DVec3::NEG_X,
        edge: DVec3::Y,
        depth: 0.01,
        half_angle: 0.4,
        half_width: 0.05,
        surface: FaceSurface::CutWood,
    });
    let mut many_cuts = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::splat(0.30),
            surface: FaceSurface::CutWood,
        },
        "oak",
        700.0,
        Some(DVec3::Z),
    );
    for k in 0..500u32 {
        let (gx, gy) = bore_grid_xy(k);
        many_cuts.apply(SolidCut::Bore {
            point: DVec3::new(gx, gy, 0.30),
            axis: DVec3::NEG_Z,
            radius: 0.015,
            depth: 0.62,
            sides: 8,
            surface: FaceSurface::CutWood,
        });
    }
    assert!(many_cuts.revision > 100, "cuts must accumulate");
    let t1 = decode(&one_cut);
    let t500 = decode(&many_cuts);
    let (n1, n500) = (one_cut.cells().len(), many_cuts.cells().len());
    println!("decode 1-cut {t1:.6}s ({n1} cells), 500-cut {t500:.6}s ({n500} cells)");
    // Load costs O(cells) — the stored truth — never O(cuts): per-cell
    // decode is the same within noise, and the 500-cut load is bounded
    // by its cell count, not by replaying 500 clips.
    let per_cell = |t: f64, n: usize| t / (n.max(1) as f64);
    assert!(
        per_cell(t500, n500) < per_cell(t1, n1) * 10.0 + 1e-5,
        "per-cell decode grew: 1-cut {t1}s/{n1}, 500-cut {t500}s/{n500}"
    );
    assert!(
        t500 < 0.01,
        "500-cut decode must stay millisecond-scale: {t500}s"
    );
}

/// ADR-0057 (rule g): a sub-sliver cell left beside its parent merges
/// back (union convex) on the next change, mass conserved exactly.
#[test]
fn shape_truth_sliver_merges_back_mass_conserved() {
    use super::shapes::cell_box;
    let big = cell_box(
        DVec3::new(-0.00002, 0.0, 0.0),
        DVec3::new(0.09998, 0.1, 0.1),
        FaceSurface::CutWood,
    )
    .expect("big cell");
    // 0.04 mm sliver on the +X face: 8e-7 m3 < SLIVER_VOL, >= MIN_CELL_VOL.
    let sliver = cell_box(
        DVec3::new(0.10002, 0.0, 0.0),
        DVec3::new(0.00002, 0.1, 0.1),
        FaceSurface::CutWood,
    )
    .expect("sliver cell");
    assert!(sliver.volume < super::ops::SLIVER_VOL && sliver.volume > 0.0);
    let mut body = SolidBody::from_cells(vec![big, sliver], "oak", 700.0, Some(DVec3::Z));
    assert_eq!(body.cells().len(), 2);
    let v0 = body.volume();
    let res = body.apply(SolidCut::Wedge {
        point: DVec3::new(-0.1, 0.0, 0.0),
        into: DVec3::X,
        edge: DVec3::Y,
        depth: 0.01,
        half_angle: 0.4,
        half_width: 0.05,
        surface: FaceSurface::CutWood,
    });
    assert!(res.changed);
    assert!(
        body.cells()
            .iter()
            .all(|c| c.volume >= super::ops::SLIVER_VOL),
        "no sliver may survive a change"
    );
    assert!(
        (v0 - (body.volume() + res.removed_volume)).abs() < 1e-12,
        "mass must be conserved through settle"
    );
}

/// Review minor 7: split and flaked faces carry their own tags (so end
/// grain and fresh stone scars are told apart from saw cuts and untouched
/// stone). The tags are produced here at the apply/codec layer: a
/// `SolidCut::Plane` carrying `Split`/`Flaked` leaves stored faces so
/// tagged, and the spec codec preserves them. Emitting those surfaces
/// from cut planning (`solid/work.rs`) is W3-1's file — see AGENT_REPORT.
#[test]
fn split_and_flaked_faces_carry_their_tags() {
    let mut log = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.10, 0.10, 0.60),
            surface: FaceSurface::Bark,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    );
    // An along-grain split plane (normal across the grain, kerf thin).
    let split = log.apply(SolidCut::Plane {
        point: DVec3::ZERO,
        normal: DVec3::X,
        kerf: 0.0012,
        extent: None,
        surface: FaceSurface::Split,
    });
    assert!(split.changed);
    assert!(
        log.cells()
            .iter()
            .flat_map(|c| c.faces.iter())
            .any(|f| f.surface == FaceSurface::Split),
        "applied split must leave Split faces"
    );
    assert!(
        log.cells()
            .iter()
            .flat_map(|c| c.faces.iter())
            .any(|f| f.surface == FaceSurface::Bark),
        "the bark beside the split stays Bark"
    );
    // Spec round trip preserves both tags exactly (faces compared whole).
    let mut w = Writer::new();
    w.put(&log.spec());
    let spec: codec::SolidSpec = Reader::new(&w.finish()).get().expect("decode");
    let back = SolidBody::from_spec(spec);
    assert_eq!(
        back.cells()
            .iter()
            .flat_map(|c| c.faces.iter())
            .map(|f| f.surface)
            .collect::<Vec<_>>(),
        log.cells()
            .iter()
            .flat_map(|c| c.faces.iter())
            .map(|f| f.surface)
            .collect::<Vec<_>>()
    );
    // A flaked stone face is told apart from untouched Natural.
    let mut rock = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.10),
            surface: FaceSurface::Natural,
        },
        "chert",
        2600.0,
        None,
    );
    let flaked = rock.apply(SolidCut::Plane {
        point: DVec3::new(0.05, 0.0, 0.0),
        normal: DVec3::X,
        kerf: 0.001,
        extent: None,
        surface: FaceSurface::Flaked,
    });
    assert!(flaked.changed);
    assert!(
        rock.cells()
            .iter()
            .flat_map(|c| c.faces.iter())
            .any(|f| f.surface == FaceSurface::Flaked),
        "applied chip must leave Flaked faces"
    );
    assert!(
        rock.cells()
            .iter()
            .flat_map(|c| c.faces.iter())
            .any(|f| f.surface == FaceSurface::Natural),
        "untouched stone stays Natural beside the scar"
    );
}

/// LAWS 3/4 (W3-5): a lump solid is the same matter as the lump piece it
/// was promoted from. A piece `Lump { size }` is an ellipsoid, volume
/// (π/6)·size.x·size.y·size.z; the solid's cells over the same half
/// extents must measure that volume (not the bounding box's), for a
/// blocky lump, a thin flake and a rod-like lump alike — promotion
/// creates no mass. Bounds may exceed the nominal half extents only
/// by the faceting scale (the equal-volume convention `cell_frustum`
/// uses for stems), asserted at 5 %.
#[test]
fn lump_solid_volume_is_the_ellipsoid_piece_volume() {
    for size in [
        DVec3::new(0.14, 0.10, 0.06),
        DVec3::new(0.05, 0.04, 0.01),
        DVec3::new(0.20, 0.20, 0.20),
        DVec3::new(0.30, 0.05, 0.05),
    ] {
        let solid = SolidBody::from_base(
            SolidBase::Lump {
                half: size * 0.5,
                surface: FaceSurface::Natural,
            },
            "chert",
            2580.0,
            None,
        );
        let ellipsoid = std::f64::consts::PI / 6.0 * size.x * size.y * size.z;
        let got = solid.volume();
        assert!(
            (got - ellipsoid).abs() < 1e-12 * ellipsoid,
            "lump {size:?}: solid volume {got} vs ellipsoid {ellipsoid}"
        );
        let (lo, hi) = solid.bounds().expect("bounds");
        let ext = hi - lo;
        for a in 0..3 {
            let want = [size.x, size.y, size.z][a];
            assert!(
                (ext[a] - want).abs() < 0.05 * want,
                "lump {size:?}: axis {a} extent {} vs piece {want}",
                ext[a]
            );
        }
    }
}
