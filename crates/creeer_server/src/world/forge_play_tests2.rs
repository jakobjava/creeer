//! The forge scene's bellows put together by hand from its two planks, hide and clay pipe:
//! commands and steered holds alone (`forge_play_tests.rs`).

use super::Smith;
use super::*;
use creeer_net::message::{Command, Target};

/// Where the lower board's mouth end lies on the pad (east, north).
const MOUTH: (f64, f64) = (-0.50, 0.135);

impl Smith {
    /// The upper board's centre and turn, its lower mouth edge on the lower board, its far end
    /// raised by `tilt` (rad).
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
    let quarter = s.square(std::f64::consts::FRAC_PI_2);
    let straight = s.square(0.0);
    s.carry_to(upper, DVec3::new(-0.2, 0.02, -0.62), quarter);
    s.carry_to(lower, DVec3::new(MOUTH.0 - 0.24, 0.016, MOUTH.1), quarter);
    s.carry_to(hide, DVec3::new(-0.80, 0.032, MOUTH.1), straight);
    println!("lower {:?} hide {:?}", s.local(lower), s.local(hide));
    s.take(upper);
    let (at, turn) = s.upper(0.23);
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
    println!(
        "joints {} notes {:?}",
        s.w.world.joints().len(),
        s.w.take_notes()
    );
    s.put_down();
    println!("upper {:?} lower {:?}", s.local(upper), s.local(lower));
    // The pipe: one end on the hearth's edge into the charcoal, the other against the hide.
    s.take(pipe);
    let slope = DQuat::from_axis_angle(s.site.north, 0.13) * straight;
    let c = DVec3::new(-0.35, 0.055, 0.0);
    s.steer(&[c + DVec3::Y * 0.3, c + DVec3::Y * 0.03, c], slope, 1.2);
    s.put_down();
    let bed = s.site.charcoal_bed;
    for (name, id) in [("lower", lower), ("hide", hide), ("bed", bed)] {
        println!("pipe touches {name}: {}", s.w.bodies_contact(pipe, id));
    }
    println!("hide touches upper {}", s.w.bodies_contact(hide, upper));
    println!(
        "pipe {:?} hide {:?}, chambers {}",
        s.local(pipe),
        s.local(hide),
        s.w.chambers.len()
    );
    s.take(upper);
    for stroke in 0..6 {
        for tilt in [0.45, 0.23] {
            let (at, turn) = s.upper(tilt);
            s.steer(&[at], turn, 0.8);
        }
        let c = s.w.chambers.first();
        println!(
            "stroke {stroke}: lower {:?}, out {:?}",
            s.local(lower),
            c.map(|c| (c.chamber.nozzle_out_mol, c.routed_mol, c.vented_mol))
        );
    }
    let blown = s.w.chambers.first().map_or(0.0, |c| c.routed_mol);
    assert!(blown > 0.1, "air reaches the charcoal: {blown} mol");
}
