//! Marks on solids (research `g3-drafting-jig` §3.3/§4 step 1): a mark is
//! matter-data — body-local segments/dots carried in the spec, laid by a
//! point contact, pruned with the cells under them. Driving these through
//! `lay_mark`/`apply_contact` here; the player-action half (a held scribe
//! striking a slab) lives in the server's `marks_tests`.

use super::*;
use crate::items::{Edge, WorkingEnd};
use crate::solid::codec::SolidSpec;
use creeer_math::codec::{Reader, Writer};
use creeer_math::glam::DVec3;

/// A 400×200×50 mm slab, grain along X, top face at z = 25 mm.
fn slab(material: &str) -> SolidBody {
    SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.2, 0.1, 0.025),
            surface: FaceSurface::CutWood,
        },
        material,
        800.0,
        Some(DVec3::X),
    )
}

fn on_top(x: f64, y: f64) -> DVec3 {
    DVec3::new(x, y, 0.025)
}

#[test]
fn a_marked_spec_round_trips_bit_identical_including_marks() {
    let mut solid = slab("spruce_green");
    assert!(solid.lay_mark(on_top(-0.15, 0.0), on_top(-0.05, 0.0), MARK_LINE));
    assert!(solid.lay_mark(on_top(0.0, 0.05), on_top(0.0, 0.05), MARK_PRICK));
    assert!(solid.lay_mark(on_top(0.05, -0.05), on_top(0.15, -0.05), MARK_CHALK));
    let spec = solid.spec();
    let mut w = Writer::new();
    w.put(&spec);
    let bytes = w.finish();
    let decoded: SolidSpec = Reader::new(&bytes).get().expect("spec decodes");
    assert_eq!(decoded, spec, "spec (marks included) round-trips");
    assert_eq!(decoded.marks.len(), 3);
    assert_eq!(decoded.marks[0].style, MARK_LINE);
    assert_eq!(decoded.marks[1].style, MARK_PRICK);
    assert_eq!(decoded.marks[1].a, decoded.marks[1].b, "a prick is a dot");
    assert_eq!(decoded.marks[2].style, MARK_CHALK);
    let mut w2 = Writer::new();
    w2.put(&decoded);
    assert_eq!(w2.finish(), bytes, "re-encoding is bit-identical");
    assert_eq!(
        SolidBody::from_spec(decoded).marks,
        solid.marks,
        "the rebuilt solid carries the marks"
    );
}

#[test]
fn a_pre_marks_versioned_spec_decodes_with_empty_marks() {
    // The v31 layout by hand (shape, material, density, grain, revision,
    // external bonds, pith, heat — no trailing marks): read at 31 it
    // decodes with empty marks, never fabricated ones; read at 32 the
    // same bytes are truncated and must refuse.
    let solid = slab("spruce_green");
    let spec = solid.spec();
    let mut w = Writer::new();
    w.put(&spec.shape);
    w.bytes_with_length(spec.material.as_bytes());
    w.f64(spec.density);
    match spec.grain {
        Some(g) => {
            w.u8(1);
            w.put(&g);
        }
        None => w.u8(0),
    }
    w.u32(spec.revision);
    w.put(&spec.external);
    w.put(&spec.pith);
    w.put(&spec.heat);
    let bytes = w.finish();
    let mut r31 = Reader::versioned(&bytes, 31);
    let decoded: SolidSpec = r31.get().expect("v31 spec decodes");
    assert!(decoded.marks.is_empty(), "old saves gain no marks");
    assert_eq!(decoded.heat, spec.heat);
    let mut r32 = Reader::versioned(&bytes, 32);
    assert!(
        r32.get::<SolidSpec>().is_err(),
        "v32 must refuse pre-marks bytes (the gate distinguishes them)"
    );
}

#[test]
fn successive_collinear_segments_coalesce_and_the_scribble_stays_bounded() {
    let mut solid = slab("spruce_green");
    // A straight drag laid press by press along the top face: one mark.
    let mut prev = on_top(-0.19, 0.0);
    for i in 1..=38 {
        #[allow(clippy::cast_precision_loss)]
        let next = on_top(-0.19 + 0.01 * i as f64, 0.0);
        assert!(solid.lay_mark(prev, next, MARK_LINE), "segment {i} lays");
        prev = next;
    }
    assert_eq!(solid.marks.len(), 1, "collinear successors coalesce");
    assert_eq!(solid.marks[0].a, on_top(-0.19, 0.0));
    assert_eq!(solid.marks[0].b, on_top(0.19, 0.0));
    // The same prick pressed twice is one dot, not two.
    let dot = on_top(0.0, 0.08);
    assert!(solid.lay_mark(dot, dot, MARK_PRICK));
    assert!(
        !solid.lay_mark(dot, dot, MARK_PRICK),
        "duplicate dot refused"
    );
    assert_eq!(solid.marks.len(), 2);
    // Non-finite points are refused, never stored.
    assert!(!solid.lay_mark(DVec3::new(f64::NAN, 0.0, 0.0), dot, MARK_LINE));
    assert!(!solid.lay_mark(dot, DVec3::new(0.0, f64::INFINITY, 0.0), MARK_LINE));
    assert_eq!(solid.marks.len(), 2);
    // A scribble that defeats coalescing (hard zigzag) stops at the cap.
    let mut scribble = slab("spruce_green");
    let started = std::time::Instant::now();
    let mut prev = on_top(-0.19, -0.05);
    let mut laid = 0usize;
    for i in 1..3000 {
        #[allow(clippy::cast_precision_loss)]
        let next = on_top(
            -0.19 + 0.00012 * i as f64,
            if i % 2 == 0 { -0.05 } else { 0.05 },
        );
        if scribble.lay_mark(prev, next, MARK_LINE) {
            laid += 1;
        }
        prev = next;
    }
    let elapsed = started.elapsed();
    println!(
        "marks scribble: 3000 lays in {:?}, {} marks kept (cap {MAX_MARKS})",
        elapsed,
        scribble.marks.len()
    );
    assert_eq!(scribble.marks.len(), MAX_MARKS, "the cap refuses beyond it");
    assert!(laid <= MAX_MARKS);
    assert!(
        elapsed.as_millis() < 500,
        "laying is O(1) amortised: 3000 lays took {elapsed:?}"
    );
}

#[test]
fn a_cut_through_the_contact_path_prunes_the_marks_it_removes() {
    let densities =
        crate::items::kit::Densities::from_data(&creeer_data::Data::base()).expect("base pack");
    let law = densities.law("spruce_green").expect("spruce law");
    let mut solid = slab("spruce_green");
    let centre_dot = on_top(0.0, 0.0);
    let left_a = on_top(-0.18, 0.05);
    let left_b = on_top(-0.12, 0.05);
    let right_dot = on_top(0.18, 0.0);
    assert!(solid.lay_mark(centre_dot, centre_dot, MARK_PRICK));
    assert!(solid.lay_mark(left_a, left_b, MARK_LINE));
    assert!(solid.lay_mark(right_dot, right_dot, MARK_PRICK));
    let hit = solid
        .raycast(DVec3::new(0.0, 0.0, 0.3), DVec3::NEG_Z, 1.0)
        .expect("top hit");
    // A steel axe blow (the catalogue edge/energy class) at the dotted
    // centre, edge across the grain: a notch through the one contact path.
    let outcome = apply_contact(
        &mut solid,
        &law,
        hit,
        &Contact {
            profile: crate::items::ContactProfile::Wedge(Edge {
                angle: 25.0_f64.to_radians(),
                length: 0.09,
                radius: 1.0e-5,
            }),
            hardness_pa: 6.0e9,
            friction: densities
                .friction("steel_s235", "spruce_green")
                .expect("steel pair"),
            aim_dir: DVec3::NEG_Z,
            edge_dir: DVec3::Y,
            energy_j: 300.0,
            impulse_n_s: 0.0,
        },
    )
    .expect("the blow bites");
    assert!(outcome.changed && outcome.removed_m3 > 0.0, "wood came out");
    assert!(
        solid.marks.iter().all(|m| m.a != centre_dot),
        "the mark over the notch is gone with its cells: {:?}",
        solid.marks
    );
    assert_eq!(
        solid.marks,
        vec![
            Mark {
                a: left_a,
                b: left_b,
                style: MARK_LINE
            },
            Mark {
                a: right_dot,
                b: right_dot,
                style: MARK_PRICK
            },
        ],
        "marks on remaining wood stay at their body-local points"
    );
}

#[test]
fn severed_fragments_inherit_only_the_marks_on_their_own_wood() {
    let mut solid = slab("spruce_green");
    let left_dot = on_top(-0.18, 0.0);
    let right_dot = on_top(0.18, 0.0);
    assert!(solid.lay_mark(left_dot, left_dot, MARK_PRICK));
    assert!(solid.lay_mark(on_top(-0.02, 0.05), on_top(0.02, 0.05), MARK_LINE));
    assert!(solid.lay_mark(right_dot, right_dot, MARK_PRICK));
    // A severing plane kerf at x = 0 (the cut `apply_contact` plans for a
    // saw through the middle), then the commit's partition into fragments.
    let cut = solid.apply(SolidCut::Plane {
        point: DVec3::ZERO,
        normal: DVec3::X,
        kerf: 0.002,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    assert!(cut.changed, "the kerf severs");
    let frags = solid.components_with_law(None);
    assert_eq!(frags.len(), 2, "two fragments");
    let mut inherited: Vec<Mark> = frags.iter().flat_map(|f| f.marks.iter().copied()).collect();
    inherited.sort_by(|a, b| a.a.x.total_cmp(&b.a.x));
    // (To a hundredth of a millimetre: a line goes up to a micrometre into the kerf.)
    let near = |x: f64| (x * 1e5).round() / 1e5;
    for m in &mut inherited {
        (m.a.x, m.b.x) = (near(m.a.x), near(m.b.x));
    }
    let line = |a: f64, b: f64| Mark {
        a: on_top(a, 0.05),
        b: on_top(b, 0.05),
        style: MARK_LINE,
    };
    assert_eq!(
        inherited,
        vec![
            Mark {
                a: left_dot,
                b: left_dot,
                style: MARK_PRICK
            },
            line(-0.02, -0.001),
            line(0.001, 0.02),
            Mark {
                a: right_dot,
                b: right_dot,
                style: MARK_PRICK
            },
        ],
        "each fragment keeps its own dot and its own end of the line; the kerf took the rest"
    );
}

/// A line drawn along a curve lies where the curve went, however short the parts it was told in
/// and however far it goes; drawn straight it is one line (ADR-0134).
#[test]
fn a_curve_is_kept_as_it_was_drawn() {
    for (step, radius) in [(0.001, 0.1), (0.0003, 0.05), (0.004, 0.06)] {
        let mut solid = slab("spruce_green");
        let at = |s: f64| {
            let (sin, cos) = creeer_math::det::sin_cos(s / radius);
            on_top(radius * sin - 0.05, radius * (1.0 - cos) - 0.05)
        };
        let many = 100;
        for k in 0..many {
            let s = step * f64::from(k);
            solid.lay_mark(at(s), at(s + step), MARK_LINE);
        }
        let off = |p: DVec3, m: &Mark| {
            let long = m.b - m.a;
            let t = ((p - m.a).dot(long) / long.length_squared()).clamp(0.0, 1.0);
            (p - (m.a + long * t)).length()
        };
        let worst = (0..=many)
            .map(|k| {
                let p = at(step * f64::from(k));
                (solid.marks.iter())
                    .map(|m| off(p, m))
                    .fold(f64::MAX, f64::min)
            })
            .fold(0.0, f64::max);
        println!(
            "{} parts of {step} m round {radius} m: {} marks, {:.3} mm off",
            many,
            solid.marks.len(),
            worst * 1e3
        );
        assert!(worst < 0.0005, "{worst} m off its curve");
        assert!(solid.marks.len() < 60, "{} marks", solid.marks.len());
    }
}

#[test]
fn marks_lay_on_an_invented_material_with_no_code_change() {
    // LAWS 2: an invented material in a test needs no new code — marks are
    // surface data and never consult a material table.
    let mut solid = slab("testwood_x");
    assert!(solid.lay_mark(on_top(-0.1, 0.0), on_top(0.1, 0.0), MARK_LINE));
    assert!(solid.lay_mark(on_top(0.0, 0.05), on_top(0.0, 0.05), MARK_PRICK));
    let spec = solid.spec();
    let mut w = Writer::new();
    w.put(&spec);
    let decoded: SolidSpec = Reader::new(&w.finish()).get().expect("decodes");
    assert_eq!(decoded.marks, solid.marks);
    assert_eq!(decoded.material, "testwood_x");
}

#[test]
fn the_made_marker_tools_carry_their_mark_datum_and_a_pick_does_not() {
    let data = creeer_data::Data::base();
    let densities = crate::items::kit::Densities::from_data(&data).expect("densities");
    let tools = crate::tools::Recipe::all(&data).expect("tools");
    let head_of = |name: &str| {
        let tool = tools.iter().find(|t| t.name == name).expect(name);
        let item = tool.item(&densities).expect("builds");
        (tool.clone(), item.head().expect("head").clone())
    };
    for (name, style) in [("scribe", MARK_LINE), ("awl", MARK_PRICK)] {
        let (tool, head) = head_of(name);
        match head.working {
            Some(WorkingEnd::Point { tip, mark }) => {
                assert_eq!(mark, Some(style), "{name}: mark datum");
                assert!(
                    (tip - tool.tip).abs() < 1e-12,
                    "{name}: tip datum {tip} vs row {}",
                    tool.tip
                );
                assert!(
                    (0.0001..=0.0005).contains(&tip),
                    "{name}: a fine point ({tip} m)"
                );
            }
            other => panic!("{name}: working end {other:?} is no marker point"),
        }
        assert_eq!(
            head.contact(),
            crate::items::ContactProfile::Blunt {
                tip_radius: tool.tip
            },
            "{name}: still a blunt point contact"
        );
    }
    let (_pick, pick_head) = head_of("pickaxe");
    assert!(
        matches!(
            pick_head.working,
            Some(WorkingEnd::Point { mark: None, .. })
        ),
        "a pick's point lays no marks: {:?}",
        pick_head.working
    );
}
