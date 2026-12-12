//! The bench's contract, proof load and starter folio (G3.1 phase 2 step 3):
//! the built top measured from its cells, a hundred kilos on the top, the
//! forged holdfast's bars, and the starter drawing. The holding tests are
//! in bench_tests.rs; both share its staging helpers.

use super::bench_tests::bench_side;
use super::*;
use crate::play::cog::CogSite;
use crate::world::site::BridgeSite;
use creeer_building::bench;
use creeer_building::draft::{Folio, SheetPlane};
use creeer_sim::items::Item;
use std::time::Instant;

/// The bench's top-slab shapes' vertices in bench-local coordinates,
/// grouped by shape (test-only cell math: the contract is measured from
/// cells, never a sim predicate). A top-slab shape is a half-element hull
/// 110 mm wide (east) reaching the top surface; the hook batten's shapes
/// sit 20 mm higher but only 25 mm across, bearers' 55 mm lower.
fn slab_shapes(w: &ServerWorld, site: &CogSite) -> Vec<Vec<DVec3>> {
    use creeer_physics::world::shape::Shape;
    let i = w.index(site.bench).expect("bench");
    let body = &w.world.bodies[i];
    let s = &body.structure;
    let mut out = Vec::new();
    for (node, shape) in &body.shapes {
        let Shape::Hull(h) = shape else { continue };
        let (c, q) = (s.position[*node], s.orientation[*node]);
        let pts: Vec<DVec3> = h
            .vertices()
            .iter()
            .map(|v| {
                let r = c + q * *v - site.ground;
                DVec3::new(r.dot(site.east), r.dot(site.up()), r.dot(site.north))
            })
            .collect();
        let (mut elo, mut ehi, mut nlo, mut nhi, mut top) =
            (f64::MAX, f64::MIN, f64::MAX, f64::MIN, f64::MIN);
        for p in &pts {
            elo = elo.min(p.x);
            ehi = ehi.max(p.x);
            nlo = nlo.min(p.z);
            nhi = nhi.max(p.z);
            top = top.max(p.y);
        }
        if ehi - elo <= 0.13 && nhi - nlo >= 0.04 && (0.88..0.915).contains(&top) {
            out.push(pts);
        }
    }
    out
}

/// The top surface's cells: slab-shape vertices at the surface (within
/// 3 mm of the slabs' highest vertex).
fn top_cells(w: &ServerWorld, site: &CogSite) -> Vec<DVec3> {
    let shapes = slab_shapes(w, site);
    let top = shapes
        .iter()
        .flat_map(|s| s.iter())
        .map(|p| p.y)
        .fold(f64::MIN, f64::max);
    shapes
        .into_iter()
        .flatten()
        .filter(|p| p.y >= top - 0.003)
        .collect()
}

#[test]
fn the_built_bench_top_meets_the_contract() {
    let (mut w, ada, site) = bench_side();
    // The static scene's tick: settled bodies sleep, so an idle tick costs
    // the world's bookkeeping only (measured, printed: the loaded ticks
    // in the push tests are the structure solver's known cost, ADR-0039).
    let mut idle_worst = 0.0f64;
    for _ in 0..60 {
        let t = Instant::now();
        w.steer(ada, &AvatarInput::default());
        w.step();
        idle_worst = idle_worst.max(t.elapsed().as_secs_f64() * 1e3);
    }
    println!("bench scene idle tick worst {idle_worst:.2} ms over 60 ticks");
    let top = top_cells(&w, &site);
    assert!(!top.is_empty(), "no top cells");
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    let (mut mean, mut elo, mut ehi, mut nlo, mut nhi) =
        (0.0, f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for p in &top {
        lo = lo.min(p.y);
        hi = hi.max(p.y);
        mean += p.y;
        elo = elo.min(p.x);
        ehi = ehi.max(p.x);
        nlo = nlo.min(p.z);
        nhi = nhi.max(p.z);
    }
    #[allow(clippy::cast_precision_loss)]
    let mean = mean / top.len() as f64;
    println!(
        "top: height {mean:.3} m (range {:.3}), east {:.3} m, north {:.3} m",
        hi - lo,
        ehi - elo,
        nhi - nlo
    );
    assert!(
        (mean - bench::TOP_HEIGHT).abs() <= 0.005,
        "top height {mean:.3} m"
    );
    assert!(hi - lo <= 0.010, "top planarity {:.3} m", hi - lo);
    assert!(ehi - elo >= 1.2, "top length {:.3} m", ehi - elo);
    assert!(nhi - nlo >= 0.55, "top width {:.3} m", nhi - nlo);
    // Dog-hole gaps: the slabs' east bands among top cells, merged.
    let mut bands: Vec<(f64, f64)> = Vec::new();
    for pts in slab_shapes(&w, &site) {
        let top_pts: Vec<&DVec3> = pts.iter().filter(|p| p.y >= hi - 0.003).collect();
        if top_pts.is_empty() {
            continue;
        }
        let (mut some_lo, mut some_hi) = (f64::MAX, f64::MIN);
        for p in &top_pts {
            some_lo = some_lo.min(p.x);
            some_hi = some_hi.max(p.x);
        }
        bands.push((some_lo, some_hi));
    }
    bands.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for b in bands {
        if let Some(last) = merged.last_mut().filter(|l: &&mut (f64, f64)| b.0 <= l.1) {
            last.1 = last.1.max(b.1);
        } else {
            merged.push(b);
        }
    }
    let gaps: Vec<f64> = merged.windows(2).map(|w| w[1].0 - w[0].1).collect();
    #[allow(clippy::cast_possible_truncation)] // millimetres, printed whole
    let gaps_mm: Vec<i64> = gaps.iter().map(|g| (g * 1e3) as i64).collect();
    println!("top slabs {} bands, gaps (mm): {gaps_mm:?}", merged.len());
    assert!(gaps.len() >= 5, "dog holes: {gaps:?}");
    assert!(
        gaps.iter().all(|g| *g > 0.004 && *g <= 0.025),
        "dog gaps: {gaps:?}"
    );
}

#[test]
fn the_bench_carries_a_hundred_kilos_on_its_top() {
    let (mut w, _ada, site) = bench_side();
    let before = top_cells(&w, &site);
    #[allow(clippy::cast_precision_loss)]
    let before_h = before.iter().map(|p| p.y).sum::<f64>() / before.len() as f64;
    let elements = w.world.bodies[w.index(site.bench).expect("bench")]
        .structure
        .element_count();
    // Four 25.5 kg granite blocks (102 kg) set on the top by kit command.
    let item = BridgeSite::kit_index(&w.data, "granite block").expect("granite block");
    for (x, z) in [(-0.35, -0.17), (-0.35, 0.17), (0.35, -0.17), (0.35, 0.17)] {
        w.apply(
            &Command::Kit {
                item,
                // The block's centre 5 mm over its resting place on the top.
                at: site.at(x, bench::TOP_HEIGHT + 0.08, z),
            },
            None,
        )
        .expect("block set");
    }
    let mut worst = 0.0f64;
    for _ in 0..360 {
        let t = Instant::now();
        w.step();
        worst = worst.max(t.elapsed().as_secs_f64() * 1e3);
    }
    let body = &w.world.bodies[w.index(site.bench).expect("bench still there")];
    let after = top_cells(&w, &site);
    #[allow(clippy::cast_precision_loss)]
    let after_h = after.iter().map(|p| p.y).sum::<f64>() / after.len() as f64;
    println!(
        "100 kg proof: top {before_h:.3} -> {after_h:.3} m, elements {} -> {}, broken {}, worst tick {worst:.2} ms",
        elements,
        body.structure.element_count(),
        body.structure.elements_broken()
    );
    assert_eq!(body.structure.element_count(), elements, "a joint parted");
    assert_eq!(body.structure.elements_broken(), 0, "a joint failed");
    assert!(
        before_h - after_h < 0.03,
        "top sank {:.3} m",
        before_h - after_h
    );
}

#[test]
fn a_holdfast_is_forged_from_steel_bars_and_the_blank_is_kit_spruce() {
    let (w, _ada, _site) = bench_side();
    let densities = w.items.densities.as_ref().expect("densities");
    let rho = densities.of("steel_hardened").expect("steel");
    let rod = |r: f64, l: f64| {
        creeer_sim::items::Piece::solid(
            "steel_hardened",
            rho,
            creeer_sim::items::Form::Rod {
                radius: r,
                length: l,
            },
        )
    };
    let shear = densities.strength("steel_hardened").expect("strength") * 0.577;
    let made = creeer_sim::making::hook_bar(
        rod(0.0095, 0.15),
        rod(0.0095, 0.03),
        rod(0.008, 0.08),
        shear,
    )
    .expect("bent bars");
    let expected: f64 = [rod(0.0095, 0.15), rod(0.0095, 0.03), rod(0.008, 0.08)]
        .iter()
        .map(creeer_sim::items::Piece::mass)
        .sum();
    assert!(
        (made.mass() - expected).abs() < 1e-9,
        "forged bars weigh {} kg, their bars {expected}",
        made.mass()
    );
    assert_eq!(made.parts.len(), 3, "shank, jaw and tip");
    assert!(made.hold > 10_000.0, "the bend holds {:.0} N", made.hold);
    // The kit's gear blank and holdfast bars, made as a player is handed them.
    let kit = creeer_sim::items::kit::kit(&w.data).expect("kit");
    let named = |n: &str| {
        densities
            .make(kit.iter().find(|k| k.name == n).expect(n))
            .expect(n)
    };
    let Item::Piece(blank, _) = named("gear blank") else {
        panic!("gear blank is a piece");
    };
    assert_eq!(blank.material, "spruce_c24");
    assert_eq!(
        blank.form,
        creeer_sim::items::Form::Block {
            size: DVec3::new(0.35, 0.04, 0.35)
        }
    );
    let rho_wood = densities.of("spruce_c24").expect("spruce");
    assert!((blank.mass() - 0.35 * 0.35 * 0.04 * rho_wood).abs() < 1e-9);
    for (name, radius) in [("holdfast shank", 0.0095), ("holdfast jaw", 0.0095)] {
        let Item::Piece(p, _) = named(name) else {
            panic!("{name} is a piece");
        };
        assert_eq!(p.material, "steel_hardened");
        assert_eq!(
            p.form,
            creeer_sim::items::Form::Rod {
                radius,
                length: p.form.extents()[0]
            }
        );
    }
}

#[test]
fn the_starter_bench_folio_draws_the_bench() {
    let folio = Folio::starter_bench();
    let top = folio
        .sheets
        .iter()
        .find(|s| s.plane == SheetPlane::Top)
        .expect("a top plan");
    let slabs = top
        .members
        .iter()
        .filter(|m| m.part_name.as_deref() == Some("bench top slab"))
        .count();
    assert_eq!(slabs, bench::TOP_SLABS);
    let m = &top.members[0];
    assert!(
        (top.offset + 0.5 * m.thickness - bench::TOP_HEIGHT).abs() < 1e-9,
        "folio top at {:.3} m",
        top.offset + 0.5 * m.thickness
    );
    assert!(
        top.members
            .iter()
            .any(|m| m.part_name.as_deref() == Some("bench hook batten")),
        "the hook batten is drawn"
    );
    let legs = folio
        .sheets
        .iter()
        .flat_map(|s| &s.members)
        .filter(|m| m.part_name.as_deref() == Some("bench leg"))
        .count();
    assert!(legs >= 8, "legs drawn on the elevations: {legs}");
}
