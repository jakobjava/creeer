//! A cog as a player really cuts it, measured, mounted and meshed (ADR-0100).

use super::ServerWorld;
use super::measured_gear_fixture::{Bored, Drawn, EIGHT, THICK, TWELVE, cut_cog};
use super::measured_gear_tests::{gear_part, mount_axle, staged_solid};
use super::tests::world;
use creeer_math::glam::DVec3;
use creeer_net::message::{MechCommand, MechSpec};
use creeer_sim::mech_world::gear_measure::measure_gear;
use creeer_sim::mech_world::{MechKind, MechWorld, MountHost, StepContext, fit_band_for};
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody, SolidCut};

/// A shaft that goes into a 25 mm hole (m).
const SHAFT: f64 = 0.0122;

fn mounted(solid: SolidBody) -> (ServerWorld, Result<(), String>) {
    let mut w = world();
    w.creative = true;
    let (id, centre) = staged_solid(&mut w, solid);
    let axle = mount_axle(&mut w, centre, SHAFT);
    let mount = MechCommand::MountMeasuredGear {
        axle,
        solid: id,
        along: 0.0,
    };
    let done = w.apply_mech(&mount, None);
    (w, done.map(|_| ()))
}

/// Whenever its hole is bored, and whatever the hand was off, it measures as it was drawn. (Bored
/// last its hole was called up to 8 mm out of round: the walls were told by the corners of the
/// cells, which meet behind them.)
#[test]
fn a_cog_measures_as_it_is_cut_its_hole_bored_first_or_last() {
    for drawn in [TWELVE, EIGHT] {
        for bored in [Bored::First, Bored::Last, Bored::Bites] {
            for (seed, off) in [(1, 0.0), (2, 0.0), (3, 0.004), (4, 0.009)] {
                let cog = cut_cog(&Drawn { off, ..drawn }, seed, bored);
                let m = measure_gear(&cog, DVec3::Z);
                let m = m.unwrap_or_else(|e| panic!("{bored:?} {seed}: {}", e.reason()));
                assert_eq!(u32::from(m.teeth), drawn.teeth, "{bored:?} {seed}");
                let bore = m.bore_radius - drawn.bore;
                assert!(bore.abs() < 1e-4, "{bored:?} {seed}: bore {bore} m off");
                let middle = m.bore_centre.truncate().distance((off, 0.0).into());
                assert!(middle < 1e-4, "{bored:?} {seed}: middle {middle} m off");
                let pitch = m.pitch_radius - 0.5 * (drawn.root + drawn.tip);
                assert!(pitch.abs() < 3e-3, "{bored:?} {seed}: pitch {pitch} m off");
            }
        }
    }
}

#[test]
fn a_cut_cog_goes_onto_its_shaft() {
    let (w, done) = mounted(cut_cog(&TWELVE, 1, Bored::Bites));
    done.expect("it fits");
    let MechSpec::Gear { teeth, .. } = gear_part(&w).expect("a gear").spec else {
        panic!("no gear");
    };
    assert_eq!(teeth, 12);
}

/// What does not fit is refused by what was measured, and stays as it lies.
#[test]
fn what_does_not_fit_is_refused_with_the_reason() {
    let bored = |cog: &mut SolidBody, x: f64, radius: f64| {
        cog.apply(SolidCut::Bore {
            point: DVec3::new(x, 0.0, THICK),
            axis: DVec3::NEG_Z,
            radius,
            depth: 2.0 * THICK,
            sides: 16,
            surface: FaceSurface::Split,
        });
    };
    let mut oval = cut_cog(&TWELVE, 1, Bored::Last);
    bored(&mut oval, 0.006, 0.0125);
    let wide = cut_cog(
        &Drawn {
            bore: 0.02,
            ..TWELVE
        },
        1,
        Bored::Last,
    );
    let half = DVec3::new(0.16, 0.16, 0.5 * THICK);
    let surface = FaceSurface::CutWood;
    let base = SolidBase::Box { half, surface };
    let mut plain = SolidBody::from_base(base, "spruce_c24", 420.0, Some(DVec3::X));
    let blank = plain.clone();
    bored(&mut plain, 0.05, 0.0125);
    for (what, cog, why) in [
        ("oval", oval, "not one circle"),
        ("wide", wide, "too loose"),
        ("not bored", blank, "no bore"),
        ("bored far from its middle", plain, "no bore"),
    ] {
        let (w, done) = mounted(cog);
        let said = done.expect_err(what);
        assert!(said.contains(why), "{what}: {said}");
        assert!(gear_part(&w).is_none(), "{what} is mounted");
    }
}

/// Two of them, set as far apart as they measure, turn each other by their teeth.
#[test]
fn two_cut_cogs_mesh_as_far_apart_as_they_measure() {
    let law = creeer_sim::items::kit::Densities::from_data(&creeer_data::Data::base())
        .expect("pack")
        .law("spruce_c24")
        .expect("law");
    let cogs = [(TWELVE, 1), (EIGHT, 2)].map(|(d, seed)| cut_cog(&d, seed, Bored::Last));
    let [a, b] = [&cogs[0], &cogs[1]].map(|c| measure_gear(c, DVec3::Z).expect("a gear"));
    let mut mw = MechWorld::new();
    let mut set = |x: f64, m, id| {
        let at = DVec3::new(x, 0.0, 0.0);
        let axle = mw.mount_axle(MountHost::World, at, DVec3::Z, SHAFT, 0.8);
        let band = fit_band_for(&law, SHAFT);
        let gear = mw.mount_measured_gear(axle, m, id, 1, band, 0.0, 0.0);
        (axle, gear.expect("mounts"))
    };
    let (axle, first) = set(0.0, &a, 77);
    let (_, second) = set(a.pitch_radius + b.pitch_radius, &b, 78);
    let crank = MechKind::Crank { arm_radius: 0.35 };
    let crank = mw.attach_to_axle(axle, crank, -0.3).expect("a crank");
    let step = StepContext {
        dt: 1.0 / 60.0,
        gravity: DVec3::new(0.0, -9.80665, 0.0),
        part_gravity: Vec::new(),
        rotor_flow: Vec::new(),
        cranks: vec![(crank, 1.0)],
        bodies: Vec::new(),
        saw_drag: Vec::new(),
    };
    for _ in 0..300 {
        mw.step(&step, |_, _| None);
    }
    let speed = |id| mw.part(id).expect("a part").speed;
    assert!(speed(first).abs() > 1.0, "turns: {}", speed(first));
    let ratio = speed(second) / speed(first);
    assert!((ratio + 1.5).abs() < 0.03, "{ratio} for -12/8");
}
