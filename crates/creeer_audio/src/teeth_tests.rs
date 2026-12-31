#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
use super::*;
use crate::analysis::spectrum;
use crate::offline::alone;
use creeer_math::glam::DQuat;

const RATE: f32 = 48_000.0;

fn lib() -> Library {
    Library::base()
}

fn plank<'l>(l: &'l Library) -> Body<'l> {
    let spruce = l.matter("spruce_c24").unwrap();
    Body::boxed(
        spruce,
        DVec3::new(0.5, 0.02, 0.02),
        (DVec3::ZERO, DQuat::IDENTITY),
        None,
    )
}

fn saw(l: &Library, s: &Stroke) -> VoiceSpec {
    let solid = plank(l);
    crate::teeth::toothed(l, &solid, None, s, (DVec3::ZERO, DVec3::X), 1, 7)
}

/// The spectrum's loudest bin in a band about `rate`: its frequency.
fn band_peak(sound: &[f32], rate: f64) -> f64 {
    let sp = spectrum(sound, RATE);
    let band: Vec<(f64, f64)> = sp
        .iter()
        .filter(|(f, _)| *f > 20.0 && (*f - rate).abs() < 0.5 * rate)
        .cloned()
        .collect();
    band.iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(f, _)| *f)
        .unwrap_or(0.0)
}

#[test]
fn the_rasp_pitches_at_speed_over_tooth_spacing() {
    let l = lib();
    for (speed, spacing, rate) in [
        (0.5, 0.003, 166.67),
        (1.0, 0.003, 333.33),
        (0.5, 0.0015, 333.33),
    ] {
        let s = Stroke {
            speed,
            spacing,
            force: 20.0,
            width: 0.003,
        };
        let sound = alone(saw(&l, &s), RATE, 1.0);
        let got = band_peak(&sound, rate);
        assert!(
            (got - rate).abs() < 0.1 * rate,
            "speed {speed} spacing {spacing}: pitch {got:.1} Hz, speed/spacing {rate:.1}"
        );
    }
}

#[test]
fn twice_the_force_is_so_much_louder() {
    let l = lib();
    let base = Stroke {
        speed: 0.5,
        spacing: 0.003,
        force: 20.0,
        width: 0.003,
    };
    let loud = Stroke {
        speed: 0.5,
        spacing: 0.003,
        force: 40.0,
        width: 0.003,
    };
    let a = alone(saw(&l, &base), RATE, 0.8);
    let b = alone(saw(&l, &loud), RATE, 0.8);
    let rms = |s: &[f32]| {
        let win: Vec<f32> = s[(0.2 * f64::from(RATE)) as usize..].to_vec();
        (win.iter().map(|x| x * x).sum::<f32>() / win.len() as f32).sqrt()
    };
    let ra = rms(&a);
    let rb = rms(&b);
    let db = 20.0 * (rb / ra.max(1e-12)).log10();
    assert!(
        (db - 3.0).abs() < 0.5,
        "twice the force came out {db:.2} dB louder, expected 3 dB"
    );
}

#[test]
fn silence_at_rest() {
    let l = lib();
    let solid = plank(&l);
    // A stroke that does not move severs nothing: no tooth passes, no edge cuts.
    let still = Stroke {
        speed: 0.0,
        spacing: 0.003,
        force: 20.0,
        width: 0.003,
    };
    let a = alone(
        crate::teeth::toothed(&l, &solid, None, &still, (DVec3::ZERO, DVec3::X), 1, 7),
        RATE,
        0.5,
    );
    assert!(
        a.iter().all(|x| x.abs() < 1e-9),
        "a stopped toothed stroke sounds"
    );
    let edge = Stroke {
        speed: 0.0,
        spacing: 0.0,
        force: 40.0,
        width: 0.002,
    };
    let b = alone(
        crate::teeth::edged(&l, &solid, None, &edge, (DVec3::ZERO, DVec3::X), 1, 7),
        RATE,
        0.5,
    );
    assert!(b.iter().all(|x| x.abs() < 1e-9), "a stopped edge sounds");
    // No force, no sound either way.
    let limp = Stroke {
        speed: 0.5,
        spacing: 0.003,
        force: 0.0,
        width: 0.003,
    };
    let c = alone(
        crate::teeth::toothed(&l, &solid, None, &limp, (DVec3::ZERO, DVec3::X), 1, 7),
        RATE,
        0.5,
    );
    assert!(
        c.iter().all(|x| x.abs() < 1e-9),
        "a toothed stroke without force sounds"
    );
}

#[test]
fn no_click_at_the_beginning() {
    let l = lib();
    let s = Stroke {
        speed: 0.5,
        spacing: 0.003,
        force: 20.0,
        width: 0.003,
    };
    let sound = alone(saw(&l, &s), RATE, 0.6);
    let begin: f32 = sound[..240].iter().map(|x| x.abs()).fold(0.0, f32::max);
    let steady: f32 = sound[(0.1 * f64::from(RATE)) as usize..]
        .iter()
        .map(|x| x.abs())
        .fold(0.0, f32::max);
    assert!(
        begin < 0.3 * steady.max(1e-9),
        "the sound begins with a click: {begin} against {steady}"
    );
}

#[test]
fn no_click_at_the_end() {
    let l = lib();
    let s = Stroke {
        speed: 0.5,
        spacing: 0.003,
        force: 20.0,
        width: 0.003,
    };
    let spec = saw(&l, &s);
    let mut voice = crate::voice::Voice::new(spec, RATE, 0);
    let mut before = Vec::new();
    for _ in 0..(0.4 * f64::from(RATE)) as usize {
        before.push(voice.sample());
    }
    voice.stopping = true;
    let around = voice.sample();
    let mut after_max: f32 = 0.0;
    for _ in 0..100 {
        after_max = after_max.max(voice.sample().abs());
    }
    let before_max: f32 = before.iter().map(|x| x.abs()).fold(0.0, f32::max);
    assert!(
        around.abs() < 0.5 * before_max.max(1e-9) && after_max < 0.5 * before_max.max(1e-9),
        "stopping clicks: {around} then {after_max} against {before_max}"
    );
}

#[test]
fn the_edge_hisses_brighter_as_it_moves_faster() {
    let l = lib();
    let solid = plank(&l);
    let centroid = |speed: f64| -> f64 {
        let s = Stroke {
            speed,
            spacing: 0.0,
            force: 40.0,
            width: 0.002,
        };
        let a = alone(
            crate::teeth::edged(&l, &solid, None, &s, (DVec3::ZERO, DVec3::X), 1, 7),
            RATE,
            0.8,
        );
        let sp = spectrum(&a, RATE);
        let tot: f64 = sp.iter().map(|(f, x)| f * x * x).sum::<f64>();
        let w: f64 = sp.iter().map(|(_, x)| x * x).sum::<f64>();
        tot / w
    };
    let slow = centroid(0.5);
    let fast = centroid(1.0);
    assert!(
        fast > 1.5 * slow,
        "doubling the speed should brighten the hiss: {slow:.0} to {fast:.0} Hz centroid"
    );
}

/// A stroke begun slowly and then made faster is as loud as one that was fast from the start: how it
/// began must not stay in it.
#[test]
fn a_stroke_sounds_as_it_goes_now_not_as_it_began() {
    let l = lib();
    let solid = plank(&l);
    let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
    for (spacing, of) in [
        (
            0.003,
            toothed
                as fn(
                    &Library,
                    &Body<'_>,
                    Option<&Body<'_>>,
                    &Stroke,
                    (DVec3, DVec3),
                    u64,
                    u64,
                ) -> VoiceSpec,
        ),
        (0.0, edged),
    ] {
        let spec = |speed: f64| {
            let s = Stroke {
                speed,
                spacing,
                force: 40.0,
                width: 0.003,
            };
            of(&l, &solid, None, &s, (DVec3::ZERO, DVec3::X), 1, 7)
        };
        let late = |first: f64| {
            let mut v = crate::voice::Voice::new(spec(first), RATE, 0);
            let run = |v: &mut crate::voice::Voice| -> Vec<f32> {
                (0..RATE as usize).map(|_| v.sample()).collect()
            };
            run(&mut v);
            v.change(spec(0.8).excite, DVec3::ZERO, RATE);
            rms(&run(&mut v)[RATE as usize / 4..])
        };
        let (grown, whole, slow) = (late(0.05), late(0.8), {
            let a = alone(spec(0.05), RATE, 1.0);
            rms(&a[RATE as usize / 4..])
        });
        let db = |a: f32, b: f32| 20.0 * (a / b).log10();
        assert!(
            db(grown, whole).abs() < 1.0,
            "{spacing}: {:.1} dB off",
            db(grown, whole)
        );
        assert!(
            db(whole, slow) > 6.0,
            "{spacing}: only {:.1} dB louder fast",
            db(whole, slow)
        );
    }
}

/// A stroke gives off no more than its work, and at a board or a wheel's blank it is as loud as such
/// tools are, however wide: a wide knife once came to 143 dB.
#[test]
fn no_stroke_of_a_hand_is_louder_than_its_work() {
    let l = lib();
    let spruce = l.matter("spruce_c24").unwrap();
    for half in [
        DVec3::new(0.4, 0.07, 0.02),
        DVec3::new(0.12, 0.12, 0.02),
        DVec3::splat(0.02),
    ] {
        let solid = Body::boxed(spruce, half, (DVec3::ZERO, DQuat::IDENTITY), None);
        for (tool, spacing, width, force, least, most) in [
            ("saw", 0.008, 0.0022, 40.0, 70.0, 92.0),
            ("file", 0.001, 0.02, 40.0, 70.0, 92.0),
            ("knife", 0.0, 0.02, 200.0, 50.0, 82.0),
            ("wide knife", 0.0, 0.095, 200.0, 50.0, 82.0),
            ("bit", 0.0, 0.0125, 100.0, 40.0, 82.0),
        ] {
            for speed in [0.1, 0.4, 0.8] {
                let s = Stroke {
                    speed,
                    spacing,
                    force,
                    width,
                };
                let of = if spacing > 0.0 { toothed } else { edged };
                let spec = of(&l, &solid, None, &s, (DVec3::ZERO, DVec3::X), 1, 7);
                let a = &alone(spec, RATE, 1.0)[RATE as usize / 4..];
                let mean = a.iter().map(|x| f64::from(x * x)).sum::<f64>() / a.len() as f64;
                let db = |square: f64| 10.0 * det::log10(square / 4e-10);
                let told = db(f64::from(spec.peak * spec.peak));
                let loud = db(mean);
                println!("{tool} {half} {speed} m/s: {loud:.0} dB, told {told:.0}");
                // It gives off no more (W, all round it) than the share of the work that shakes it.
                let share = if spacing > 0.0 { 1.0 } else { l.strokes.smooth };
                let shakes = force * speed * spruce.crack.vibration * share;
                let given = mean / 413.0 * 4.0 * std::f64::consts::PI;
                assert!(
                    given < shakes,
                    "{tool} {half} {speed}: {given} of {shakes} W"
                );
                // (A cube of 4 cm is no piece one works on with these: the work alone bounds it. An
                // edge that creeps may be as good as silent.)
                if half.x < 0.03 {
                    continue;
                }
                let least = if spacing == 0.0 && speed < 0.2 {
                    0.0
                } else {
                    least
                };
                assert!(
                    (least..most).contains(&loud),
                    "{tool} {half} {speed} m/s: {loud:.0} dB"
                );
            }
        }
    }
}
