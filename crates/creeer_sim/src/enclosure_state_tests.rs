//! G3.2 fire step 9 (research section 8 step 9, LAWS 10): save/load
//! continuation is bit-identical, and a parked (1 Hz) clamp burn matches
//! the active (10 Hz) burn within the stated tolerance over 12 h.
//! The continuation state is the enclosure snapshot (hearth gas layers,
//! per-lump fuel books, ports, wall units): snapshot -> codec bytes ->
//! restore must reproduce the uninterrupted run's state bit for bit.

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

/// Exact continuation compare: every fuel book, gas mole and port,
/// bit for bit (f64 equality, no tolerance — LAWS 10).
fn assert_same(a: &EnclosureRegistry, b: &EnclosureRegistry) {
    let (ea, eb) = (&a.enclosures()[0], &b.enclosures()[0]);
    let (sa, sb) = (ea.snapshot(), eb.snapshot());
    assert_eq!(sa, sb, "restored continuation state differs bit for bit");
    assert_eq!(ea.ports(), eb.ports());
}

/// Mid-burn snapshot/restore: run the vented pile 300 s, snapshot
/// through codec bytes, restore, run 300 s more; the uninterrupted
/// 600 s run must land on exactly the same state.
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

/// 9-lump single-layer pile rig for the 12 h parked comparison (half
/// the 18-lump scene pile; the divergence fraction is the quantity
/// under test, not the absolute yield, which the scene test pins).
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

/// One 12 h arm: 6 h vented, seal (rebuild carrying lump state, as
/// patching a real clamp preserves the pile), 6 h sealed. `dt` is the
/// arm's step (0.1 active, 1.0 parked); simulated time is identical.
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

/// Parked vs active 12 h (research step 9 test): charcoal yield
/// divergence < 5 % under the same law at coarser resolution (LAWS 4).
/// Both measured yields print; the band is asserted, never loosened.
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

/// Parked perf (strata/kiln/scene clean-window precedent): a parked
/// 1 s step and the active 10x0.1 s second, timed; a clean window of
/// 50 consecutive parked steps each <= 5 ms must exist (a genuine
/// over-budget cost fails every window), and the parked second must
/// cost less than the active second. Raw numbers always print.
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

/// Walled continuation (fix round 1, minor 3): a clamp against a
/// real clay wall, burned 600 s, snapshot mid-burn, restored, then
/// 600 s more against the uninterrupted 1200 s run. The whole
/// `EnclosureState` — hearth books, gas, ports, wall units with
/// their retained solids — must match bit for bit (named fields:
/// everything the snapshot carries; no tolerance).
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
    let mut resumed = EnclosureRegistry::restore(snap.clone(), &material, &[clay.clone()]);
    assert_eq!(
        resumed.enclosures()[0].snapshot(),
        snap,
        "restore reproduces the snapshot bit for bit, walls included"
    );
    for _ in 0..600 {
        resumed.step(1.0);
    }
    assert_same(&whole, &resumed);
    let (dw, dr) = (
        whole.enclosures()[0].walls().expect("walls").damage(0),
        resumed.enclosures()[0].walls().expect("walls").damage(0),
    );
    let (iw, ir) = (
        whole.enclosures()[0].walls().expect("walls").inner_k(0),
        resumed.enclosures()[0].walls().expect("walls").inner_k(0),
    );
    println!("walled continuation: wall damage {dw:.6} (both arms), inner {iw:.2} K (both arms)");
    assert_eq!(dw, dr);
    assert_eq!(iw, ir);
}
