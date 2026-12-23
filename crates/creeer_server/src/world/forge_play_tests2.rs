//! The forge scene's bellows put together by hand from its two planks, hide and clay pipe:
//! commands and steered holds alone (`forge_play_tests.rs`).

use super::Smith;
use super::*;
use creeer_net::message::{Command, Target};

/// Where the lower board's mouth end lies on the pad (east, north).
const MOUTH: (f64, f64) = (-0.50, 0.135);

impl Smith {
    /// The upper board's centre and turn before it is hinged: its lower mouth edge on the lower
    /// board, its far end raised by `tilt` (rad).
    fn upper(&self, tilt: f64) -> (DVec3, DQuat) {
        let (sin, cos) = (tilt.sin(), tilt.cos());
        let along = DVec3::new(cos, -sin, 0.0);
        let across = DVec3::new(sin, cos, 0.0);
        let edge = DVec3::new(MOUTH.0 - 0.002, 0.025, MOUTH.1);
        let turn = DQuat::from_axis_angle(self.site.north, -tilt)
            * self.square(std::f64::consts::FRAC_PI_2);
        (edge - along * 0.24 + across * 0.0125, turn.normalize())
    }

    fn carry_to(&mut self, id: EntityId, to: DVec3, turn: DQuat) {
        let above = DVec3::new(to.x, 0.35, to.z);
        self.take(id);
        self.steer(&[above, to], turn, 1.2);
        self.put_down();
    }

    /// Swings the hinged leaf in hand by `angle` (rad, up) about the mouth over `seconds`.
    fn swing(&mut self, leaf: EntityId, angle: f64, seconds: f64) {
        let node = self.w.carrying.get(&self.me).expect("in hand").node;
        let i = self.w.index(leaf).expect("there");
        let s = &self.w.world.bodies[i].structure;
        let (p0, q0) = (s.position[node], s.orientation[node]);
        let hinge = self.site.at(MOUTH.0, 0.025, MOUTH.1);
        let up = self.site.up();
        let sign = (self.site.north.cross(p0 - hinge)).dot(up).signum();
        let steps = (seconds / DT).round();
        for k in 1..=steps as u32 {
            let r = DQuat::from_axis_angle(self.site.north, sign * angle * f64::from(k) / steps);
            let to = hinge + r * (p0 - hinge);
            let hold = Hold {
                offset: to - self.at(self.me),
                turn: r * q0,
                steady: false,
            };
            self.w.steer(
                self.me,
                &AvatarInput {
                    hold: Some(hold),
                    ..AvatarInput::default()
                },
            );
            self.tick();
        }
    }
}

#[test]
fn the_player_puts_the_bellows_together_and_pumps_it() {
    let mut s = Smith::arrive();
    let (lower, upper, hide, pipe) = (
        s.site.plank_a,
        s.site.plank_b,
        s.site.leather,
        s.site.nozzle,
    );
    println!(
        "frame: x.e {:.4} y.u {:.4} z.n {:.4}",
        (s.square(0.0) * DVec3::X).dot(s.site.east),
        (s.square(0.0) * DVec3::Y).dot(s.site.up()),
        (s.square(0.0) * DVec3::Z).dot(s.site.north)
    );
    let quarter = s.square(std::f64::consts::FRAC_PI_2);
    let straight = s.square(0.0);
    s.carry_to(upper, DVec3::new(-0.2, 0.02, -0.62), quarter);
    s.carry_to(lower, DVec3::new(MOUTH.0 - 0.24, 0.016, MOUTH.1), quarter);
    s.carry_to(hide, DVec3::new(-0.742, 0.032, MOUTH.1), straight);
    println!("lower {:?} hide {:?}", s.local(lower), s.local(hide));
    s.take(upper);
    let (at, turn) = s.upper(0.35);
    s.steer(&[at + DVec3::Y * 0.2, at], turn, 1.5);
    println!("upper {:?} of {at:?}", s.local(upper));
    let p = s.site.at(MOUTH.0, 0.025, MOUTH.1);
    let target = Target {
        body: Some(upper),
        at: p,
        seen: s.w.tick as f64,
    };
    let fastener = "bast_hinge".into();
    println!("fasten {:?}", s.ask(&Command::Fasten { target, fastener }));
    s.steer(&[at], turn, 22.0);
    let notes = s.w.take_notes();
    println!("joints {:?} notes {notes:?}", s.w.world.joints());
    s.put_down();
    let touch = |s: &Smith, name: &str, a, b| {
        println!("{name}: {}", s.w.bodies_contact(a, b));
    };
    touch(&s, "hide on lower", hide, lower);
    touch(&s, "hide under upper", hide, upper);
    s.take(pipe);
    let bed = s.site.charcoal_bed;
    for slope in [0.13, -0.13] {
        let q = DQuat::from_axis_angle(s.site.north, slope) * straight;
        let c = DVec3::new(-0.361, 0.05, 0.001);
        s.steer(&[c + DVec3::Y * 0.3, c + DVec3::Y * 0.03, c], q, 1.2);
        println!("pipe {:?} at slope {slope}", s.local(pipe));
    }
    s.put_down();
    println!("pipe {:?} hide {:?}", s.local(pipe), s.local(hide));
    touch(&s, "pipe on lower", pipe, lower);
    touch(&s, "pipe on hide", pipe, hide);
    touch(&s, "pipe on bed", pipe, bed);
    println!("chambers {}", s.w.chambers.len());
    s.take(upper);
    for stroke in 0..6 {
        s.swing(upper, 0.35, 0.8);
        s.swing(upper, -0.35, 0.8);
        let c = s.w.chambers.first();
        println!(
            "stroke {stroke}: formed {:?} (out, routed, vented) {:?}",
            c.map(|c| c.formed),
            c.map(|c| (c.chamber.nozzle_out_mol, c.routed_mol, c.vented_mol))
        );
    }
    touch(&s, "pipe on lower", pipe, lower);
    touch(&s, "pipe on hide", pipe, hide);
    touch(&s, "pipe on bed", pipe, bed);
    let blown = s.w.chambers.first().map_or(0.0, |c| c.routed_mol);
    assert!(blown > 0.1, "air reaches the charcoal: {blown} mol");
}
