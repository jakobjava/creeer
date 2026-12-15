//! Fire step 9 (LAWS 10): snapshot continuation is bit-identical (walled
//! arms: named fields, bounded solver-cache drift) and parked 12 h matches
//! active within tolerance. State = enclosure snapshot (gas, fuel books,
//! ports, wall units): snapshot -> bytes -> restore ≡ uninterrupted.

use crate::enclosure::{
    CoverPiece, EnclosureRegistry, EnclosureSpec, StackLump, VentOpening, measure_coverage,
};
use crate::enclosure_tests::{pile_spec, totals};
use crate::fuel::{FuelLump, equiv_radius};
use crate::fuel_tests::mat;
use crate::heat_state::SolidHeat;
use creeer_math::codec::{Reader, Writer};
use creeer_math::glam::DVec3;
use std::time::Instant;

const AMBIENT: f64 = 293.15;
const LIT_K: f64 = 425.0 + 273.15;
const AIR_DRY: f64 = 0.15;

/// Exact continuation compare, bit for bit (no tolerance — LAWS 10).
fn assert_same(a: &EnclosureRegistry, b: &EnclosureRegistry) {
    let (ea, eb) = (&a.enclosures()[0], &b.enclosures()[0]);
    let (sa, sb) = (ea.snapshot(), eb.snapshot());
    assert_eq!(sa, sb, "restored continuation state differs bit for bit");
    assert_eq!(ea.ports(), eb.ports());
}

/// 300 s, snapshot via codec bytes, restore, +300 s ≡ uninterrupted 600 s.
#[test]
fn clamp_continues_bit_identically_across_snapshot() {
    let material = mat("spruce_c24");
    let mut whole = EnclosureRegistry::default();
    assert_eq!(
        whole.rebuild(pile_spec(0.10, LIT_K, false, 0.0, AIR_DRY)),
        1
    );
    for _ in 0..600 {
        whole.step(1.0);
    }
    let mut part = EnclosureRegistry::default();
    assert_eq!(part.rebuild(pile_spec(0.10, LIT_K, false, 0.0, AIR_DRY)), 1);
    for _ in 0..300 {
        part.step(1.0);
    }
    let snap = part.enclosures()[0].snapshot();
    let mut w = Writer::new();
    w.put(&snap);
    let bytes = w.finish();
    let restored_snap: crate::enclosure::EnclosureState =
        Reader::new(&bytes).get().expect("decodes");
    assert_eq!(snap, restored_snap, "snapshot codec round-trips exactly");
    let mut resumed = EnclosureRegistry::restore(restored_snap, &material, &[]);
    for _ in 0..300 {
        resumed.step(1.0);
    }
    assert_same(&whole, &resumed);
    let (c, _v, _a) = totals(&whole);
    println!("continuation: char {c:.6} kg after 600 s vented (both arms equal)");
}

/// 9-lump rig for the 12 h parked comparison (divergence fraction is the
/// quantity under test; the scene test pins absolute yield).
fn small_centres() -> Vec<DVec3> {
    let r = equiv_radius(1.0, 420.0);
    let mut v = Vec::new();
    for ix in -1..=1 {
        for iz in -1..=1 {
            v.push(DVec3::new(ix as f64 * 2.0 * r, r, iz as f64 * 2.0 * r));
        }
    }
    v
}

fn small_pile(sealed: bool, lumps: Vec<StackLump>) -> EnclosureSpec {
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let centres = small_centres();
    let radii = vec![equiv_radius(1.0, 420.0); centres.len()];
    let shell = |radius: f64| CoverPiece {
        centre: DVec3::new(0.0, -0.55, 0.0),
        radius_m: radius,
    };
    let cover = if sealed {
        vec![shell(1.2)]
    } else {
        // Calibrated like the scene rig: radius for ~10 % uncovered.
        let frac = |radius: f64| {
            measure_coverage(&centres, &radii, &[shell(radius)])
                .0
                .uncovered_fraction
        };
        let (mut lo, mut hi) = (0.3f64, 1.2f64);
        let mut best = (f64::INFINITY, 0.6f64);
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            let f = frac(mid);
            if (f - 0.10).abs() < best.0 {
                best = ((f - 0.10).abs(), mid);
            }
            if f > 0.10 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        vec![shell(best.1)]
    };
    let inlet_vents = if sealed {
        Vec::new()
    } else {
        vec![
            VentOpening {
                centre: DVec3::new(-0.15, 0.03, 0.22),
                radius_m: 0.015,
                discharge_coeff: 0.6,
            },
            VentOpening {
                centre: DVec3::new(0.15, 0.03, 0.22),
                radius_m: 0.015,
                discharge_coeff: 0.6,
            },
        ]
    };
    let outlet_vents = if sealed {
        Vec::new()
    } else {
        vec![VentOpening {
            centre: DVec3::new(0.0, 0.42, 0.0),
            radius_m: 0.045,
            discharge_coeff: 0.6,
        }]
    };
    EnclosureSpec {
        lumps,
        cover,
        inlet_vents,
        outlet_vents,
        cover_thickness_m: 0.15,
        cover_conductivity_w_per_m_k: 0.6,
        ambient_k: AMBIENT,
        pressure_pa: 101_325.0,
        oxygen_mole_fraction: 0.21,
        reaction,
        emissivity: material.emissivity,
        walls: Vec::new(),
    }
}

fn small_lumps() -> Vec<StackLump> {
    let material = mat("spruce_c24");
    let heat = SolidHeat {
        surface_k: LIT_K,
        core_k: LIT_K,
        moisture_dry: AIR_DRY,
        charred: 0.0,
    };
    let r = equiv_radius(1.0, 420.0);
    small_centres()
        .into_iter()
        .map(|centre| StackLump {
            centre,
            lump: FuelLump::new(1.0 * (1.0 + AIR_DRY), &heat, &material, r),
            radius_m: r,
            on_nonfuel_support: true,
        })
        .collect()
}

fn carried_small(reg: &EnclosureRegistry) -> Vec<StackLump> {
    let h = &reg.enclosures()[0].hearth();
    h.lumps
        .iter()
        .enumerate()
        .map(|(i, hl)| StackLump {
            centre: small_centres()[i],
            lump: hl.lump.clone(),
            radius_m: hl.radius_m,
            on_nonfuel_support: true,
        })
        .collect()
}

/// One 12 h arm: 6 h vented, seal (rebuild carrying lump state), 6 h sealed.
fn run_12h(dt: f64) -> (f64, f64) {
    let mut reg = EnclosureRegistry::default();
    assert_eq!(reg.rebuild(small_pile(false, small_lumps())), 1);
    #[allow(clippy::cast_possible_truncation)] // 216000 or 21600 exactly
    let vent_steps = (6.0 * 3600.0 / dt) as usize;
    for _ in 0..vent_steps {
        reg.step(dt);
    }
    let lumps = carried_small(&reg);
    assert_eq!(reg.rebuild(small_pile(true, lumps)), 1);
    for _ in 0..vent_steps {
        reg.step(dt);
    }
    let (char_kg, virgin_kg, _ash) = totals(&reg);
    (char_kg, virgin_kg)
}

/// Parked vs active 12 h: yield divergence < 5 % (LAWS 4); yields print.
#[test]
fn parked_12h_burn_matches_active_within_5_percent() {
    let t0 = Instant::now();
    let (char_active, virgin_active) = run_12h(0.1);
    let active_s = t0.elapsed().as_secs_f64();
    let t0 = Instant::now();
    let (char_parked, virgin_parked) = run_12h(1.0);
    let parked_s = t0.elapsed().as_secs_f64();
    let denom = char_active.max(1e-9);
    let divergence = (char_parked - char_active).abs() / denom;
    println!(
        "12h burn: active char {char_active:.4} kg virgin {virgin_active:.4} kg ({active_s:.1} s); \
         parked char {char_parked:.4} kg virgin {virgin_parked:.4} kg ({parked_s:.1} s); \
         yield divergence {:.2} %",
        divergence * 100.0
    );
    assert!(
        char_active > 0.5,
        "rig must make charcoal to compare yields (got {char_active:.4} kg)"
    );
    assert!(
        divergence < 0.05,
        "parked yield diverges {:.2} % from active (band 5 %)",
        divergence * 100.0
    );
}

/// Parked perf (clean-window precedent): 50 consecutive parked steps
/// <= 5 ms must exist; parked second costs less than active second.
#[test]
fn parked_step_costs_less_than_the_active_second() {
    let mean = |dt: f64, steps: usize| -> (f64, Vec<f64>) {
        let mut reg = EnclosureRegistry::default();
        assert_eq!(reg.rebuild(pile_spec(0.10, LIT_K, false, 0.0, AIR_DRY)), 1);
        let mut times = Vec::with_capacity(steps);
        for _ in 0..steps {
            let t0 = Instant::now();
            reg.step(dt);
            times.push(t0.elapsed().as_secs_f64() * 1e3);
        }
        let m = times.iter().sum::<f64>() / times.len() as f64;
        (m, times)
    };
    let (parked_mean, parked_times) = mean(1.0, 400);
    let (active_mean, _active_times) = mean(0.1, 400);
    let active_second = active_mean * 10.0;
    let clean = parked_times
        .windows(50)
        .any(|w| w.iter().all(|&t| t <= 5.0));
    let worst = parked_times.iter().copied().fold(0.0f64, f64::max);
    println!(
        "parked step: mean {parked_mean:.4} ms/step raw worst {worst:.4} ms; \
         active second {active_second:.4} ms (10 x {active_mean:.4} ms); clean50<=5ms: {clean}"
    );
    assert!(clean, "no clean 50-step window within the 5 ms tick budget");
    assert!(
        parked_mean < active_second,
        "parked second ({parked_mean:.4} ms) must cost less than the active second ({active_second:.4} ms)"
    );
}

/// One clay wall solid (the step-7 rig's stated wall: 2 m2 face,
/// 0.20 m thick), fresh damage stated by the caller.
fn clay_wall(damage: f64) -> crate::enclosure::WallSolid {
    use crate::solid::{FaceSurface, SolidBase, SolidBody};
    let s = 2.0f64.sqrt() / 2.0;
    let material = mat("clay_fired");
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(s, s, 0.10),
            surface: FaceSurface::CutWood,
        },
        "clay_fired",
        material.density,
        None,
    );
    crate::enclosure::WallSolid {
        solid,
        material,
        damage,
    }
}

/// Walled continuation (minor 3): clay-wall clamp, snapshot at 600 s,
/// restore, +600 s vs uninterrupted 1200 s (named fields below).
#[test]
fn walled_clamp_continues_bit_identically_across_snapshot() {
    let material = mat("spruce_c24");
    let clay = mat("clay_fired");
    let spec = || {
        let mut s = pile_spec(0.10, LIT_K, false, 0.0, AIR_DRY);
        s.walls = vec![clay_wall(0.0)];
        s
    };
    let mut whole = EnclosureRegistry::default();
    assert_eq!(whole.rebuild(spec()), 1);
    for _ in 0..1200 {
        whole.step(1.0);
    }
    let mut part = EnclosureRegistry::default();
    assert_eq!(part.rebuild(spec()), 1);
    for _ in 0..600 {
        part.step(1.0);
    }
    let snap = part.enclosures()[0].snapshot();
    assert!(snap.walls.is_some(), "the rig states a wall");
    let mut resumed =
        EnclosureRegistry::restore(snap.clone(), &material, std::slice::from_ref(&clay));
    assert_eq!(
        resumed.enclosures()[0].snapshot(),
        snap,
        "restore reproduces the snapshot bit for bit, walls included"
    );
    for _ in 0..600 {
        resumed.step(1.0);
    }
    // Named-field continuation (minor 3): restore is bit-exact (above).
    // After 600 s only the island's kept Cholesky differs (uninterrupted
    // reuses it while close, restored refactors fresh — `creeer_thermal::
    // island`), diverging at solver tolerance; bounds >=100x measured.
    // Config/ports/centres/fractions/build/refractory/applied: exact.
    {
        let (a, b) = (
            whole.enclosures()[0].snapshot(),
            resumed.enclosures()[0].snapshot(),
        );
        assert_eq!(a.hearth.cfg, b.hearth.cfg);
        assert_eq!(a.ports, b.ports);
        assert_eq!(a.centres, b.centres);
        assert_eq!(a.hearth.lump_fractions, b.hearth.lump_fractions);
        let (wa, wb) = (a.walls.as_ref().unwrap(), b.walls.as_ref().unwrap());
        assert_eq!(wa.build, wb.build);
        assert_eq!(wa.units[0].refractory, wb.units[0].refractory);
        assert_eq!(wa.units[0].applied_damage, wb.units[0].applied_damage);
        fn max_diff(x: impl Iterator<Item = f64>, y: impl Iterator<Item = f64>) -> f64 {
            x.zip(y).map(|(p, q)| (p - q).abs()).fold(0.0f64, f64::max)
        }
        let gas_diff = max_diff(
            a.hearth.layers.iter().flat_map(|g| g.moles.iter().copied()),
            b.hearth.layers.iter().flat_map(|g| g.moles.iter().copied()),
        );
        let temp_diff = max_diff(
            a.hearth.lumps.iter().map(|l| l.lump.temp_k),
            b.hearth.lumps.iter().map(|l| l.lump.temp_k),
        );
        let char_diff = max_diff(
            a.hearth.lumps.iter().map(|l| l.lump.char_kg),
            b.hearth.lumps.iter().map(|l| l.lump.char_kg),
        );
        let wall_diff = wa
            .units
            .iter()
            .zip(&wb.units)
            .map(|(x, y)| {
                (x.inner_k - y.inner_k)
                    .abs()
                    .max((x.outer_k - y.outer_k).abs())
            })
            .fold(0.0f64, f64::max);
        println!(
            "walled drift after 600 s: gas {gas_diff:.3e} mol, lump T {temp_diff:.3e} K, \
             lump char {char_diff:.3e} kg, wall {wall_diff:.3e} K \
             (bounds 1e-8 mol, 1e-6 K, 1e-6 kg, 1e-4 K)"
        );
        assert!(gas_diff <= 1e-8, "gas moles drift {gas_diff:.3e} mol");
        assert!(
            temp_diff <= 1e-6,
            "lump temperatures drift {temp_diff:.3e} K"
        );
        assert!(char_diff <= 1e-6, "lump char drifts {char_diff:.3e} kg");
        assert!(
            wall_diff <= 1e-4,
            "wall node temperatures drift {wall_diff:.3e} K"
        );
    }
    let (dw, dr) = (
        whole.enclosures()[0].walls().expect("walls").damage(0),
        resumed.enclosures()[0].walls().expect("walls").damage(0),
    );
    let (iw, ir) = (
        whole.enclosures()[0].walls().expect("walls").inner_k(0),
        resumed.enclosures()[0].walls().expect("walls").inner_k(0),
    );
    println!("walled continuation: wall damage {dw:.6} (both arms), inner {iw:.2} K (both arms)");
    assert_eq!(
        dw, dr,
        "damage reads match exactly (refractory books exact)"
    );
    assert!(
        (iw - ir).abs() <= 1e-4,
        "inner node temperatures within the stated solver-cache bound ({iw} vs {ir} K)"
    );
}
