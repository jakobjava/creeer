use super::*;
use creeer_materials::MatterLaw;
use creeer_math::codec::{Reader, Writer};
use creeer_math::glam::{DVec2, DVec3};

/// One contact through the shared entry point, on a clone (plans never mutate
/// the caller's solid in these tests; the outcome carries the cut).
fn contact_cut(
    solid: &SolidBody,
    law: &MatterLaw,
    hit: SolidHit,
    aim: DVec3,
    edge: DVec3,
    tool: Contact,
) -> Result<WorkOutcome, &'static str> {
    apply_contact(
        &mut solid.clone(),
        law,
        hit,
        &Contact {
            aim_dir: aim,
            edge_dir: edge,
            ..tool
        },
    )
}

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

    let densities =
        crate::items::kit::Densities::from_data(&creeer_data::Data::base()).expect("base pack");
    let law = densities.law("spruce_green").expect("spruce law");
    let mut comps = beam.components(&law);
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
        for (a, b) in replayed.cells().iter().zip(comp.cells().iter()) {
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
    let densities =
        crate::items::kit::Densities::from_data(&creeer_data::Data::base()).expect("base pack");
    let wood = densities.law("spruce_green").expect("spruce law");
    let hit_side = log
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit");
    let axe = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1e-5,
        }),
        hardness_pa: 6.0e9,
        energy_j: 95.0,
        friction: densities
            .friction("steel_s235", "spruce_green")
            .expect("steel pair"),
    };
    // 1. Edge perpendicular to grain (+Y vs +Z) -> Notch!
    let p_notch = contact_cut(&log, &wood, hit_side, DVec3::NEG_X, DVec3::Y, axe).expect("notch");
    assert_eq!(p_notch.kind, WorkKind::Notch);

    // 2. Edge aligned with grain (+Z vs +Z) -> Cleave (stone-age plank splitting)!
    let p_cleave = contact_cut(&log, &wood, hit_side, DVec3::NEG_X, DVec3::Z, axe).expect("cleave");
    assert_eq!(p_cleave.kind, WorkKind::Cleave);

    // 3. Grazing aim along bark surface -> Peel!
    let p_peel = contact_cut(
        &log,
        &wood,
        hit_side,
        DVec3::new(-0.2, 0.0, 0.98).normalize(),
        DVec3::Y,
        axe,
    )
    .expect("peel");
    assert_eq!(p_peel.kind, WorkKind::Peel);

    // 4. Bow saw (Toothed) -> Saw!
    let data = creeer_data::Data::base();
    let tools = crate::tools::Recipe::all(&data).expect("tools");
    let bow_saw = tools.iter().find(|t| t.name == "bow_saw").expect("bow_saw");
    let saw_tool = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: bow_saw
            .item(&densities)
            .expect("saw item")
            .head()
            .expect("saw head")
            .contact(),
        hardness_pa: densities.hardness(&bow_saw.head_material).unwrap(),
        energy_j: 60.0,
        friction: densities
            .friction("steel_s235", "spruce_green")
            .expect("steel pair"),
    };
    let p_saw = contact_cut(&log, &wood, hit_side, DVec3::NEG_X, DVec3::Y, saw_tool).expect("saw");
    assert_eq!(p_saw.kind, WorkKind::Saw);
    // And bow_saw converts to a real Item whose head has a Toothed ContactProfile!
    let saw_item = bow_saw.item(&densities).expect("saw item");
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
    let chert_mat = densities.law("chert").expect("chert law");
    let rock_hit = rock
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("rock hit");
    let soft_stick = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Blunt { tip_radius: 0.015 },
        hardness_pa: 3.5e7,
        energy_j: 40.0,
        friction: densities.friction("chert", "chert").expect("chert pair"),
    };
    assert!(
        contact_cut(
            &rock,
            &chert_mat,
            rock_hit,
            DVec3::NEG_X,
            DVec3::Y,
            soft_stick
        )
        .is_err()
    );
}
