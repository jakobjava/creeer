//! A swing's speed follows the measured law from the measured strikes, and its blow conserves
//! momentum.

use super::*;
use crate::tools::Kind;

/// A tool of `mass` (kg) whose moment of inertia about its handle's end is `inertia`, balanced
/// `balance` m up, striking `strike` m out.
fn tool(mass: f64, inertia: f64, balance: f64, strike: f64) -> Tool {
    Tool {
        name: "test".into(),
        model: "test".into(),
        kind: Kind::Axe,
        mass,
        head: 0.5 * mass,
        length: strike,
        grip: 0.05,
        radius: 0.016,
        carry: balance,
        carry_radius: 0.016,
        gyration: (inertia / mass).sqrt(),
        strike,
        edge: None,
        teeth: None,
        hardness: 6e9,
        tip: 0.003,
    }
}

/// A uniform rod of `mass` and `length`, struck with at its end.
fn rod(mass: f64, length: f64) -> Tool {
    tool(mass, mass * length * length / 3.0, 0.5 * length, length)
}

#[test]
fn the_volunteers_rods_are_swung_as_fast_as_they_swung_them() {
    // The 1 kg, 65 cm rod at its end: the mean the men reached.
    assert!((swing(&rod(1.0, 0.65)).speed - 23.9).abs() < 1e-9);
    // The others the men swung (0.5–1.5 kg, 40–90 cm): within the 14.0–35.5 m/s they reached.
    for mass in [0.5, 1.0, 1.5] {
        for length in [0.4, 0.65, 0.9] {
            let v = swing(&rod(mass, length)).speed;
            assert!((14.0..=35.5).contains(&v), "{mass} kg, {length} m: {v} m/s");
        }
    }
}

#[test]
fn a_bat_is_swung_a_little_slower_than_collegiate_batters_swing_it() {
    // A baseball bat: 0.88 kg, about 0.25 kg·m² about the knob, its sweet spot 0.71 m out.
    let bat = tool(0.88, 0.25, 0.58, 0.71);
    let v = swing(&bat).speed;
    // Trained batters reach 24.7–26.8 m/s there (Fleisig et al. 2002); the volunteers less.
    assert!((19.0..24.7).contains(&v), "{v} m/s");
}

#[test]
fn speed_falls_with_swing_weight_as_measured_and_not_with_mass() {
    let light = swing(&tool(1.0, 0.5, 0.6, 0.8));
    let heavy = swing(&tool(1.0, 1.0, 0.6, 0.8));
    assert!((heavy.spin / light.spin - det::pow(0.5, 0.27)).abs() < 1e-12);
    // The same swing-weight twice as heavy: as fast (Cross and Bower: speed independent of
    // mass at a given swing-weight).
    let massive = swing(&tool(2.0, 1.0, 0.6, 0.8));
    assert!((massive.spin - heavy.spin).abs() < 1e-12);
    // Heavier swings carry more energy for all that (n < 0.5).
    assert!(heavy.energy > light.energy);
}

#[test]
fn the_packs_tools_strike_hard_and_take_their_time() {
    let data = creeer_data::Data::base();
    let rod = swing(&rod(1.0, 0.65));
    for t in Tool::all(&data).expect("tools") {
        let s = swing(&t);
        println!(
            "{}: {:.1} rad/s, {:.1} m/s, {:.0} J, effective {:.2} kg, raised {:.2} s, struck {:.3} s, blow at {:.2} s",
            t.name,
            s.spin,
            s.speed,
            s.energy,
            s.mass,
            s.raise,
            s.strike,
            s.to_blow()
        );
        // Heavier than the volunteers' rod: slower, and the saw lighter: faster.
        let inertia = t.mass * t.gyration * t.gyration;
        assert_eq!(s.spin < rod.spin, inertia > ROD_INERTIA, "{}", t.name);
        assert!(s.mass > 0.0 && s.mass < t.mass);
        assert!(s.strike < 0.3 && s.raise > s.strike, "{}", t.name);
        // Its blow falls at its own raise + downswing, sooner than the old fixed second and
        // inside the sustainable cycle that gates the next swing.
        assert!((s.to_blow() - (s.raise + s.strike)).abs() < 1e-12);
        assert!(s.to_blow() < 1.0 && s.to_blow() < CYCLE, "{}", t.name);
    }
}

#[test]
fn a_light_tool_blows_sooner_than_a_heavy_one_and_the_saws_stroke_is_fastest() {
    let data = creeer_data::Data::base();
    let tools = Tool::all(&data).expect("tools");
    let blow = |name: &str| {
        let t = tools.iter().find(|t| t.name == name).expect(name);
        swing(t).to_blow()
    };
    let (saw, axe, pick, shovel) = (
        blow("bow_saw"),
        blow("axe"),
        blow("pickaxe"),
        blow("shovel"),
    );
    // The bow saw's stroke is fast (its downswing is a tenth of a second); the heavy pick
    // and shovel are slow to raise. No two tools share a blow time.
    assert!(
        saw < axe && axe < pick && axe < shovel,
        "{saw} {axe} {pick} {shovel}"
    );
    assert!(saw < 0.35 && pick > 0.6, "saw {saw} s, pick {pick} s");
    // The same law for a made tool and bare hands, from mass and balance alone: a stone in
    // the fist blows sooner than the axe, bare hands sooner than a stone.
    let stone = swing_of(1.0, 0.45, 0.4, 0.55);
    let hands = crate::dig::hands();
    assert!(
        hands.to_blow() < stone.to_blow() && stone.to_blow() < axe,
        "{} {} {axe}",
        hands.to_blow(),
        stone.to_blow()
    );
    // Raising follows the hands' spare strength: a heavier tool at the same balance takes
    // longer to raise, and one balanced further out takes longer than one at the grip.
    assert!(raise_time(3.0, 0.7) > raise_time(1.0, 0.7));
    assert!(raise_time(1.0, 0.7) > raise_time(1.0, 0.3));
}

#[test]
fn a_very_heavy_swing_blows_after_the_cycle_at_its_own_time() {
    // A 60 kg rod 1.4 m long held by its end: the hands' spare acceleration is floored at
    // 0.5 m/s² (carry::plan_spare), so the raise alone takes seconds: its blow falls after
    // the 2 s cycle that gates ordinary swings. Client and server must agree on when:
    // the span is the cycle or the blow plus a downswing to free the tool, whichever is
    // longer, and the blow is drawn/heard at the blow, inside that span.
    let heavy = swing_of(60.0, 1.4 / 3.0_f64.sqrt(), 0.7, 1.4);
    assert!(heavy.to_blow() > CYCLE, "blow at {} s", heavy.to_blow());
    let span = heavy.span();
    assert!(span > heavy.to_blow(), "span {span} covers the blow");
    assert_eq!(heavy.progress(heavy.to_blow()), Some(1.0));
    assert_eq!(heavy.progress(-0.1), None);
    assert_eq!(heavy.progress(span), None);
    let mid_raise = heavy.progress(0.5 * heavy.raise).unwrap();
    assert!((-1.0..0.0).contains(&mid_raise), "raising: {mid_raise}");
    let mid_strike = heavy.progress(heavy.raise + 0.5 * heavy.strike).unwrap();
    assert!(
        (mid_strike - 0.25).abs() < 1e-12,
        "spin builds evenly: {mid_strike}"
    );
    let freeing = heavy
        .progress(heavy.to_blow() + 0.5 * (span - heavy.to_blow()))
        .unwrap();
    assert!((1.0..2.0).contains(&freeing), "freeing: {freeing}");
    // An ordinary tool's span is the cycle, unchanged.
    let axe = swing(&rod(1.0, 0.65));
    assert_eq!(axe.span(), CYCLE);
    assert_eq!(axe.progress(axe.to_blow()), Some(1.0));
}

#[test]
fn a_point_carried_with_a_turning_body_keeps_its_place_on_it() {
    use creeer_math::Frame64;
    use creeer_math::glam::{DQuat, DVec3};
    // A point 1 m out on a body that turns 90° about z and moves 2 m along x: carried
    // translation-only it would sit at (3, 0, 0); on the body it is at (2, 1, 0).
    let was = Frame64::new(DVec3::new(1.0, 0.0, 0.0), DQuat::IDENTITY);
    let now = Frame64::new(
        DVec3::new(3.0, 0.0, 0.0),
        DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2),
    );
    let point = DVec3::new(2.0, 0.0, 0.0);
    let carried = carried_to(point, was, now);
    assert!(
        (carried - DVec3::new(3.0, 1.0, 0.0)).length() < 1e-9,
        "carried to {carried}"
    );
    // Unmoved body: the point stands.
    assert_eq!(carried_to(point, was, was), point);
}

#[test]
fn a_wrong_prediction_is_replaced_and_never_sounded_twice() {
    // Predicted landed, server agrees: nothing more.
    assert_eq!(correction(Some(true), false), BlowCorrection::Agrees);
    // Predicted miss, server agrees: nothing more.
    assert_eq!(correction(Some(false), true), BlowCorrection::Agrees);
    // Predicted miss (a whoosh is sounding), server landed: stop the whoosh, sound the blow.
    assert_eq!(
        correction(Some(false), false),
        BlowCorrection::ReplaceWhoosh
    );
    // Predicted landed (its thud has sounded and cannot be recalled), server missed:
    // no second sound is added.
    assert_eq!(correction(Some(true), true), BlowCorrection::AlreadySounded);
    // Nothing sounded yet: the report sounds alone (the pending path).
    assert_eq!(correction(None, false), BlowCorrection::SoundAlone);
    assert_eq!(correction(None, true), BlowCorrection::SoundAlone);
}

#[test]
fn a_blow_conserves_momentum_and_bounces_by_its_restitution() {
    // Equal effective masses, no bounce: half the speed's momentum each.
    let j = impulse(10.0, 2.0, 2.0, 0.0);
    assert!((j - 10.0).abs() < 1e-12);
    // A perfect bounce off an immovable body: twice the tool's momentum.
    let j = impulse(10.0, 2.0, f64::INFINITY, 1.0);
    assert!((j - 40.0).abs() < 1e-12);
}
