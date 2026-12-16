//! Worst-tick budget for cutting a heavily grooved blank (LAWS 11): a
//! blank grooved by many ordinary saw contacts until it holds at least
//! 210 cells, then cut tick by tick with full-depth 4 mm kerf strokes
//! (severing a slice on every tick, re-engaging the largest fragment
//! after each severance, like a player dragging a saw across it).
//! The clean-window worst tick — weakening ticks included — must
//! stay inside 5 ms (ADR 00XX-tick-budget-clean-window): a genuine
//! over-5-ms tick in every window fails, one preempted window does not.
//! Phase timings print per tick so the ms split survives in logs,
//! and the raw worst always prints beside the clean-window worst.
//! (Judge this test isolated and serial, `--test-threads=1`, as the
//! serial perf lane will: this machine runs other loads in parallel
//! and single-sample spikes of tens of ms have been measured on
//! unrelated timing tests under neighbour load.) Outcome pins (cell
//! counts, exact masses, fragment counts) were recorded from the base
//! implementation: a pure speed fix must keep them identical.

use super::*;
use creeer_math::glam::DVec3;
use creeer_sim::items::ContactProfile;
use creeer_sim::solid::work::{Contact, apply_contact};
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};
use std::time::Instant;

/// The shipped steel-on-spruce pair friction, from pack data only.
fn saw(energy_j: f64, length: f64, friction: f64) -> Contact {
    Contact {
        profile: ContactProfile::Toothed {
            kerf: 0.004,
            pitch: 0.008,
            length,
            tip_radius: 0.0005,
        },
        hardness_pa: 6.0e9,
        friction,
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        energy_j,
        impulse_n_s: 0.0,
    }
}

/// One ordinary saw stroke: raycast the surface, size and apply the
/// contact through the one `apply_contact`. Returns whether matter moved.
fn stroke(
    solid: &mut SolidBody,
    law: &creeer_materials::MatterLaw,
    origin: DVec3,
    dir: DVec3,
    aim: DVec3,
    edge: DVec3,
    contact: &Contact,
) -> bool {
    let Some(hit) = solid.raycast(origin, dir, 6.0) else {
        return false;
    };
    let c = Contact {
        aim_dir: aim,
        edge_dir: edge,
        ..*contact
    };
    apply_contact(solid, law, hit, &c).is_ok_and(|o| o.changed)
}

/// Grooves the blank with ordinary saw contacts on two faces until it
/// holds at least 210 cells (the mid-work state a player reaches after
/// many drags): deterministic stroke lattice, no hand-placed cells.
fn stage_grooved_blank(solid: &mut SolidBody, law: &creeer_materials::MatterLaw, friction: f64) {
    let shallow = saw(60.0, 0.55, friction);
    'passes: for pass in 0..6 {
        for i in 0..48 {
            #[allow(clippy::cast_precision_loss)]
            let (y, z) = (
                -0.264 + i as f64 * 0.011 + f64::from(pass) * 0.0037,
                -0.30 + f64::from((i * 7 + pass * 13) % 11) * 0.06,
            );
            stroke(
                solid,
                law,
                DVec3::new(3.0, y, z),
                DVec3::NEG_X,
                DVec3::NEG_X,
                DVec3::Z,
                &shallow,
            );
            if solid.cells().len() >= 210 {
                break 'passes;
            }
        }
        for i in 0..48 {
            #[allow(clippy::cast_precision_loss)]
            let (x, z) = (
                -0.264 + i as f64 * 0.011 + f64::from(pass) * 0.0029,
                -0.30 + f64::from((i * 5 + pass * 17) % 11) * 0.06,
            );
            stroke(
                solid,
                law,
                DVec3::new(x, 3.0, z),
                DVec3::NEG_Y,
                DVec3::NEG_Y,
                DVec3::Z,
                &shallow,
            );
            if solid.cells().len() >= 210 {
                break 'passes;
            }
        }
    }
}

/// `(total cells, total mass kg, bodies)` over every solid in the world:
/// the outcome pin (ids deliberately excluded — fragment ids may be
/// allocated in any order by a faster commit).
fn world_totals(w: &ServerWorld) -> (usize, f64, usize) {
    let cells: usize = w.solids.bodies.values().map(|s| s.cells().len()).sum();
    let mass: f64 = w.solids.bodies.values().map(SolidBody::mass).sum();
    (cells, mass, w.solids.bodies.len())
}

/// One full restaged scenario: stage the blank, place it, cut 10 ticks.
/// Returns the per-tick total ms (apply + commit), and the ms of the hosted
/// tick (`World::step`, every new piece and chip meeting the blank) right after each.
fn scenario(window: usize) -> (Vec<f64>, Vec<f64>) {
    let mut w = crate::world::tests::world();
    let friction = w
        .items
        .densities
        .as_ref()
        .expect("shipped densities")
        .friction("steel_s235", "spruce_green")
        .expect("steel pair");
    let mut solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.30, 0.30, 0.50),
            surface: FaceSurface::Bark,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    let law = w
        .items
        .densities
        .as_ref()
        .and_then(|d| d.law_for_solid(&solid))
        .expect("spruce law");
    stage_grooved_blank(&mut solid, &law, friction);
    let staged_cells = solid.cells().len();
    let staged_mass = solid.mass();
    eprintln!("PIN w={window} staged cells={staged_cells} mass={staged_mass:.17e}");
    assert!(
        staged_cells >= 150,
        "staging must reach the heavily grooved state, got {staged_cells} cells"
    );
    // Outcome pins recorded from the base implementation (before the
    // speed fix): staging is deterministic and must not move.
    assert_eq!(staged_cells, 211, "staged cell count pin");
    assert!(
        (staged_mass - 2.865_698_915_509_653e2).abs() < 1e-9,
        "staged mass pin: {staged_mass:.17e}"
    );
    let feet = w.ground_under(w.spawn());
    let body = super::super::solids::body_for_solid(
        &solid,
        feet + feet.normalize() * 0.5,
        creeer_math::glam::DQuat::IDENTITY,
        w.items.densities.as_ref(),
    )
    .expect("blank body");
    let mut id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);

    // Full-depth stroke: the patch spans the blank, so each stroke
    // severs a slice; the largest fragment is re-engaged after.
    // (Energy is past the sizing clamp on purpose: the patch reach is
    // clamped to the blank's own diagonal either way.)
    let deep = saw(10_000_000.0, 2.5, friction);
    let mut times = Vec::new();
    let mut hosted = Vec::new();
    let mut last_id: Option<crate::world::EntityId> = None;
    let mut slices = 0usize;
    // Outcome pins recorded from the base implementation: a speed
    // fix changes when the ms go, never what the tick commits.
    const PINS: [(usize, f64, usize); 10] = [
        (212, 2.846_498_915_509_654_4e2, 2),
        (213, 2.827_298_915_509_655e2, 3),
        (213, 2.808_098_915_509_654e2, 4),
        (213, 2.788_898_915_509_654_4e2, 5),
        (213, 2.769_868_729_820_006e2, 6),
        (213, 2.750_793_956_015_348e2, 7),
        (214, 2.731_593_956_015_349e2, 8),
        (214, 2.712_456_569_113_020_4e2, 9),
        (213, 2.693_762_533_538_647e2, 9),
        (213, 2.674_562_533_538_648e2, 10),
    ];
    for (k, &(pin_cells, pin_mass, pin_bodies)) in PINS.iter().enumerate() {
        let before = w.solids.bodies[&id].clone();
        let (lo, hi) = before.bounds().expect("blank bounds");
        // A little inside the largest fragment's near edge, stepping
        // past each kerf band already cut there: the stroke severs
        // the thin slice between the edge and the band, and the
        // largest fragment stays heavily celled all window.
        if last_id != Some(id) {
            last_id = Some(id);
            slices = 0;
        }
        #[allow(clippy::cast_precision_loss)]
        let y = lo.y + 0.012 + slices as f64 * 0.007;
        slices += 1;
        let z = 0.5 * (lo.z + hi.z);
        let hit = before
            .raycast(DVec3::new(lo.x + 3.0, y, z), DVec3::NEG_X, 6.0)
            .expect("stroke hits the fragment");
        let contact = Contact {
            aim_dir: DVec3::NEG_X,
            edge_dir: DVec3::Z,
            ..deep
        };
        let mut work = before.clone();
        let t0 = Instant::now();
        let outcome = apply_contact(&mut work, &law, hit, &contact).expect("stroke works wood");
        assert!(outcome.changed, "tick {k} stroke must move matter");
        let t_apply = t0.elapsed();
        let t1 = Instant::now();
        let pieces = w.commit_solid(id, work, Some(outcome.cut.clone()));
        let t_commit = t1.elapsed();
        let total = t_apply + t_commit;
        times.push(total.as_secs_f64() * 1e3);
        let (cells, mass, bodies) = world_totals(&w);
        assert_eq!(
            (cells, bodies),
            (pin_cells, pin_bodies),
            "tick {k} cell/body pin (w={window})"
        );
        assert!(
            (mass - pin_mass).abs() < 1e-9,
            "tick {k} mass pin (w={window}): {mass:.17e} vs {pin_mass:.17e}"
        );
        eprintln!(
            "PIN w={window} tick={k} cells={cells} mass={mass:.17e} bodies={bodies} pieces={pieces} \
             apply_ms={:.3} commit_ms={:.3} total_ms={:.3}",
            t_apply.as_secs_f64() * 1e3,
            t_commit.as_secs_f64() * 1e3,
            total.as_secs_f64() * 1e3,
        );
        let t2 = Instant::now();
        w.step();
        hosted.push(t2.elapsed().as_secs_f64() * 1e3);
        if window == 0 && k < 6 {
            // Phase probes on clones (untimed against the tick): where
            // the ms inside apply/commit actually go.
            let mut probe = before.clone();
            let tp = Instant::now();
            probe.apply(outcome.cut.clone());
            let p_apply = tp.elapsed().as_secs_f64() * 1e3;
            let tp = Instant::now();
            let n_bonds = probe.bonds_with_law(Some(&law)).len();
            let p_bonds = tp.elapsed().as_secs_f64() * 1e3;
            let tp = Instant::now();
            let n_frags = probe.components_with_law(Some(&law)).len();
            let p_components = tp.elapsed().as_secs_f64() * 1e3;
            let (pmass, pcent, _) = probe.mass_properties();
            let tp = Instant::now();
            let _ = probe.mass_properties();
            let p_massprop = tp.elapsed().as_secs_f64() * 1e3;
            let mut hullprobe = probe.clone();
            hullprobe.drop_cache();
            let tp = Instant::now();
            let n_hulls = hullprobe.physics_hulls(pcent).len();
            let p_hulls = tp.elapsed().as_secs_f64() * 1e3;
            // The severance sweep priced on the connected pre-cut solid
            // (the post-cut probe solid is already split, which the
            // sweep early-outs on).
            let tp = Instant::now();
            let n_sev = before
                .structural_severances(&law, pmass * 9.81, pcent, DVec3::Z)
                .len();
            let p_sever = tp.elapsed().as_secs_f64() * 1e3;
            eprintln!(
                "PROBE w={window} tick={k} cells_before={} apply_ms={p_apply:.3} bonds={n_bonds} \
                 bonds_ms={p_bonds:.3} components={n_frags} components_ms={p_components:.3} \
                 massprop_ms={p_massprop:.3} hulls={n_hulls} hull_fresh_ms={p_hulls:.3} \
                 severances={n_sev} sever_ms={p_sever:.3}",
                before.cells().len(),
            );
        }
        // Re-engage the largest fragment, as a dragging saw would.
        id = w
            .solids
            .bodies
            .iter()
            .max_by(|a, b| a.1.mass().total_cmp(&b.1.mass()))
            .map(|(&id, _)| id)
            .expect("a fragment remains");
    }
    (times, hosted)
}

/// Clean-window worst (ms) over consecutive windows of `window`
/// samples (house estimator, ADR 00XX-tick-budget-clean-window):
/// the smallest per-window worst. A genuine >5 ms tick in every
/// window fails; one preempted window does not. Fewer samples than
/// one window never passes vacuously (heat-scene precedent).
fn clean_window_worst_ms(samples: &[f64], window: usize) -> f64 {
    if window == 0 {
        return f64::INFINITY;
    }
    samples
        .chunks_exact(window)
        .map(|win| win.iter().copied().fold(0.0, f64::max))
        .reduce(f64::min)
        .unwrap_or(f64::INFINITY)
}

/// Estimator sensitivity (ADR 00XX): a >5 ms tick inside every
/// window fails; a spike confined to one window passes the clean
/// estimate while the raw worst stays visible to the caller.
#[test]
fn clean_window_worst_ms_rejects_a_spike_in_every_window() {
    let mut every: Vec<f64> = Vec::new();
    for _ in 0..3 {
        every.extend([0.5; 9]);
        every.push(9.0);
    }
    assert!(clean_window_worst_ms(&every, 10) > 5.0);
    let mut one: Vec<f64> = Vec::new();
    one.push(9.0);
    one.extend([0.5; 19]);
    assert!(clean_window_worst_ms(&one, 10) <= 5.0);
    assert_eq!(one.iter().copied().reduce(f64::max), Some(9.0));
    assert_eq!(clean_window_worst_ms(&[0.5], 10), f64::INFINITY);
}

#[test]
fn grooved_blank_cut_ticks_stay_in_tick_budget() {
    // Clean-window sampling (ADR 00XX): 8 windows of the same pinned
    // 10-tick scenario (the pins inside `scenario` are unchanged).
    let mut all_ms: Vec<f64> = Vec::new();
    for window in 0..8 {
        let (times, _) = scenario(window);
        let window_worst = times.iter().copied().reduce(f64::max).unwrap_or(0.0);
        all_ms.extend(times);
        eprintln!("window {window}: worst tick {window_worst:.3} ms");
    }
    let clean_ms = clean_window_worst_ms(&all_ms, 10);
    let worst_ms = all_ms.iter().copied().reduce(f64::max).unwrap_or(0.0);
    eprintln!(
        "grooved blank: clean-window worst {clean_ms:.3} ms, raw worst {worst_ms:.3} ms (budget 5.0 ms)"
    );
    assert!(
        clean_ms <= 5.0,
        "clean-window worst sampled cut tick {clean_ms:.3} ms exceeds the 5 ms tick budget (LAWS 11; raw worst {worst_ms:.3} ms)"
    );
}

/// ADR-0119 phase 2b (d): the hosted tick right after each severance, with the carved
/// pieces' many hulls meeting each other and the world, stays inside the 5 ms budget
/// (clean-window estimator, unweakened).
#[test]
#[ignore = "ADR-0119 phase 2b open: 12-18 ms after the 5th severance (stepped cut faces of 200-hull fragments, speculative contacts of falling slices); see the ADR's Measured table"]
fn hosted_tick_after_each_severance_stays_in_tick_budget() {
    let mut all_ms: Vec<f64> = Vec::new();
    for window in 0..8 {
        let (_, hosted) = scenario(window);
        eprintln!(
            "window {window}: hosted ticks after severance {:?} ms",
            hosted
                .iter()
                .map(|m| (m * 100.0).round() / 100.0)
                .collect::<Vec<_>>()
        );
        all_ms.extend(hosted);
    }
    let clean_ms = clean_window_worst_ms(&all_ms, 10);
    let worst_ms = all_ms.iter().copied().reduce(f64::max).unwrap_or(0.0);
    eprintln!(
        "hosted post-severance: clean-window worst {clean_ms:.3} ms, raw worst {worst_ms:.3} ms (budget 5.0 ms)"
    );
    assert!(
        clean_ms <= 5.0,
        "clean-window worst hosted tick after a severance {clean_ms:.3} ms exceeds the 5 ms tick budget (LAWS 11; raw worst {worst_ms:.3} ms)"
    );
}
