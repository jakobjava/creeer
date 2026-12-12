//! The bench's contract, proof load and starter folio (G3.1 phase 2 step 3):
//! the built top measured from its cells, a hundred kilos on the top, the
//! forged holdfast's bars, and the starter drawing. The holding tests are
//! in bench_tests.rs; both share its staging helpers.

use super::bench_tests::bench_side;
use super::*;
use crate::play::cog::CogSite;
use crate::world::site::BridgeSite;
use creeer_building::assembly::{Profile, assemble};
use creeer_building::bench;
use creeer_building::draft::{Folio, SheetPlane};
use creeer_building::fasteners::Fastener;
use creeer_materials::MaterialTable;
use creeer_physics::structure::{Material, Support, statics};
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
    // The bars' actual forms, against the spec's sizes (kit.ron), each
    // entry read fresh — never from the entry itself.
    for (name, radius, length) in [
        ("holdfast shank", 0.0095, 0.15),
        ("holdfast jaw", 0.0095, 0.03),
        ("holdfast tip", 0.008, 0.08),
    ] {
        let Item::Piece(p, _) = named(name) else {
            panic!("{name} is a piece");
        };
        assert_eq!(p.material, "steel_hardened", "{name}");
        assert_eq!(
            p.form,
            creeer_sim::items::Form::Rod { radius, length },
            "{name}"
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

/// The bench is one geometry (LAWS 12, review #1): the starter folio's
/// members are `bench::parts()` member-for-member (start/end projected on
/// each sheet, width/thickness from the part's profile), the assembled
/// `parts()` + `fastenings()` bench carries a 102 kg proof in statics, and
/// the staged cog bench is that same bench — same mass, same joint
/// withdrawals, joint for joint. (Element counts are not compared: node
/// splitting differs by construction path, 99 staged vs assembled stations;
/// mass and joint laws are the physics.)
#[test]
fn the_bench_is_one_geometry_through_parts_fastenings_folio_and_staging() {
    let (w, _ada, site) = bench_side();
    let materials = MaterialTable::from_data(&w.data).expect("materials");
    let wood = materials.get("spruce_c24").expect("spruce_c24");
    let material: Material = wood.structural(293.15).into();
    let parts = bench::parts(material);
    let profile = |i: usize| match parts[i].profile {
        Profile::Board { width, depth } => (width, depth),
        Profile::Round { .. } => panic!("bench parts are boards"),
    };
    let folio = Folio::starter_bench();
    let sheet = |plane: SheetPlane, offset: f64| {
        folio
            .sheets
            .iter()
            .find(|s| s.plane == plane && s.offset == offset)
            .unwrap_or_else(|| panic!("sheet {plane:?} at {offset}"))
    };
    // Top plan: the slabs (projected x/z) and the hook, in parts() order.
    let top = sheet(SheetPlane::Top, bench::TOP_HEIGHT - 0.5 * bench::SLAB_THICKNESS);
    assert_eq!(top.members.len(), bench::TOP_SLABS + 1, "top plan members");
    for i in 0..bench::TOP_SLABS {
        let (m, p) = (&top.members[i], &parts[i]);
        let (width, depth) = profile(i);
        assert_eq!(m.part_name.as_deref(), Some("bench top slab"));
        assert_eq!(m.start, [p.start.x, p.start.z], "slab {i} start");
        assert_eq!(m.end, [p.end.x, p.end.z], "slab {i} end");
        assert_eq!((m.width, m.thickness), (width, depth), "slab {i} section");
        assert_eq!(p.material, material, "slab {i} material");
    }
    let (hook_m, hook_p) = (&top.members[bench::TOP_SLABS], &parts[bench::HOOK]);
    let (hw, hd) = profile(bench::HOOK);
    assert_eq!(hook_m.part_name.as_deref(), Some("bench hook batten"));
    assert_eq!(hook_m.start, [hook_p.start.x, hook_p.start.z]);
    assert_eq!(hook_m.end, [hook_p.end.x, hook_p.end.z]);
    assert_eq!((hook_m.width, hook_m.thickness), (hw, hd));
    // Side elevations: bearer, the two legs on that side, the stretcher.
    for (offset, bearer, legs, stretcher) in [
        (-bench::BEARER_Z, bench::BEARER_SOUTH, [bench::LEG_SOUTH_WEST, bench::LEG_SOUTH_EAST], bench::STRETCHER_SOUTH),
        (bench::BEARER_Z, bench::BEARER_NORTH, [bench::LEG_NORTH_WEST, bench::LEG_NORTH_EAST], bench::STRETCHER_NORTH),
    ] {
        let s = sheet(SheetPlane::Side, offset);
        let expect = [bearer, legs[0], legs[1], stretcher];
        assert_eq!(s.members.len(), expect.len(), "side sheet at {offset}");
        for (m, &pi) in s.members.iter().zip(&expect) {
            let p = &parts[pi];
            let (width, depth) = profile(pi);
            assert_eq!(m.start, [p.start.x, p.start.y], "part {pi} start");
            assert_eq!(m.end, [p.end.x, p.end.y], "part {pi} end");
            assert_eq!((m.width, m.thickness), (width, depth), "part {pi} section");
        }
    }
    // End elevations: the two legs at that end, projected z/y.
    for (offset, legs) in [
        (-bench::LEG_X, [bench::LEG_SOUTH_WEST, bench::LEG_NORTH_WEST]),
        (bench::LEG_X, [bench::LEG_SOUTH_EAST, bench::LEG_NORTH_EAST]),
    ] {
        let s = sheet(SheetPlane::Front, offset);
        assert_eq!(s.members.len(), legs.len(), "end sheet at {offset}");
        for (m, &pi) in s.members.iter().zip(&legs) {
            let p = &parts[pi];
            assert_eq!(m.start, [p.start.z, p.start.y], "leg {pi} start");
            assert_eq!(m.end, [p.end.z, p.end.y], "leg {pi} end");
        }
    }
    // Assembled through the one path: statics proof under 102 kg.
    let all = Fastener::all(&w.data).expect("fasteners");
    let nail = |n: &str| all.iter().find(|f| f.name == n).expect(n);
    let fastenings = bench::fastenings(
        &materials,
        "spruce_c24",
        nail("nail_100"),
        nail("peg_25"),
        nail("nail_75"),
    )
    .expect("bench fastenings");
    let mut built = assemble(&parts, &fastenings).expect("bench assembles");
    let s = &mut built.structure;
    for n in 0..s.node_count() {
        if s.position[n].y.abs() < 0.001 {
            s.set_support(n, Support::Clamped);
        }
    }
    s.gravity = DVec3::new(0.0, -9.806_65, 0.0);
    #[allow(clippy::cast_precision_loss)] // ten slabs
    for i in 0..bench::TOP_SLABS {
        let x = bench::slab_centre_x(i);
        let want = DVec3::new(x, bench::TOP_HEIGHT, 0.0);
        let n = (0..s.node_count())
            .min_by(|&a, &b| (s.position[a] - want).length().total_cmp(&(s.position[b] - want).length()))
            .expect("a slab node");
        s.load[n] += DVec3::new(0.0, -100.0 * 9.806_65 / bench::TOP_SLABS as f64, 0.0);
    }
    let (d, _) = statics::linear(s).expect("bench statics held");
    let sink = d.iter().map(|v| -v.y).fold(0.0, f64::max);
    assert!(sink < 0.05, "assembled bench sank {sink:.3} m under 100 kg");
    // The staged bench is the same bench: mass and joint withdrawals.
    let withdrawals = |s: &creeer_physics::structure::Structure| {
        let mut v: Vec<f64> = (0..s.element_count())
            .filter_map(|e| s.joint_withdrawal(e))
            .collect();
        v.sort_by(f64::total_cmp);
        v
    };
    let bench_i = w.index(site.bench).expect("bench");
    let staged = &w.world.bodies[bench_i].structure;
    let (mass_a, mass_c) = (built.structure.total_mass(), staged.total_mass());
    assert!(
        (mass_c / mass_a - 1.0).abs() < 1e-6,
        "staged mass {mass_c:.4} kg vs assembled {mass_a:.4} kg"
    );
    let (wa, wc) = (withdrawals(&built.structure), withdrawals(staged));
    assert_eq!(wa.len(), wc.len(), "joint counts: assembled vs staged");
    for (a, c) in wa.iter().zip(&wc) {
        assert!((c / a - 1.0).abs() < 1e-6, "joint withdrawal staged {c:.1} N vs assembled {a:.1} N");
    }
    println!("one bench: assembled mass {mass_a:.2} kg, {} joints, statics sink {sink:.4} m", wa.len());
}
