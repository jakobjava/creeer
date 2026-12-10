use super::*;
use creeer_math::codec::{Reader, Writer};
use creeer_math::glam::{DVec2, DVec3};

#[test]
fn box_volume_centroid_and_inertia_match_analytics() {
    let half = DVec3::new(0.5, 0.2, 0.1);
    let rho = 500.0;
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half,
            surface: FaceSurface::CutWood,
        },
        "spruce",
        rho,
        Some(DVec3::X),
    );
    let (mass, centroid, inertia) = solid.mass_properties();
    let expected_vol = 8.0 * half.x * half.y * half.z;
    assert!((solid.volume() - expected_vol).abs() < 1e-12);
    assert!((mass - expected_vol * rho).abs() < 1e-10);
    assert!(centroid.length() < 1e-12);
    let (lx, ly, lz) = (2.0 * half.x, 2.0 * half.y, 2.0 * half.z);
    assert!((inertia.x_axis.x - mass * (ly * ly + lz * lz) / 12.0).abs() < 1e-10);
    assert!((inertia.y_axis.y - mass * (lx * lx + lz * lz) / 12.0).abs() < 1e-10);
    assert!((inertia.z_axis.z - mass * (lx * lx + ly * ly) / 12.0).abs() < 1e-10);
}

#[test]
fn wedge_cut_conserves_volume_and_drives_bending_failure_toward_notch() {
    // A 30 cm diameter curved/leaned spruce stem segment (2 m tall, leaning +X by 0.12 m).
    let base = SolidBase::CurvedStem {
        rings: vec![
            StemRing {
                center: DVec3::new(0.0, 0.0, 0.0),
                radius: 0.16,
            },
            StemRing {
                center: DVec3::new(0.06, 0.0, 1.0),
                radius: 0.15,
            },
            StemRing {
                center: DVec3::new(0.12, 0.0, 2.0),
                radius: 0.14,
            },
        ],
        sides: 12,
        bark: true,
        r#gen: STEM_GEN,
    };
    let mut stem = SolidBody::from_base(base, "spruce", 450.0, Some(DVec3::Z));
    let v0 = stem.volume();
    let sec0 = stem
        .slice_section(DVec3::new(0.06, 0.0, 1.0), DVec3::Z)
        .expect("initial section");
    // 10-sided polygon area ~= 0.935 * pi * r^2
    assert!(sec0.area > 0.06 && sec0.area < 0.075);

    // Carve progressively deeper V-wedges from the +X side at z = 1.0 m.
    let mut removed_total = 0.0;
    let mut prev_area = sec0.area;
    let mut failed = false;
    let weight = 12_000.0; // ~1.2 t upper tree
    let load_at = DVec2::new(0.06, 0.0); // tree weight line at z=1
    for step in 1..=6 {
        let depth = 0.045 * f64::from(step);
        let res = stem.apply(SolidCut::Wedge {
            point: DVec3::new(0.06 + 0.15, 0.0, 1.0),
            into: DVec3::NEG_X,
            edge: DVec3::Y,
            depth,
            half_angle: std::f64::consts::FRAC_PI_6,
            half_width: 0.20,
            surface: FaceSurface::CutWood,
        });
        assert!(res.changed);
        removed_total += res.removed_volume;
        if let Some(sec) = stem.slice_section(DVec3::new(0.06, 0.0, 1.0), DVec3::Z) {
            assert!(sec.area <= prev_area + 1e-9);
            prev_area = sec.area;
            let u = sec.utilisation(weight, load_at, 40e6, 25e6);
            if u >= 1.0 {
                let (_pivot, way) = sec.hinge(load_at);
                // Because we cut from +X, the centroid shifted to -X, so load_at - centroid points +X!
                assert!(way.x > 0.5, "should fall toward notch (+X), got {way:?}");
                failed = true;
                break;
            }
        } else {
            failed = true;
            break;
        }
    }
    assert!(failed, "progressive notching must cause structural failure");
    // Exact mass conservation: V_before == V_after + sum(removed).
    assert!((v0 - (stem.volume() + removed_total)).abs() < 1e-11);
}

#[test]
fn plane_cut_splits_beam_into_two_owned_fragments_with_exact_roundtrip() {
    let mut beam = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.10, 0.10, 1.0),
            surface: FaceSurface::Bark,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    );
    let v0 = beam.volume();
    let kerf = 0.004;
    // Cleave along the grain (normal = +X) to split into two 98 mm half-planks!
    let res = beam.apply(SolidCut::Plane {
        point: DVec3::ZERO,
        normal: DVec3::X,
        kerf,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    assert!(res.changed);
    let expected_kerf = kerf * 0.20 * 2.0;
    assert!((res.removed_volume - expected_kerf).abs() < 1e-10);

    let mut comps = beam.connected_components();
    assert_eq!(comps.len(), 2, "full plane cut must separate into 2 pieces");
    let v_sum: f64 = comps.iter().map(SolidBody::volume).sum();
    assert!((v0 - (v_sum + res.removed_volume)).abs() < 1e-10);

    // Recenter each piece and verify the SolidSpec round-trips its cells bit-identically.
    for comp in &mut comps {
        comp.recenter();
        let spec = comp.spec();
        let mut w = Writer::new();
        w.put(&spec);
        let bytes = w.finish();
        let mut r = Reader::new(&bytes);
        let decoded: codec::SolidSpec = r.get().expect("decode spec");
        let replayed = SolidBody::from_spec(decoded);
        assert!((replayed.volume() - comp.volume()).abs() < 1e-12);
        assert_eq!(replayed.cells().len(), comp.cells().len());
        // The stored truth (vertices, faces, tags) round-trips exactly;
        // volume/centroid/bounds are derived and rebuilt by `from_mesh`.
        for (a, b) in replayed.cells().iter().zip(comp.cells()) {
            assert_eq!(a.vertices, b.vertices, "round-trip vertices differ");
            assert_eq!(a.faces, b.faces, "round-trip faces differ");
            assert!((a.volume - b.volume).abs() < 1e-12);
        }
    }
}

#[test]
fn peel_bark_locally_converts_bark_to_cut_wood_and_conserves_volume() {
    let mut log = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -0.5),
                    radius: 0.12,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.5),
                    radius: 0.12,
                },
            ],
            sides: 10,
            bark: true,
            r#gen: STEM_GEN,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    );
    let bark0 = log.bark_fraction();
    assert!(bark0 > 0.7);
    let v0 = log.volume();
    let res = log.apply(SolidCut::Peel {
        point: DVec3::new(0.12, 0.0, 0.0),
        radius: 0.16,
        depth: 0.004,
    });
    assert!(res.changed);
    assert!(res.removed_volume > 0.0);
    assert!(res.bark_removed > 0.0);
    assert!(log.bark_fraction() < bark0);
    assert!((v0 - (log.volume() + res.removed_volume)).abs() < 1e-12);
}

#[test]
fn bore_prism_punches_hole_and_physics_hulls_obey_strict_budget() {
    let mut block = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.25, 0.25, 0.25),
            surface: FaceSurface::CutWood,
        },
        "oak",
        700.0,
        Some(DVec3::Z),
    );
    let v0 = block.volume();
    // Punch three bores and several wedges so visual cell count exceeds MAX_PHYSICS_HULLS.
    let mut removed = 0.0;
    for &(x, y) in &[(-0.10, 0.0), (0.10, 0.0), (0.0, 0.10)] {
        let res = block.apply(SolidCut::Bore {
            point: DVec3::new(x, y, -0.25),
            axis: DVec3::Z,
            radius: 0.03,
            depth: 0.55,
            sides: 6,
            surface: FaceSurface::CutWood,
        });
        assert!(res.changed);
        removed += res.removed_volume;
    }
    assert!((v0 - (block.volume() + removed)).abs() < 1e-10);
    assert!(
        block.cells().len() > MAX_PHYSICS_HULLS,
        "expected > {MAX_PHYSICS_HULLS} visual cells, got {}",
        block.cells().len()
    );
    let (_, centroid, _) = block.mass_properties();
    let hulls = block.physics_hulls(centroid);
    assert!(!hulls.is_empty());
    assert!(
        hulls.len() <= MAX_PHYSICS_HULLS,
        "physics hulls {} exceeded strict budget {MAX_PHYSICS_HULLS}",
        hulls.len()
    );
}

#[test]
fn raycast_hits_carved_wedge_interior_as_cut_wood() {
    let mut block = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.2, 0.2, 0.2),
            surface: FaceSurface::Bark,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    );
    block.apply(SolidCut::Wedge {
        point: DVec3::new(0.2, 0.0, 0.0),
        into: DVec3::NEG_X,
        edge: DVec3::Y,
        depth: 0.10,
        half_angle: std::f64::consts::FRAC_PI_4,
        half_width: 0.25,
        surface: FaceSurface::CutWood,
    });
    // Ray along -X through the center of the carved notch should hit deeper than x=0.2 and see CutWood!
    let hit = block
        .raycast(DVec3::new(0.5, 0.0, 0.02), DVec3::NEG_X, 2.0)
        .expect("should hit notch wall");
    assert!(
        hit.point.x < 0.19,
        "hit should be inside notch: {:?}",
        hit.point
    );
    assert_eq!(hit.surface, FaceSurface::CutWood);
}

#[test]
fn work_plan_derives_notch_cleave_saw_peel_and_rock_hardness_from_physics() {
    use crate::items::{ContactProfile, Edge};
    let log = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -0.6),
                    radius: 0.12,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.6),
                    radius: 0.12,
                },
            ],
            sides: 10,
            bark: true,
            r#gen: STEM_GEN,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    );
    let wood = WorkMaterial::wood(4.0e6);
    let hit_side = log
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit");
    let axe = WorkTool {
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1e-5,
        }),
        hardness: 6.0e9,
        energy: 95.0,
    };
    // 1. Edge perpendicular to grain (+Y vs +Z) -> Notch!
    let p_notch = plan_cut(&log, wood, hit_side, DVec3::NEG_X, DVec3::Y, axe).expect("notch");
    assert_eq!(p_notch.kind, WorkKind::Notch);

    // 2. Edge aligned with grain (+Z vs +Z) -> Cleave (stone-age plank splitting)!
    let p_cleave = plan_cut(&log, wood, hit_side, DVec3::NEG_X, DVec3::Z, axe).expect("cleave");
    assert_eq!(p_cleave.kind, WorkKind::Cleave);

    // 3. Grazing aim along bark surface -> Peel!
    let p_peel = plan_cut(
        &log,
        wood,
        hit_side,
        DVec3::new(-0.2, 0.0, 0.98).normalize(),
        DVec3::Y,
        axe,
    )
    .expect("peel");
    assert_eq!(p_peel.kind, WorkKind::Peel);

    // 4. Bow saw (Toothed) -> Saw!
    let data = creeer_data::Data::base();
    let tools = crate::tools::Tool::all(&data).expect("tools");
    let bow_saw = tools.iter().find(|t| t.name == "bow_saw").expect("bow_saw");
    let saw_tool = WorkTool {
        profile: bow_saw.contact_profile(),
        hardness: bow_saw.hardness,
        energy: 60.0,
    };
    let p_saw = plan_cut(&log, wood, hit_side, DVec3::NEG_X, DVec3::Y, saw_tool).expect("saw");
    assert_eq!(p_saw.kind, WorkKind::Saw);
    // And bow_saw converts to a real Item whose head has a Toothed ContactProfile!
    let saw_item = bow_saw.to_item();
    assert!(matches!(
        saw_item.head().expect("head").contact(),
        ContactProfile::Toothed { .. }
    ));

    // 5. Soft wooden stick cannot chip chert (enforces striker hardness)!
    let rock = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.10),
            surface: FaceSurface::Natural,
        },
        "chert",
        2600.0,
        None,
    );
    let chert_mat = WorkMaterial::stone(7.0e9, 200e6);
    let rock_hit = rock
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("rock hit");
    let soft_stick = WorkTool {
        profile: ContactProfile::Blunt { tip_radius: 0.015 },
        hardness: 3.5e7,
        energy: 40.0,
    };
    assert!(
        plan_cut(
            &rock,
            chert_mat,
            rock_hit,
            DVec3::NEG_X,
            DVec3::Y,
            soft_stick
        )
        .is_err()
    );
}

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

/// ADR-00XX (rule e): a client replica applying the same 200 change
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

/// ADR-00XX: load time is O(cells), not O(cuts): a solid played through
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
    assert!(t500 < 0.01, "500-cut decode must stay millisecond-scale: {t500}s");
}

/// ADR-00XX (rule g): a sub-sliver cell left beside its parent merges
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
        body.cells().iter().all(|c| c.volume >= super::ops::SLIVER_VOL),
        "no sliver may survive a change"
    );
    assert!(
        (v0 - (body.volume() + res.removed_volume)).abs() < 1e-12,
        "mass must be conserved through settle"
    );
}

/// ADR-00XX migration: pre-v18 spec bytes (base + log, incl. the deleted
/// `KeepComponent`) replay once in `save/solids.rs` to the same fragment
/// the old runtime would have kept.
#[test]
fn shape_truth_legacy_spec_migrates_once_to_current_cells() {
    // Legacy layout: base tag, cuts vec, material, density, grain flag.
    let mut w = Writer::new();
    w.u8(0); // Box
    w.put(&DVec3::new(0.10, 0.10, 1.0));
    w.put(&FaceSurface::Bark);
    w.varint(2);
    // Plane full cut along X (tag 1, extent flag 0).
    w.u8(1);
    w.put(&DVec3::ZERO);
    w.put(&DVec3::X);
    w.f64(0.004);
    w.u8(0);
    w.put(&FaceSurface::CutWood);
    // KeepComponent (tag 4) near +X half.
    w.u8(4);
    w.put(&DVec3::new(0.05, 0.0, 0.0));
    w.bytes_with_length(b"spruce");
    w.f64(450.0);
    w.u8(1);
    w.put(&DVec3::Z);
    let bytes = w.finish();
    let migrated = crate::save::solids::migrate_legacy_spec(&bytes).expect("migrate");
    // The same solid played today: plane cut, keep the +X component.
    let mut today = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.10, 0.10, 1.0),
            surface: FaceSurface::Bark,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    );
    today.apply(SolidCut::Plane {
        point: DVec3::ZERO,
        normal: DVec3::X,
        kerf: 0.004,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    let frags = today.connected_components();
    assert_eq!(frags.len(), 2);
    let kept = frags
        .iter()
        .max_by(|a, b| {
            a.cells()[0]
                .centroid
                .x
                .total_cmp(&b.cells()[0].centroid.x)
        })
        .expect("+X fragment");
    assert_eq!(migrated.material, "spruce");
    assert_eq!(migrated.density, 450.0);
    assert_eq!(migrated.grain, Some(DVec3::Z));
    assert_eq!(migrated.cells().len(), kept.cells().len());
    for (a, b) in migrated.cells().iter().zip(kept.cells()) {
        assert_eq!(a.vertices, b.vertices, "migrated vertices differ");
        assert_eq!(a.faces, b.faces, "migrated faces differ");
    }
    assert!(!migrated.is_recipe(), "migrated solid holds cells, not a log");
}
