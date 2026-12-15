//! A post in the ground (`soil.rs`) against the rigid short post's limit (Broms 1964; Brinch
//! Hansen 1961): a short post in sand, free at its head, loaded across at height e.

use crate::soil::Soil;
use creeer_math::glam::{DMat3, DVec3};
use creeer_physics::structure::section::STEEL_S235;
use creeer_physics::structure::{ImplicitSolver, Material, Scheme, Section, StructureBuilder};

const G: f64 = 9.81;

/// The shipped pack's sand row as a `Soil` (1,800 kg/m³, 30°, no cohesion; its spring
/// numbers are the shipped loose rows': 0.1 / 0.02 / 2.0, T08).
fn sand() -> Soil {
    Soil {
        density: 1800.0,
        friction: 30f64.to_radians(),
        cohesion: 0.0,
        ultimate_slip_share: 0.1,
        soil_damping: 0.02,
        soil_interaction: 2.0,
    }
}

/// A post as [`post`], in the given soil.
fn post_in(soil: Soil, buried: f64, e: f64, load: f64) -> (f64, f64) {
    let timber = Material {
        youngs_modulus: 11.0e9,
        shear_modulus: 0.69e9,
        density: 420.0,
        yield_strength: 1.0e9,
        ultimate_strength: 1.0e9,
        damping: 0.05,
        ..STEEL_S235
    };
    let d = 0.15;
    let mut b = StructureBuilder::new();
    let span = 0.1;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let below = (buried / span).round() as usize;
    let mut nodes = Vec::new();
    for k in 0..=below {
        nodes.push(b.node(DVec3::new(0.0, -buried + span * k as f64, 0.0)));
    }
    let head = b.node(DVec3::new(0.0, e, 0.0));
    nodes.push(head);
    for w in nodes.windows(2) {
        b.beam_oriented(w[0], w[1], Section::solid_round(d), timber, DVec3::X);
    }
    b.mass(head, 1.0, DMat3::IDENTITY * 0.01);
    let mut s = b.build();
    s.gravity = DVec3::ZERO;
    // Each buried node's spring stands for its share of the length (half at the ends).
    for (k, &node) in nodes.iter().enumerate().take(below + 1) {
        let z = buried - span * k as f64;
        let share = if k == 0 || k == below {
            0.5 * span
        } else {
            span
        };
        let law = soil.spring(d, z.max(0.01), share, G);
        s.anchor(node, DVec3::Y, &law);
    }
    let mut solver = ImplicitSolver::new(&s, Scheme::Newmark, 1.0 / 60.0, 1);
    let mut before = 0.0;
    for tick in 0..600 {
        if tick == 540 {
            before = s.displacement(head).x;
        }
        let t = (f64::from(tick) / 480.0).min(1.0);
        s.load[head] = DVec3::X * load * t;
        solver.step(&mut s);
    }
    (s.displacement(head).x, s.displacement(head).x - before)
}

/// A 150 mm timber post, `buried` m in sand and `e` m above it, springs every 0.1 m
/// below; ramped across at its head to `load` N over 8 s and held 2 s: its head's
/// sideways travel at the end, and over its last second.
fn post(buried: f64, e: f64, load: f64) -> (f64, f64) {
    post_in(sand(), buried, e, load)
}

/// The ultimate pressure's slope a = 3·K_p·γ·d (N/m²) in this sand.
fn slope() -> f64 {
    let (gamma, d) = (1800.0 * G, 0.15);
    let t = creeer_math::det::tan(std::f64::consts::FRAC_PI_4 + 15f64.to_radians());
    3.0 * t * t * gamma * d
}

/// Broms' capacity: the soil's pressure in front all the way down, a force at the toe.
fn broms(buried: f64, e: f64) -> f64 {
    slope() * buried * buried * buried / (6.0 * (e + buried))
}

/// The rigid post's limit with the pressure on both sides of where it turns, at z_r (Brinch
/// Hansen's 1961 method for a uniform soil's triangle of pressure): moments about the load,
/// e·z_r² + ⅔·z_r³ = e·L²/2 + L³/3, and H = a/2·(2·z_r² − L²).
fn both_sides(buried: f64, e: f64) -> f64 {
    let target = e * buried * buried / 2.0 + buried * buried * buried / 3.0;
    let (mut lo, mut hi) = (0.0, buried);
    for _ in 0..60 {
        let z = 0.5 * (lo + hi);
        if e * z * z + 2.0 / 3.0 * z * z * z < target {
            lo = z;
        } else {
            hi = z;
        }
    }
    0.5 * slope() * (2.0 * lo * lo - buried * buried)
}

/// Below the limit the post leans (near it, by degrees: its soil flows) and comes to rest;
/// above it, it is pushed over. (Broms' toe force is
/// the cruder bound: 848 N against 543 N here; the springs take the pressure behind too.)
#[test]
fn a_short_post_in_sand_fails_at_its_limit() {
    let (buried, e) = (0.8, 1.6);
    let h = both_sides(buried, e);
    assert!(h < broms(buried, e));
    let holds = post(buried, e, 0.9 * h);
    let fails = post(buried, e, 1.1 * h);
    assert!(
        holds.0 < 0.3 && holds.1.abs() < 1e-3,
        "at 0.9 H_u ({h:.0} N) it leaned {holds:?} m"
    );
    assert!(fails.0 > 1.0, "at 1.1 H_u it leaned only {fails:?} m");
}

/// A spring's numbers are its soil row's (T08): at the shipped values the spring is
/// today's (slip a tenth of the diameter, failure at a hundred times that, damping
/// 0.02 s, interaction 2), its withdrawal is finite and symmetric — the Fellenius
/// skin friction (N) over the node's span, bearing and withdrawal alike — and an
/// invented row (the law-2 pack's: 0.03 / 0.09 / 1.0) springs by its own numbers.
#[test]
fn spring_numbers_come_from_the_soil_row() {
    let (d, z, span) = (0.15, 0.4, 0.1);
    let shipped = sand().spring(d, z, span, G);
    assert_eq!(shipped.slip_at_peak, 0.1 * d);
    assert_eq!(shipped.slip_at_failure, 100.0 * shipped.slip_at_peak);
    assert_eq!(shipped.damping, 0.02);
    assert_eq!(shipped.interaction, 2.0);
    // Fellenius' β-method skin over this span, worked out here (N).
    let phi = 30f64.to_radians();
    let beta = (1.0 - creeer_math::det::sin(phi)) * creeer_math::det::tan(2.0 / 3.0 * phi);
    let skin = (beta * 1800.0 * G * z) * std::f64::consts::PI * d * span;
    assert!(shipped.withdrawal.is_finite(), "withdrawal is no sentinel");
    assert!(
        (shipped.withdrawal - skin).abs() < 1e-9 * skin,
        "withdrawal {} N, skin {skin} N",
        shipped.withdrawal
    );
    assert_eq!(shipped.bearing, shipped.withdrawal);

    let invented = Soil {
        ultimate_slip_share: 0.03,
        soil_damping: 0.09,
        soil_interaction: 1.0,
        ..sand()
    }
    .spring(d, z, span, G);
    assert_eq!(invented.slip_at_peak, 0.03 * d);
    assert_eq!(invented.slip_at_failure, 100.0 * invented.slip_at_peak);
    assert_eq!(invented.damping, 0.09);
    assert_eq!(invented.interaction, 1.0);
    // The row's density/friction/cohesion are unchanged, so its skin (and withdrawal)
    // is the shipped sand's: only the stated spring numbers moved.
    assert_eq!(invented.withdrawal, shipped.withdrawal);
}

/// The invented row answers differently in the ground (LAWS law 2): at a load the
/// shipped sand just holds, a soil reaching its ultimate at 3 % of the diameter
/// (its p–y curve steepened to the ultimate over that slip, above the subgrade
/// stiffness) leans measurably less — and still holds.
#[test]
fn an_invented_soil_changes_how_a_post_answers() {
    let (buried, e) = (0.8, 1.6);
    let load = 0.9 * both_sides(buried, e);
    let shipped = post(buried, e, load);
    let invented = post_in(
        Soil {
            ultimate_slip_share: 0.03,
            soil_damping: 0.09,
            soil_interaction: 1.0,
            ..sand()
        },
        buried,
        e,
        load,
    );
    assert!(
        invented.0 < 0.3 && invented.0 < shipped.0,
        "invented leaned {invented:?} m, shipped {shipped:?} m at {load:.0} N"
    );
}

/// Runs `f`, returning its panic message (or `None` if it returned normally).
fn panic_message(f: impl FnOnce()) -> Option<String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .err()
        .map(|e| {
            if let Some(s) = e.downcast_ref::<String>() {
                s.clone()
            } else if let Some(s) = e.downcast_ref::<&str>() {
                (*s).to_owned()
            } else {
                "a panic with no message".to_owned()
            }
        })
}

/// Audit M3 (API half): a near-vertical friction angle makes the Meyerhof factors
/// overflow (NaN at 89.9° with no cohesion, an astronomic bearing with it). The
/// soil API refuses it by name; an admitted extreme (54°) still answers finite.
#[test]
fn a_post_in_a_near_vertical_friction_soil_is_refused() {
    let vertical = Soil {
        friction: 89.9f64.to_radians(),
        cohesion: 0.0,
        ..sand()
    };
    for (what, msg) in [
        (
            "tip",
            panic_message(|| {
                let _ = vertical.tip(0.15, 1.0, G);
            }),
        ),
        (
            "spring",
            panic_message(|| {
                let _ = vertical.spring(0.15, 1.0, 0.1, G);
            }),
        ),
    ] {
        let msg =
            msg.unwrap_or_else(|| panic!("{what} at 89.9 degrees of friction did not refuse"));
        assert!(msg.contains("friction"), "{what}: {msg}");
    }
    // The admitted extreme (54 degrees) bears a large but finite force: with the
    // audit inputs (d = 0.15 m, z = 1 m, 1800 kg/m^3) about 2e5 N, far under 1e7 N.
    let extreme = Soil {
        friction: 54.0f64.to_radians(),
        cohesion: 0.0,
        ..sand()
    };
    let tip = extreme.tip(0.15, 1.0, G);
    assert!(tip.is_finite() && tip < 1e7, "54 degrees tip {tip} N");
}

/// Audit M4: out-of-reason spring/tip inputs are refused with a named message
/// instead of manufacturing infinite, NaN or negative joint laws. (Depth zero
/// stays admitted: the prescribed bound is z >= 0 and the 1 N floors stand.)
#[test]
fn soil_springs_refuse_out_of_reason_inputs() {
    type Refusal<'a> = Box<dyn FnOnce() + 'a>;
    let base = sand();
    let cases: Vec<(&str, Refusal<'_>)> = vec![
        (
            "diameter",
            Box::new(|| {
                let _ = base.spring(0.0, 1.0, 0.1, G);
            }),
        ),
        (
            "diameter",
            Box::new(|| {
                let _ = base.spring(-0.15, 1.0, 0.1, G);
            }),
        ),
        (
            "span",
            Box::new(|| {
                let _ = base.spring(0.15, 1.0, 0.0, G);
            }),
        ),
        (
            "span",
            Box::new(|| {
                let _ = base.spring(0.15, 1.0, -1.0, G);
            }),
        ),
        (
            "depth",
            Box::new(|| {
                let _ = base.spring(0.15, -0.5, 0.1, G);
            }),
        ),
        (
            "gravity",
            Box::new(|| {
                let _ = base.spring(0.15, 1.0, 0.1, 0.0);
            }),
        ),
        (
            "friction",
            Box::new(|| {
                let nan = Soil {
                    friction: f64::NAN,
                    ..base
                };
                let _ = nan.spring(0.15, 1.0, 0.1, G);
            }),
        ),
        (
            "friction",
            Box::new(|| {
                let at55 = Soil {
                    friction: 55.0f64.to_radians(),
                    ..base
                };
                let _ = at55.tip(0.15, 1.0, G);
            }),
        ),
        (
            "density",
            Box::new(|| {
                let bad = Soil {
                    density: f64::INFINITY,
                    ..base
                };
                let _ = bad.tip(0.15, 1.0, G);
            }),
        ),
        (
            "cohesion",
            Box::new(|| {
                let bad = Soil {
                    cohesion: f64::NAN,
                    ..base
                };
                let _ = bad.spring(0.15, 1.0, 0.1, G);
            }),
        ),
        (
            "ultimate_slip_share",
            Box::new(|| {
                let bad = Soil {
                    ultimate_slip_share: 0.0,
                    ..base
                };
                let _ = bad.spring(0.15, 1.0, 0.1, G);
            }),
        ),
        (
            "soil_damping",
            Box::new(|| {
                let bad = Soil {
                    soil_damping: -0.02,
                    ..base
                };
                let _ = bad.spring(0.15, 1.0, 0.1, G);
            }),
        ),
        (
            "soil_interaction",
            Box::new(|| {
                let bad = Soil {
                    soil_interaction: f64::NAN,
                    ..base
                };
                let _ = bad.spring(0.15, 1.0, 0.1, G);
            }),
        ),
    ];
    for (what, run) in cases {
        let msg = panic_message(run).unwrap_or_else(|| panic!("{what} was not refused"));
        assert!(msg.contains(what), "{what}: {msg}");
    }
}
